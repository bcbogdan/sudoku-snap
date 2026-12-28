//! Browser binding. A session stays resident in Wasm, so what crosses the boundary per
//! move is a few numbers in and one bounded JSON projection out, whatever the history.
#![allow(
    clippy::too_many_arguments,
    reason = "scalars cross the Wasm boundary without encoding"
)]

use serde_json::json;
use sudoku_core::{
    board::{Board, CellIndex, Digit},
    difficulty::Difficulty,
    generator,
    puzzle::{DraftPuzzle, FinalizedPuzzle},
    session::{Candidate, Command, CommandContext, Effect, SavedTiming, Session},
    solver,
    time::MAX_SAFE_INTEGER,
};
use wasm_bindgen::prelude::*;

type Result<T> = std::result::Result<T, JsError>;

fn board(clues: &[u8]) -> Result<Board> {
    Ok(Board::try_from(clues.to_vec())?)
}

fn integer(value: f64) -> Result<u64> {
    if value.fract() == 0.0 && (0.0..=MAX_SAFE_INTEGER as f64).contains(&value) {
        Ok(value as u64)
    } else {
        Err(JsError::new("Expected a nonnegative safe integer."))
    }
}

/// The name and dates of a puzzle never affect play, so hosts do not send them.
fn puzzle(id: String, clues: &[u8]) -> Result<FinalizedPuzzle> {
    Ok(DraftPuzzle::new(id, "Puzzle", board(clues)?, 0)?.finalize(0)?)
}

/// Returns the solution count (0, 1, or 2 for several) followed by the first solution.
#[wasm_bindgen]
pub fn solve(clues: &[u8]) -> Result<Vec<u8>> {
    let result = solver::solve(&board(clues)?)?;
    let mut encoded = vec![result.count];
    if let Some(solution) = result.solution {
        encoded.extend(solution.cells());
    }
    Ok(encoded)
}

#[wasm_bindgen]
pub enum Level {
    Easy,
    Medium,
    Hard,
    Expert,
}

/// Returns the 81 clues. The same level and seed always give the same puzzle.
#[wasm_bindgen]
pub fn generate(level: Level, seed: u64) -> Result<Vec<u8>> {
    let difficulty = match level {
        Level::Easy => Difficulty::Easy,
        Level::Medium => Difficulty::Medium,
        Level::Hard => Difficulty::Hard,
        Level::Expert => Difficulty::Expert,
    };
    Ok(generator::generate(difficulty, seed)?.clues.into())
}

/// Returns the JSON record of a new attempt.
#[wasm_bindgen(js_name = startAttempt)]
pub fn start_attempt(puzzle_id: String, clues: &[u8], id: String, at: f64) -> Result<String> {
    let session = Session::new(id, &puzzle(puzzle_id, clues)?, integer(at)?)?;
    Ok(serde_json::to_string(session.record())?)
}

#[wasm_bindgen]
pub enum MoveKind {
    Entry,
    Note,
    Undo,
}

#[wasm_bindgen]
pub struct GameSession {
    inner: Session,
    prepared: Option<Candidate>,
}

#[wasm_bindgen]
impl GameSession {
    /// Validates the whole saved history once; the only call whose cost grows with it.
    pub fn restore(puzzle_id: String, clues: &[u8], attempt: &str) -> Result<GameSession> {
        let puzzle = puzzle(puzzle_id, clues)?;
        Ok(Self {
            inner: Session::restore(&puzzle, serde_json::from_str(attempt)?)?,
            prepared: None,
        })
    }

    /// Returns `{ header, move }`, or undefined when there is nothing to save. The result
    /// becomes session state only on `commit`; preparing again discards it.
    pub fn prepare(
        &mut self,
        kind: MoveKind,
        cell: u8,
        value: u8,
        check: bool,
        at: f64,
        active_ms: Option<f64>,
        last_active_end: Option<f64>,
    ) -> Result<Option<String>> {
        self.prepared = None;
        let command = match kind {
            MoveKind::Undo => Command::Undo,
            MoveKind::Note => Command::ToggleNote {
                cell: CellIndex::try_from(cell)?,
                value: Digit::new(value)?,
            },
            MoveKind::Entry => Command::SetEntry {
                cell: CellIndex::try_from(cell)?,
                value: Digit::new(value)?,
                check,
            },
        };
        let saved_timing = active_ms
            .map(|active_ms| {
                Ok::<_, JsError>(SavedTiming {
                    active_ms: integer(active_ms)?,
                    last_active_end: last_active_end.map(integer).transpose()?,
                })
            })
            .transpose()?;
        let candidate = self.inner.prepare(
            command,
            CommandContext {
                at: integer(at)?,
                saved_timing,
                focused_interval: None,
                normalize_legacy_time: true,
            },
        )?;
        let projection = (candidate.effect() != Effect::Unchanged).then(|| {
            let header = candidate.header();
            json!({
                "header": {
                    "revision": header.revision,
                    "completedAt": header.completed_at,
                    "durationMs": header.duration_ms,
                    "activeMs": header.active_ms,
                },
                "move": candidate.appended_move(),
            })
            .to_string()
        });
        self.prepared = Some(candidate);
        Ok(projection)
    }

    /// Call only after the prepared move is durably saved.
    pub fn commit(&mut self) -> Result<()> {
        let candidate = self
            .prepared
            .take()
            .ok_or_else(|| JsError::new("No prepared move to commit."))?;
        Ok(self.inner.accept(candidate)?)
    }
}
