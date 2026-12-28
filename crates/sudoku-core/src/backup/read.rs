use std::collections::{HashMap, HashSet};

use serde::{Deserialize, de::DeserializeOwned};

use super::{
    BackupError, Counts, MAX_ATTEMPTS, MAX_MOVES, MAX_PUZZLES, MAX_RECORD_BYTES, Result,
    attempt_is_readable,
    block::{self, CHECKSUM_BYTES, HEAD_BYTES, Head, Kind, PREAMBLE_BYTES},
    id_fits, image,
    packed::PackedAttempt,
    playable, puzzle_is_readable, puzzle_is_valid,
};
use crate::{
    puzzle::FinalizedPuzzle,
    record::{AttemptRecord, PuzzleRecord},
    time,
};

/// Where a photo is in the file. Photos are never held in memory together.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Photo {
    pub media_type: &'static str,
    /// The whole block: read this range again to get the photo.
    pub offset: u64,
    pub length: usize,
    data_start: usize,
    checksum: [u8; CHECKSUM_BYTES],
}
impl Photo {
    /// Returns the photo inside its block, or an error if the file changed since it was read.
    pub fn open<'a>(&self, block: &'a [u8]) -> Result<&'a [u8]> {
        let changed = BackupError::Damaged("the file changed while it was being read");
        if block.len() != self.length {
            return Err(changed);
        }
        let (body, checksum) = block.split_at(self.length - CHECKSUM_BYTES);
        if checksum != self.checksum || block::checksum(&[body]).to_le_bytes() != self.checksum {
            return Err(changed);
        }
        Ok(&body[self.data_start..])
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SavedPuzzle {
    pub record: PuzzleRecord,
    /// False if it already broke a rule when it was backed up.
    pub whole: bool,
    pub photo: Option<Photo>,
    playable: Option<FinalizedPuzzle>,
}

#[derive(Debug, Clone)]
enum SavedAttempt {
    Whole(PackedAttempt),
    /// Kept as text because positions take about 15 times as much room as moves.
    AsSaved {
        id: String,
        puzzle_id: String,
        json: Vec<u8>,
    },
}

/// Everything in a backup except the photos, already validated.
#[derive(Debug, Clone, Default)]
pub struct Contents {
    pub created_at: u64,
    pub puzzles: Vec<SavedPuzzle>,
    pub counts: Counts,
    attempts: Vec<SavedAttempt>,
    puzzle_index: HashMap<String, usize>,
}
impl Contents {
    /// Rebuilds one attempt, with a position for every move. Ask for one at a time.
    pub fn attempt(&self, index: usize) -> AttemptRecord {
        match &self.attempts[index] {
            SavedAttempt::Whole(packed) => {
                let puzzle = &self.puzzles[self.puzzle_index[&packed.puzzle_id]];
                let playable = puzzle.playable.as_ref().expect("validated while reading");
                packed.unpack(playable).expect("validated while reading")
            }
            SavedAttempt::AsSaved { json, .. } => {
                serde_json::from_slice(json).expect("validated while reading")
            }
        }
    }
    pub fn attempt_id(&self, index: usize) -> &str {
        match &self.attempts[index] {
            SavedAttempt::Whole(packed) => &packed.id,
            SavedAttempt::AsSaved { id, .. } => id,
        }
    }
    pub fn attempt_count(&self) -> usize {
        self.attempts.len()
    }
    /// False if the history was already damaged when it was backed up.
    pub fn attempt_is_whole(&self, index: usize) -> bool {
        matches!(self.attempts[index], SavedAttempt::Whole(_))
    }
    /// The position in `puzzles` of the puzzle this attempt plays.
    pub fn puzzle_of(&self, attempt: usize) -> usize {
        self.puzzle_index[match &self.attempts[attempt] {
            SavedAttempt::Whole(packed) => &packed.puzzle_id,
            SavedAttempt::AsSaved { puzzle_id, .. } => puzzle_id,
        }]
    }
}

enum Next {
    Preamble,
    Head,
    Rest([u8; HEAD_BYTES], Head),
    Nothing,
}

