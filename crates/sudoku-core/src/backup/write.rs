use std::collections::{HashMap, HashSet};

use serde::Serialize;

use super::{
    BackupError, Counts, MAX_ATTEMPTS, MAX_MOVES, MAX_PUZZLES, MAX_RECORD_BYTES, Result,
    attempt_is_readable,
    block::{self, Kind},
    id_fits, image,
    packed::PackedAttempt,
    playable, puzzle_is_readable, puzzle_is_valid,
};
use crate::{
    attempt::Attempt,
    puzzle::FinalizedPuzzle,
    record::{AttemptRecord, PuzzleRecord},
    time,
};

/// How a record went into the file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kept {
    Whole,
    /// It breaks a rule, so it was saved unchanged and will be restored as it was.
    AsSaved,
    /// The apps cannot show it. Its text is in the file for recovery, but is not restored.
    Unreadable,
}

/// What a host writes before and after a photo's own bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PhotoBlock {
    pub before: Vec<u8>,
    pub after: [u8; 4],
}

/// Returns the bytes of each part, in the order they belong in the file. A puzzle comes
/// before its attempts and photo. After an error the file is still valid without that record.
pub struct Writer {
    puzzles: HashMap<String, Option<FinalizedPuzzle>>,
    photos: HashSet<String>,
    attempts: HashSet<String>,
    counts: Counts,
    moves: usize,
    record_bytes: usize,
}

#[derive(Serialize)]
struct Header {
    #[serde(rename = "createdAt")]
    created_at: u64,
}
#[derive(Serialize)]
struct PhotoOwner<'a> {
    #[serde(rename = "puzzleId")]
    puzzle_id: &'a str,
    #[serde(rename = "type")]
    media_type: &'a str,
}
#[derive(Serialize)]
struct Unreadable<'a> {
    id: &'a str,
    saved: &'a str,
}

impl Writer {
    pub fn start(created_at: u64) -> Result<(Self, Vec<u8>)> {
        time::validate(created_at).map_err(|_| BackupError::Unsupported("date"))?;
        let mut bytes = block::preamble().to_vec();
        bytes.extend(encode(Kind::Header, &Header { created_at })?);
        let writer = Self {
            puzzles: HashMap::new(),
            photos: HashSet::new(),
            attempts: HashSet::new(),
            counts: Counts::default(),
            moves: 0,
            record_bytes: 0,
        };
        Ok((writer, bytes))
    }

    pub fn puzzle(&mut self, record: &PuzzleRecord) -> Result<(Vec<u8>, Kept)> {
        if !puzzle_is_readable(record) {
            return Err(BackupError::Unsupported("puzzle"));
        }
        if self.puzzles.contains_key(&record.id) {
            return Err(BackupError::Unsupported("repeated puzzle"));
        }
        if self.counts.puzzles == MAX_PUZZLES {
            return Err(BackupError::TooLarge("puzzles"));
        }
        let playable = playable(record);
        let (kind, kept) = if puzzle_is_valid(record, playable.as_ref()) {
            (Kind::Puzzle, Kept::Whole)
        } else {
            (Kind::PuzzleAsSaved, Kept::AsSaved)
        };
        let bytes = self.record(encode(kind, record)?)?;
        self.puzzles.insert(record.id.clone(), playable);
        self.counts.puzzles += 1;
        Ok((bytes, kept))
    }

    /// Fails if the bytes are not a photo. Names the type itself if the saved one is unusual.
    pub fn photo(&mut self, puzzle_id: &str, saved_type: &str, photo: &[u8]) -> Result<PhotoBlock> {
        if !self.puzzles.contains_key(puzzle_id) || self.photos.contains(puzzle_id) {
            return Err(BackupError::Unsupported("photo owner"));
        }
        let media_type = image::media_type(&saved_type.to_ascii_lowercase(), photo)
            .ok_or(BackupError::Unsupported("photo format"))?;
        let owner = to_json(&PhotoOwner {
            puzzle_id,
            media_type,
        })?;
        let (before, after) = block::around(Kind::Photo, &owner, photo)?;
        self.photos.insert(puzzle_id.to_owned());
        self.counts.photos += 1;
        Ok(PhotoBlock { before, after })
    }

