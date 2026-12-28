//! A collection held in memory. `restore` is the loop every host runs against its storage.
use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use sudoku_core::{
    backup::{BackupError, Contents, Local, Placement, Reader, RestorePlan, Summary, Writer},
    record::{AttemptRecord, PuzzleRecord},
};

#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Collection {
    pub puzzles: BTreeMap<String, PuzzleRecord>,
    /// Media type and contents, by puzzle ID.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub photos: BTreeMap<String, (String, Vec<u8>)>,
    pub attempts: BTreeMap<String, AttemptRecord>,
}

impl Collection {
    pub fn with(puzzles: Vec<PuzzleRecord>, attempts: Vec<AttemptRecord>) -> Self {
        Self {
            puzzles: puzzles.into_iter().map(|p| (p.id.clone(), p)).collect(),
            photos: BTreeMap::new(),
            attempts: attempts.into_iter().map(|a| (a.id.clone(), a)).collect(),
        }
    }

    pub fn back_up(&self, created_at: u64, unreadable: &[(&str, &str)]) -> Vec<u8> {
        let (mut writer, mut file) = Writer::start(created_at).unwrap();
        for puzzle in self.puzzles.values() {
            file.extend(writer.puzzle(puzzle).unwrap().0);
        }
        for attempt in self.attempts.values() {
            file.extend(writer.attempt(attempt.clone()).unwrap().0);
        }
        for (id, saved) in unreadable {
            file.extend(writer.saved_attempt(id, saved).unwrap().0);
        }
        for (id, (media_type, photo)) in &self.photos {
            let block = writer.photo(id, media_type, photo).unwrap();
            file.extend(block.before);
            file.extend(photo);
            file.extend(block.after);
        }
        file.extend(writer.finish().unwrap().0);
        file
    }

    pub fn restore(&mut self, file: &[u8]) -> Result<Summary, BackupError> {
        let contents = read(file)?;
        let mut plan = RestorePlan::default();
        for (index, saved) in contents.puzzles.iter().enumerate() {
            let mut id = saved.record.id.clone();
            loop {
                let local = self.puzzles.get(&id).map_or(Local::Missing, Local::Saved);
                match plan.puzzle(&contents, index, &id, local) {
                    Placement::Add(puzzle) => {
                        if let Some(photo) = &saved.photo {
                            let block = &file[photo.offset as usize..][..photo.length];
                            let bytes = photo.open(block)?.to_vec();
                            let photo = (photo.media_type.to_owned(), bytes);
                            self.photos.insert(id.clone(), photo);
                        }
                        self.puzzles.insert(id, puzzle);
                        break;
                    }
                    Placement::LookUp(next) => id = next,
                    Placement::Keep => break,
                    Placement::Extend(_) => unreachable!("puzzles are never extended"),
                }
            }
        }
        for index in 0..contents.attempt_count() {
            let mut id = contents.attempt_id(index).to_owned();
            loop {
                let local = self.attempts.get(&id).map_or(Local::Missing, Local::Saved);
                match plan.attempt(&contents, index, &id, local) {
                    Placement::Add(attempt) | Placement::Extend(attempt) => {
                        self.attempts.insert(id, attempt);
                        break;
                    }
                    Placement::LookUp(next) => id = next,
                    Placement::Keep => break,
                }
            }
        }
        Ok(plan.summary())
    }
}

pub fn read(file: &[u8]) -> Result<Contents, BackupError> {
    let mut reader = Reader::new(file.len() as u64);
    let mut at = 0;
    while let Some(count) = reader.needs() {
        reader.supply(&file[at..at + count])?;
        at += count;
    }
    reader.finish()
}
