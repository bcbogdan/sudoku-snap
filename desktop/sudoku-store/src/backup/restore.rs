use std::{
    fs::File,
    io::{BufReader, ErrorKind, Read, Seek, SeekFrom},
    path::Path,
};

use rusqlite::Connection;
use sudoku_core::{
    backup::{BackupError, Contents, Local, Photo, Placement, Reader, RestorePlan, Summary},
    record::{AttemptRecord, PuzzleRecord},
};

use super::{BackupFailure, Result, Step, Watch, tell};
use crate::{
    Store, StoreError,
    attempts::{attempt_exists, extend_attempt, insert_attempt, read_attempt},
    puzzles::{insert_photo, insert_puzzle, read_saved_puzzle},
};

const READ_AHEAD: usize = 1024 * 1024;

/// What a restore will do, or did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RestorePreview {
    pub created_at: u64,
    /// Attempts in the file that can be replayed but not continued.
    pub damaged: usize,
    /// Records in the file that cannot be restored.
    pub unreadable: usize,
    pub summary: Summary,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Restored(RestorePreview),
    /// Nothing was saved, because this is no longer what the player agreed to.
    Changed(RestorePreview),
}

/// A backup whose every record has been checked. Its photos are still only in the file.
pub struct OpenedBackup {
    file: File,
    contents: Contents,
}

impl OpenedBackup {
    pub fn open(path: &Path, watch: &mut Watch) -> Result<Self> {
        let file = File::open(path).map_err(BackupFailure::Read)?;
        let details = file.metadata().map_err(BackupFailure::Read)?;
        if !details.is_file() {
            return Err(BackupFailure::Read(ErrorKind::InvalidInput.into()));
        }
        let length = details.len();
        let mut input = BufReader::with_capacity(READ_AHEAD, file);
        let mut reader = Reader::new(length);
        let mut bytes = Vec::new();
        let mut offset = 0;
        while let Some(count) = reader.needs() {
            tell(watch, Step::CheckingFile, offset, length)?;
            read_exactly(&mut input, count, &mut bytes)?;
            reader.supply(&bytes)?;
            offset += count as u64;
        }
        Ok(Self {
            contents: reader.finish()?,
            file: input.into_inner(),
        })
    }

    fn describe(&self, plan: &RestorePlan) -> RestorePreview {
        let attempts = 0..self.contents.attempt_count();
        RestorePreview {
            created_at: self.contents.created_at,
            damaged: attempts
                .filter(|&index| !self.contents.attempt_is_whole(index))
                .count(),
            unreadable: self.contents.counts.unreadable,
            summary: plan.summary(),
        }
    }

    /// Reads the photo again, and fails if the file has changed since it was checked.
    fn photo<'a>(&self, photo: &Photo, block: &'a mut Vec<u8>) -> Result<&'a [u8]> {
        let mut file = &self.file;
        file.seek(SeekFrom::Start(photo.offset))
            .map_err(BackupFailure::Read)?;
        read_exactly(&mut file, photo.length, block)?;
        Ok(photo.open(block)?)
    }
}

fn read_exactly(input: &mut impl Read, count: usize, bytes: &mut Vec<u8>) -> Result<()> {
    bytes.resize(count, 0);
    input.read_exact(bytes).map_err(|error| match error.kind() {
        ErrorKind::UnexpectedEof => BackupError::Incomplete.into(),
        _ => BackupFailure::Read(error),
    })
}

impl Store {
    /// Says what restoring would do now, without saving anything.
    pub fn preview_restore(
        &self,
        backup: &OpenedBackup,
        watch: &mut Watch,
    ) -> Result<RestorePreview> {
        let transaction = self.read()?;
        let mut check = |_, done, total| tell(watch, Step::CheckingFile, done, total);
        let plan = place(&transaction, backup, false, &mut check)?;
        Ok(backup.describe(&plan))
    }