    pub fn attempt(&mut self, record: AttemptRecord) -> Result<(Vec<u8>, Kept)> {
        let Some(puzzle) = self.puzzles.get(&record.puzzle_id) else {
            return Err(BackupError::Unsupported("attempt without its puzzle"));
        };
        if !attempt_is_readable(&record) {
            return Err(BackupError::Unsupported("attempt"));
        }
        if self.attempts.contains(&record.id) {
            return Err(BackupError::Unsupported("repeated attempt"));
        }
        let (id, moves) = (record.id.clone(), record.moves.len());
        if self.counts.attempts == MAX_ATTEMPTS || self.moves + moves > MAX_MOVES {
            return Err(BackupError::TooLarge("attempts"));
        }
        // Validation consumes the record, and a damaged one still has to be saved.
        let checked = puzzle
            .as_ref()
            .and_then(|puzzle| Attempt::from_record(record.clone(), puzzle).ok());
        let (bytes, kept) = match checked {
            Some(attempt) => (
                encode(Kind::Attempt, &PackedAttempt::pack(&attempt))?,
                Kept::Whole,
            ),
            None => (encode(Kind::AttemptAsSaved, &record)?, Kept::AsSaved),
        };
        let bytes = self.record(bytes)?;
        self.attempts.insert(id);
        self.counts.attempts += 1;
        self.moves += moves;
        Ok((bytes, kept))
    }

    /// Takes a puzzle as saved JSON, so that one no app can read is still kept.
    pub fn saved_puzzle(&mut self, id: &str, json: &str) -> Result<(Vec<u8>, Kept)> {
        let parsed = serde_json::from_str::<PuzzleRecord>(json).ok();
        match parsed.map(|record| self.puzzle(&record)) {
            Some(Ok(saved)) => Ok(saved),
            Some(Err(error @ BackupError::TooLarge(_))) => Err(error),
            _ => Ok((self.unreadable(id, json)?, Kept::Unreadable)),
        }
    }
    /// Takes an attempt as saved JSON, so that one no app can read is still kept.
    pub fn saved_attempt(&mut self, id: &str, json: &str) -> Result<(Vec<u8>, Kept)> {
        let parsed = serde_json::from_str::<AttemptRecord>(json).ok();
        match parsed.map(|record| self.attempt(record)) {
            Some(Ok(saved)) => Ok(saved),
            Some(Err(error @ BackupError::TooLarge(_))) => Err(error),
            _ => Ok((self.unreadable(id, json)?, Kept::Unreadable)),
        }
    }
    fn unreadable(&mut self, id: &str, saved: &str) -> Result<Vec<u8>> {
        if !id_fits(id) {
            return Err(BackupError::Unsupported("ID"));
        }
        if self.counts.unreadable == MAX_ATTEMPTS {
            return Err(BackupError::TooLarge("unreadable records"));
        }
        let bytes = self.record(encode(Kind::Unreadable, &Unreadable { id, saved })?)?;
        self.counts.unreadable += 1;
        Ok(bytes)
    }

    pub fn finish(self) -> Result<(Vec<u8>, Counts)> {
        Ok((encode(Kind::End, &self.counts)?, self.counts))
    }

    fn record(&mut self, bytes: Vec<u8>) -> Result<Vec<u8>> {
        if self.record_bytes + bytes.len() > MAX_RECORD_BYTES {
            return Err(BackupError::TooLarge("records"));
        }
        self.record_bytes += bytes.len();
        Ok(bytes)
    }
}

fn to_json(value: &impl Serialize) -> Result<Vec<u8>> {
    serde_json::to_vec(value).map_err(|_| BackupError::Unsupported("record"))
}
fn encode(kind: Kind, value: &impl Serialize) -> Result<Vec<u8>> {
    block::encode(kind, &to_json(value)?)
}