/// Validates a file that may be damaged or hostile. Nothing is usable until all of it is read.
///
/// ```text
/// let mut reader = Reader::new(file_length);
/// while let Some(count) = reader.needs() { reader.supply(&read_exactly(count))?; }
/// let contents = reader.finish()?;
/// ```
pub struct Reader {
    length: u64,
    offset: u64,
    next: Next,
    started: bool,
    complete: bool,
    contents: Contents,
    attempt_ids: HashSet<String>,
    moves: usize,
    record_bytes: usize,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Header {
    created_at: u64,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PhotoOwner {
    #[serde(rename = "puzzleId")]
    puzzle_id: String,
    #[serde(rename = "type")]
    media_type: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Unreadable {
    id: String,
    #[serde(rename = "saved")]
    _saved: String,
}

impl Reader {
    pub fn new(length: u64) -> Self {
        Self {
            length,
            offset: 0,
            next: Next::Preamble,
            started: false,
            complete: false,
            contents: Contents::default(),
            attempt_ids: HashSet::new(),
            moves: 0,
            record_bytes: 0,
        }
    }

    /// How many bytes to pass to `supply`, continuing from the last ones. Never more than the
    /// file has left, nor more than one photo.
    pub fn needs(&self) -> Option<usize> {
        let wanted = match self.next {
            Next::Preamble => PREAMBLE_BYTES,
            Next::Head => HEAD_BYTES,
            Next::Rest(_, head) => head.rest(),
            Next::Nothing => return None,
        };
        Some(wanted.min(usize::try_from(self.length - self.offset).unwrap_or(usize::MAX)))
    }

    /// After an error, the whole file is to be refused.
    pub fn supply(&mut self, bytes: &[u8]) -> Result<()> {
        if self.needs() != Some(bytes.len()) {
            self.next = Next::Nothing;
            return Err(BackupError::Incomplete);
        }
        let start = self.offset;
        self.offset += bytes.len() as u64;
        match std::mem::replace(&mut self.next, Next::Nothing) {
            Next::Preamble => {
                block::check_preamble(bytes)?;
                self.next = Next::Head;
            }
            Next::Head => {
                let bytes: [u8; HEAD_BYTES] =
                    bytes.try_into().map_err(|_| BackupError::Incomplete)?;
                let head = Head::decode(&bytes)?;
                if head.rest() as u64 > self.length - self.offset {
                    return Err(BackupError::Incomplete);
                }
                self.next = Next::Rest(bytes, head);
            }
            Next::Rest(head_bytes, head) => {
                let (body, checksum) = bytes.split_at(head.json + head.data);
                if block::checksum(&[&head_bytes, body]).to_le_bytes() != checksum {
                    return Err(BackupError::Damaged("checksum"));
                }
                if (head.kind == Kind::Header) == self.started {
                    return Err(BackupError::Damaged("header"));
                }
                self.started = true;
                let (json, data) = body.split_at(head.json);
                if head.kind == Kind::End {
                    return self.end(json);
                }
                if head.kind == Kind::Photo {
                    self.photo(
                        json,
                        data,
                        Photo {
                            media_type: "",
                            offset: start - HEAD_BYTES as u64,
                            length: HEAD_BYTES + bytes.len(),
                            data_start: HEAD_BYTES + head.json,
                            checksum: checksum.try_into().expect("split above"),
                        },
                    )?;
                } else {
                    self.record_bytes += bytes.len();
                    if self.record_bytes > MAX_RECORD_BYTES {
                        return Err(BackupError::TooLarge("records"));
                    }
                    self.record(head.kind, json)?;
                }
                self.next = Next::Head;
            }
            Next::Nothing => return Err(BackupError::Damaged("data after the end")),
        }
        Ok(())
    }

    pub fn finish(self) -> Result<Contents> {
        if self.complete {
            Ok(self.contents)
        } else {
            Err(BackupError::Incomplete)
        }
    }

    fn end(&mut self, json: &[u8]) -> Result<()> {
        if parse::<Counts>(json)? != self.contents.counts {
            return Err(BackupError::Damaged("missing records"));
        }
        if self.offset != self.length {
            return Err(BackupError::Damaged("data after the end"));
        }
        self.complete = true;
        Ok(())
    }

    fn record(&mut self, kind: Kind, json: &[u8]) -> Result<()> {
        match kind {
            Kind::Header => {
                let header: Header = parse(json)?;
                time::validate(header.created_at).map_err(|_| BackupError::Damaged("date"))?;
                self.contents.created_at = header.created_at;
                Ok(())
            }
            Kind::Puzzle | Kind::PuzzleAsSaved => self.puzzle(parse(json)?, kind == Kind::Puzzle),
            Kind::Attempt => self.packed(parse(json)?),
            Kind::AttemptAsSaved => self.attempt_as_saved(json),
            Kind::Unreadable => {
                let saved: Unreadable = parse(json)?;
                if !id_fits(&saved.id) || self.contents.counts.unreadable == MAX_ATTEMPTS {
                    return Err(BackupError::Damaged("unreadable record"));
                }
                self.contents.counts.unreadable += 1;
                Ok(())
            }
            Kind::Photo | Kind::End => unreachable!("handled by the caller"),
        }
    }

    fn puzzle(&mut self, record: PuzzleRecord, whole: bool) -> Result<()> {
        if self.contents.puzzles.len() == MAX_PUZZLES {
            return Err(BackupError::TooLarge("puzzles"));
        }
        let playable = playable(&record);
        if !puzzle_is_readable(&record) || (whole && !puzzle_is_valid(&record, playable.as_ref())) {
            return Err(BackupError::Damaged("puzzle"));
        }
        let index = self.contents.puzzles.len();
        let previous = self.contents.puzzle_index.insert(record.id.clone(), index);
        if previous.is_some() {
            return Err(BackupError::Damaged("repeated puzzle"));
        }
        self.contents.puzzles.push(SavedPuzzle {
            record,
            whole,
            photo: None,
            playable,
        });
        self.contents.counts.puzzles += 1;
        Ok(())
    }

    fn photo(&mut self, json: &[u8], data: &[u8], photo: Photo) -> Result<()> {
        let owner: PhotoOwner = parse(json)?;
        let media_type = image::known(&owner.media_type)
            .filter(|_| image::recognise(data).is_some())
            .ok_or(BackupError::Damaged("photo format"))?;
        let index = self.contents.puzzle_index.get(&owner.puzzle_id);
        let puzzle = index.map(|&index| &mut self.contents.puzzles[index]);
        let slot = puzzle
            .map(|puzzle| &mut puzzle.photo)
            .filter(|slot| slot.is_none())
            .ok_or(BackupError::Damaged("photo owner"))?;
        *slot = Some(Photo {
            media_type,
            ..photo
        });
        self.contents.counts.photos += 1;
        Ok(())
    }

    fn packed(&mut self, packed: PackedAttempt) -> Result<()> {
        let puzzle = self
            .saved_puzzle(&packed.puzzle_id)?
            .playable
            .as_ref()
            .ok_or(BackupError::Damaged("attempt on a draft"))?;
        if !id_fits(&packed.id) {
            return Err(BackupError::Damaged("attempt"));
        }
        // Replaying is the validation. The result is dropped because it is much larger.
        packed.unpack(puzzle)?;
        self.count_attempt(&packed.id, packed.moves.len())?;
        self.contents.attempts.push(SavedAttempt::Whole(packed));
        Ok(())
    }

    fn attempt_as_saved(&mut self, json: &[u8]) -> Result<()> {
        let record: AttemptRecord = parse(json)?;
        self.saved_puzzle(&record.puzzle_id)?;
        if !attempt_is_readable(&record) {
            return Err(BackupError::Damaged("attempt"));
        }
        self.count_attempt(&record.id, record.moves.len())?;
        self.contents.attempts.push(SavedAttempt::AsSaved {
            id: record.id,
            puzzle_id: record.puzzle_id,
            json: json.to_vec(),
        });
        Ok(())
    }

    fn saved_puzzle(&self, id: &str) -> Result<&SavedPuzzle> {
        let index = self.contents.puzzle_index.get(id);
        index
            .map(|&index| &self.contents.puzzles[index])
            .ok_or(BackupError::Damaged("attempt without its puzzle"))
    }

    fn count_attempt(&mut self, id: &str, moves: usize) -> Result<()> {
        self.moves += moves;
        if self.contents.attempts.len() == MAX_ATTEMPTS || self.moves > MAX_MOVES {
            return Err(BackupError::TooLarge("attempts"));
        }
        if !self.attempt_ids.insert(id.to_owned()) {
            return Err(BackupError::Damaged("repeated attempt"));
        }
        self.contents.counts.attempts += 1;
        Ok(())
    }
}

fn parse<T: DeserializeOwned>(json: &[u8]) -> Result<T> {
    serde_json::from_slice(json).map_err(|_| BackupError::Damaged("record"))
}