    /// Saves everything or nothing. What it does is decided again under the write lock, so
    /// nothing can change between the decision and the save.
    pub fn restore(
        &self,
        backup: &OpenedBackup,
        agreed: &RestorePreview,
        watch: &mut Watch,
    ) -> Result<Outcome> {
        let transaction = self.write()?;
        let mut last = (Step::SavingPuzzles, 0, 0);
        let mut check = |step, done, total| {
            last = (step, done, total);
            tell(watch, step, done, total)
        };
        let plan = place(&transaction, backup, true, &mut check)?;
        let preview = backup.describe(&plan);
        if preview.summary != agreed.summary {
            return Ok(Outcome::Changed(preview));
        }
        let (step, _, total) = last;
        tell(watch, step, total, total)?;
        transaction.commit()?;
        self.shrink_log();
        Ok(Outcome::Restored(preview))
    }

    /// A restore leaves a log as large as its photos. If another copy of the app is reading,
    /// the log is emptied later instead.
    fn shrink_log(&self) {
        let _ = self
            .connection
            .query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(()));
    }
}

type Check<'a> = dyn FnMut(Step, u64, u64) -> Result<()> + 'a;

/// Follows the core's plan, saving what it adds if `save` is set.
fn place(
    connection: &Connection,
    backup: &OpenedBackup,
    save: bool,
    check: &mut Check,
) -> Result<RestorePlan> {
    let contents = &backup.contents;
    let puzzles = contents.puzzles.len();
    let total = (puzzles + contents.attempt_count()) as u64;
    let mut plan = RestorePlan::default();
    let mut block = Vec::new();
    for (index, saved) in contents.puzzles.iter().enumerate() {
        check(Step::SavingPuzzles, index as u64, total)?;
        let mut id = saved.record.id.clone();
        loop {
            let local = saved_puzzle(connection, &id)?;
            match plan.puzzle(contents, index, &id, local.as_local()) {
                Placement::LookUp(next) => id = next,
                Placement::Add(puzzle) if save => {
                    insert_puzzle(connection, &puzzle)?;
                    if let Some(photo) = &saved.photo {
                        let bytes = backup.photo(photo, &mut block)?;
                        insert_photo(connection, &id, photo.media_type, None, bytes)?;
                    }
                    break;
                }
                Placement::Add(_) | Placement::Extend(_) | Placement::Keep => break,
            }
        }
    }
    for index in 0..contents.attempt_count() {
        check(Step::SavingAttempts, (puzzles + index) as u64, total)?;
        let mut id = contents.attempt_id(index).to_owned();
        loop {
            let local = saved_attempt(connection, &id)?;
            match plan.attempt(contents, index, &id, local.as_local()) {
                Placement::LookUp(next) => id = next,
                Placement::Add(attempt) if save => {
                    insert_attempt(connection, &attempt)?;
                    break;
                }
                Placement::Extend(attempt) if save => {
                    let saved_moves = local.moves();
                    extend_attempt(connection, &attempt, saved_moves)?;
                    break;
                }
                Placement::Add(_) | Placement::Extend(_) | Placement::Keep => break,
            }
        }
    }
    Ok(plan)
}

enum Saved<T> {
    Nothing,
    Damaged,
    Whole(T),
}

impl<T> Saved<T> {
    fn as_local(&self) -> Local<'_, T> {
        match self {
            Self::Nothing => Local::Missing,
            Self::Damaged => Local::Unreadable,
            Self::Whole(record) => Local::Saved(record),
        }
    }
}

impl Saved<AttemptRecord> {
    fn moves(&self) -> usize {
        match self {
            Self::Whole(attempt) => attempt.moves.len(),
            _ => 0,
        }
    }
}

fn saved_puzzle(connection: &Connection, id: &str) -> Result<Saved<PuzzleRecord>> {
    match read_saved_puzzle(connection, id) {
        Ok(Some(puzzle)) => Ok(Saved::Whole(puzzle)),
        Ok(None) => Ok(Saved::Nothing),
        Err(StoreError::Damaged(_)) => Ok(Saved::Damaged),
        Err(error) => Err(error.into()),
    }
}

fn saved_attempt(connection: &Connection, id: &str) -> Result<Saved<AttemptRecord>> {
    match read_attempt(connection, id) {
        Ok(Some(attempt)) => Ok(Saved::Whole(attempt)),
        Ok(None) if attempt_exists(connection, id)? => Ok(Saved::Damaged),
        Ok(None) => Ok(Saved::Nothing),
        Err(StoreError::Damaged(_)) => Ok(Saved::Damaged),
        Err(error) => Err(error.into()),
    }
}
