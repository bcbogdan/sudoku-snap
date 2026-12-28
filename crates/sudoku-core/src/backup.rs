//! One file holding a whole collection. `docs/backup-format.md` describes every byte.
//!
//! Hosts own the file, so nothing here reads or writes one. [`Writer`] returns the bytes to
//! append, [`Reader`] asks for the bytes it needs next, and [`RestorePlan`] decides what each
//! record means for a collection that already has records of its own.
mod block;
mod image;
mod packed;
mod read;
mod restore;
mod write;

use std::fmt;

use crate::{
    board::Board,
    puzzle::{DraftPuzzle, FinalizedPuzzle},
    record::{AttemptRecord, PositionRecord, PuzzleRecord, PuzzleStatus},
    time,
};

pub use read::{Contents, Photo, Reader, SavedPuzzle};
pub use restore::{Local, Placement, RestorePlan, Summary};
pub use write::{Kept, PhotoBlock, Writer};

/// Files with a higher version are refused: any change to the format raises it.
pub const VERSION: u32 = 1;

/// Larger than any photo the apps accept, or any history a person can play.
pub const MAX_PHOTO_BYTES: usize = 32 * 1024 * 1024;
const MAX_JSON_BYTES: usize = 32 * 1024 * 1024;
pub const MAX_PUZZLES: usize = 10_000;
pub const MAX_ATTEMPTS: usize = 50_000;
pub const MAX_MOVES_PER_ATTEMPT: usize = 50_000;
/// Both limits also bound what a host holds in memory, because photos stay in the file.
pub const MAX_MOVES: usize = 2_000_000;
pub const MAX_RECORD_BYTES: usize = 128 * 1024 * 1024;

const MAX_ID_BYTES: usize = 256;
const MAX_TEXT_BYTES: usize = 4096;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BackupError {
    NotABackup,
    NewerVersion(u32),
    /// The file ends early, usually because a download or copy was interrupted.
    Incomplete,
    /// The reason is for logs; players only learn that the file is damaged.
    Damaged(&'static str),
    TooLarge(&'static str),
    /// A host asked to save something the format cannot hold.
    Unsupported(&'static str),
}
impl fmt::Display for BackupError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::NotABackup => "This file is not a Sudoku Snap backup.",
            Self::NewerVersion(_) => {
                "This backup was made by a newer version of Sudoku Snap. Update this app, then try again."
            }
            Self::Incomplete => {
                "This backup is incomplete. It may not have finished downloading or copying. Try copying it again."
            }
            Self::Damaged(_) => "This backup is damaged and cannot be restored.",
            Self::TooLarge(_) => "This is more than one backup file can hold.",
            Self::Unsupported(_) => "This record cannot be saved in a backup.",
        })
    }
}
impl std::error::Error for BackupError {}
pub type Result<T> = std::result::Result<T, BackupError>;

/// What a finished file holds. The last block repeats these, so a missing block is noticed.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Counts {
    pub puzzles: usize,
    pub photos: usize,
    pub attempts: usize,
    pub unreadable: usize,
}

/// Names and dates never affect play, so a puzzle with odd ones still validates attempts.
fn playable(record: &PuzzleRecord) -> Option<FinalizedPuzzle> {
    if record.status != PuzzleStatus::Ready {
        return None;
    }
    playable_clues(&record.id, &record.clues)
}
fn playable_clues(id: &str, clues: &Board) -> Option<FinalizedPuzzle> {
    DraftPuzzle::new(id.to_owned(), "Puzzle", clues.clone(), 0)
        .and_then(|draft| draft.finalize(0))
        .ok()
}

/// The rules for new puzzles. `playable` avoids solving the clues twice.
fn puzzle_is_valid(record: &PuzzleRecord, playable: Option<&FinalizedPuzzle>) -> bool {
    record.validate_metadata().is_ok()
        && (record.status == PuzzleStatus::Draft || playable.is_some())
}

/// What the apps can still show, even if the record breaks a rule for new ones.
fn puzzle_is_readable(record: &PuzzleRecord) -> bool {
    id_fits(&record.id)
        && !record.name.is_empty()
        && record.name.len() <= MAX_TEXT_BYTES
        && record
            .share_key
            .as_ref()
            .is_none_or(|key| key.len() <= MAX_TEXT_BYTES)
        && record.uncertain.len() <= 81
        && [record.created_at, record.updated_at, record.revision]
            .into_iter()
            .all(|value| time::validate(value).is_ok())
}

/// A damaged history the apps can still replay, but not continue.
fn attempt_is_readable(record: &AttemptRecord) -> bool {
    let shown = |position: &PositionRecord| {
        position.notes.len() == 81 && time::validate(position.mistakes).is_ok()
    };
    let times = [
        Some(record.started_at),
        record.completed_at,
        record.duration_ms,
        record.active_ms,
        record.last_active_end,
        Some(record.revision),
    ];
    id_fits(&record.id)
        && record.moves.len() <= MAX_MOVES_PER_ATTEMPT
        && times
            .into_iter()
            .flatten()
            .all(|v| time::validate(v).is_ok())
        && shown(&record.initial)
        && record.moves.iter().enumerate().all(|(index, played)| {
            shown(&played.position)
                && time::validate(played.at).is_ok()
                && time::validate(played.elapsed_ms).is_ok()
                && played.undo_of.is_none_or(|target| target < index)
        })
}

fn id_fits(id: &str) -> bool {
    !id.is_empty() && id.len() <= MAX_ID_BYTES
}
