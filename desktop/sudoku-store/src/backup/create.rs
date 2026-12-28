use std::path::Path;

use rusqlite::Connection;
use sudoku_core::backup::{BackupError, Kept, Writer};

use super::{Result, Step, Watch, partial::PartialFile, tell};
use crate::{
    Store, StoreError,
    attempts::{attempt_ids, damaged_attempt, read_attempt},
    puzzles::{damaged_puzzle, puzzle_ids, read_photo, read_saved_puzzle},
};

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct BackupReport {
    pub puzzles: u64,
    pub attempts: u64,
    pub photos: u64,
    /// Attempts whose moves do not add up. They are restored as they are.
    pub damaged: u64,
    /// Records too damaged to restore. What is left of them is in the file.
    pub unreadable: u64,
    pub photos_left_out: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BackupMade {
    pub report: BackupReport,
    /// Size of the file in bytes.
    pub size: u64,
}

impl Store {
    /// Writes the whole collection as it is at one moment, while others may go on saving.
    pub fn back_up(&self, path: &Path, created_at: u64, watch: &mut Watch) -> Result<BackupMade> {
        let transaction = self.read()?;
        let (writer, start) = Writer::start(created_at)?;
        let mut backup = Backup {
            file: PartialFile::create(path)?,
            writer,
            report: BackupReport::default(),
        };
        backup.file.append(&start)?;
        backup.add_records(&transaction, watch)?;
        backup.add_photos(&transaction, watch)?;
        let (end, _) = backup.writer.finish()?;
        backup.file.append(&end)?;
        Ok(BackupMade {
            report: backup.report,
            size: backup.file.finish()?,
        })
    }
}

struct Backup {
    file: PartialFile,
    writer: Writer,
    report: BackupReport,
}

impl Backup {
    fn add_records(&mut self, connection: &Connection, watch: &mut Watch) -> Result<()> {
        let puzzles = puzzle_ids(connection)?;
        let attempts = attempt_ids(connection)?;
        let total = (puzzles.len() + attempts.len()) as u64;
        let mut counter = 0..;
        for id in &puzzles {
            tell(
                watch,
                Step::ReadingPuzzles,
                counter.next().unwrap_or(0),
                total,
            )?;
            self.add_puzzle(connection, id)?;
        }
        for id in &attempts {
            tell(
                watch,
                Step::ReadingPuzzles,
                counter.next().unwrap_or(0),
                total,
            )?;
            self.add_attempt(connection, id)?;
        }
        Ok(())
    }

    fn add_puzzle(&mut self, connection: &Connection, id: &str) -> Result<()> {
        let written = match read_saved_puzzle(connection, id) {
            Ok(Some(puzzle)) => match self.writer.puzzle(&puzzle) {
                Err(error) if !too_large(&error) => self.writer.saved_puzzle(id, &to_json(&puzzle)),
                written => written,
            },
            Ok(None) => return Ok(()),
            Err(StoreError::Damaged(_)) => self
                .writer
                .saved_puzzle(id, &damaged_puzzle(connection, id)?),
            Err(error) => return Err(error.into()),
        };
        let (bytes, kept) = written?;
        match kept {
            Kept::Whole | Kept::AsSaved => self.report.puzzles += 1,
            Kept::Unreadable => self.report.unreadable += 1,
        }
        self.file.append(&bytes)
    }

    fn add_attempt(&mut self, connection: &Connection, id: &str) -> Result<()> {
        let written = match read_attempt(connection, id) {
            // Kept for the few that the format refuses, so that no other one is copied to JSON.
            Ok(Some(attempt)) => match self.writer.attempt(attempt) {
                Err(error) if !too_large(&error) => self.refused_attempt(connection, id)?,
                written => written,
            },
            Ok(None) | Err(StoreError::Damaged(_)) => self
                .writer
                .saved_attempt(id, &damaged_attempt(connection, id)?),
            Err(error) => return Err(error.into()),
        };
        let (bytes, kept) = written?;
        match kept {
            Kept::Whole => self.report.attempts += 1,
            Kept::AsSaved => {
                self.report.attempts += 1;
                self.report.damaged += 1;
            }
            Kept::Unreadable => self.report.unreadable += 1,
        }
        self.file.append(&bytes)
    }

    fn refused_attempt(
        &mut self,
        connection: &Connection,
        id: &str,
    ) -> Result<std::result::Result<(Vec<u8>, Kept), BackupError>> {
        let json = read_attempt(connection, id)?.map(|attempt| to_json(&attempt));
        Ok(self.writer.saved_attempt(id, &json.unwrap_or_default()))
    }

    /// One photo in memory at a time. One that cannot be read must not cost the player the
    /// whole backup.
    fn add_photos(&mut self, connection: &Connection, watch: &mut Watch) -> Result<()> {
        let mut statement = connection.prepare("SELECT puzzle_id FROM photos ORDER BY rowid")?;
        let ids = statement
            .query_map([], |row| row.get::<_, String>(0))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        for (done, id) in (0..).zip(&ids) {
            tell(watch, Step::AddingPhotos, done, ids.len() as u64)?;
            let photo = match read_photo(connection, id) {
                Ok(photo) => photo,
                Err(StoreError::Damaged(_) | StoreError::DamagedFile) => None,
                Err(error) => return Err(error.into()),
            };
            let block = photo.as_ref().and_then(|photo| {
                let block = self.writer.photo(id, &photo.media_type, &photo.bytes);
                Some((block.ok()?, &photo.bytes))
            });
            let Some((block, bytes)) = block else {
                self.report.photos_left_out += 1;
                continue;
            };
            self.file.append(&block.before)?;
            self.file.append(bytes)?;
            self.file.append(&block.after)?;
            self.report.photos += 1;
        }
        Ok(())
    }
}

fn too_large(error: &BackupError) -> bool {
    matches!(error, BackupError::TooLarge(_))
}

fn to_json(record: &impl serde::Serialize) -> String {
    serde_json::to_string(record).unwrap_or_default()
}
