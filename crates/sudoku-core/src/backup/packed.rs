//! Attempts without their board positions. Every position follows from the clues and the
//! moves, and saving them all would make a history about 15 times larger.
use serde::{Deserialize, Serialize};

use super::{BackupError, MAX_MOVES_PER_ATTEMPT, Result};
use crate::{
    attempt::{Attempt, Edit, transition},
    board::{CellIndex, Digit},
    puzzle::FinalizedPuzzle,
    record::{AttemptRecord, MoveKind, MoveRecord, PositionRecord},
};

const ENTRY: u8 = 0;
const MISTAKE: u8 = 1;
const NOTE: u8 = 2;
const UNDO: u8 = 3;

/// Kind, cell, value, time played and elapsed milliseconds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PackedMove(u8, CellIndex, Digit, u64, u64);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PackedAttempt {
    pub id: String,
    pub puzzle_id: String,
    started_at: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    active_ms: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    last_active_end: Option<u64>,
    pub moves: Vec<PackedMove>,
}

impl PackedAttempt {
    /// Only for a validated attempt: that is what proves its positions can be left out.
    pub fn pack(attempt: &Attempt) -> Self {
        let record = attempt.record();
        let mut mistakes = record.initial.mistakes;
        let moves = record.moves.iter().map(|played| {
            let kind = match played.kind {
                MoveKind::Entry if played.position.mistakes != mistakes => MISTAKE,
                MoveKind::Entry => ENTRY,
                MoveKind::Note => NOTE,
                MoveKind::Undo => UNDO,
            };
            mistakes = played.position.mistakes;
            PackedMove(
                kind,
                played.cell,
                played.value,
                played.at,
                played.elapsed_ms,
            )
        });
        Self {
            moves: moves.collect(),
            id: record.id.clone(),
            puzzle_id: record.puzzle_id.clone(),
            started_at: record.started_at,
            active_ms: record.active_ms,
            last_active_end: record.last_active_end,
        }
    }

    /// Replays the moves, then applies the rules for any saved attempt to the result.
    pub fn unpack(&self, puzzle: &FinalizedPuzzle) -> Result<AttemptRecord> {
        let invalid = BackupError::Damaged("attempt");
        if self.moves.len() > MAX_MOVES_PER_ATTEMPT {
            return Err(BackupError::TooLarge("moves in one attempt"));
        }
        let initial = PositionRecord::initial(puzzle.clues());
        let mut moves: Vec<MoveRecord> = Vec::with_capacity(self.moves.len());
        let mut active = Vec::new();
        for &PackedMove(kind, cell, value, at, elapsed_ms) in &self.moves {
            let before = |index: usize| match index {
                0 => &initial,
                _ => &moves[index - 1].position,
            };
            let (kind, undo_of, position) = if kind == UNDO {
                let target = active.pop().ok_or(invalid.clone())?;
                (MoveKind::Undo, Some(target), before(target).clone())
            } else {
                let edit = Edit {
                    cell,
                    value,
                    note: kind == NOTE,
                    check: kind == MISTAKE,
                };
                let old = before(moves.len());
                let (position, played) = transition(old, puzzle, edit)
                    .ok()
                    .flatten()
                    .ok_or(invalid.clone())?;
                // One spelling per move: an entry is a mistake exactly when it adds one.
                let expected = match played {
                    MoveKind::Note => NOTE,
                    _ if position.mistakes != old.mistakes => MISTAKE,
                    _ => ENTRY,
                };
                if kind != expected {
                    return Err(invalid);
                }
                active.push(moves.len());
                (played, None, position)
            };
            moves.push(MoveRecord {
                cell,
                kind,
                undo_of,
                value,
                at,
                elapsed_ms,
                position,
            });
        }
        let finished = moves.last().filter(|last| last.position.board.complete());
        let record = AttemptRecord {
            id: self.id.clone(),
            puzzle_id: self.puzzle_id.clone(),
            started_at: self.started_at,
            completed_at: finished.map(|last| last.at),
            duration_ms: finished.map(|last| last.elapsed_ms),
            active_ms: self.active_ms,
            last_active_end: self.last_active_end,
            initial,
            revision: moves.len() as u64,
            moves,
        };
        Ok(Attempt::from_record(record, puzzle)
            .map_err(|_| invalid)?
            .record)
    }
}
