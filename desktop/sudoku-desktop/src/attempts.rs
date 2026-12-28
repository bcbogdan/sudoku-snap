//! What the page of one puzzle says about its attempts. Has no UI types.

use sudoku_core::{
    board::Board,
    puzzle::FinalizedPuzzle,
    record::{AttemptRecord, PositionRecord},
    session::Session,
};
use sudoku_store::SavedAttempt;

/// Newest first, numbered from the oldest.
#[derive(Debug)]
pub struct Attempts {
    pub rows: Vec<AttemptRow>,
}

#[derive(Debug)]
pub struct AttemptRow {
    pub id: String,
    pub number: usize,
    pub started_at: u64,
    /// Missing if the saved moves cannot be read at all.
    pub result: Option<AttemptResult>,
}

#[derive(Debug, Clone)]
pub struct AttemptResult {
    pub completed: bool,
    /// False if the moves do not add up. They can still be replayed.
    pub whole: bool,
    pub moves: usize,
    pub mistakes: u64,
    pub filled: usize,
    pub to_fill: usize,
    pub elapsed_ms: Option<u64>,
    pub board: Board,
}

impl Attempts {
    pub fn new(puzzle: &FinalizedPuzzle, saved: Vec<SavedAttempt>) -> Self {
        let count = saved.len();
        let rows = saved.into_iter().enumerate().map(|(place, attempt)| {
            let result = attempt.record.map(|record| summarise(puzzle, record));
            AttemptRow {
                id: attempt.id,
                number: count - place,
                started_at: attempt.started_at,
                result,
            }
        });
        Self {
            rows: rows.collect(),
        }
    }

    /// The newest attempt that can still be played.
    pub fn to_continue(&self) -> Option<&AttemptRow> {
        self.rows.iter().find(|row| {
            let result = row.result.as_ref();
            result.is_some_and(|result| !result.completed && result.whole)
        })
    }

    /// The one that shows where the puzzle stands.
    pub fn to_show(&self) -> Option<&AttemptResult> {
        let readable = || self.rows.iter().filter_map(|row| row.result.as_ref());
        readable()
            .find(|result| !result.completed)
            .or(readable().next())
    }

    fn completed(&self) -> impl Iterator<Item = &AttemptResult> {
        let results = self.rows.iter().filter_map(|row| row.result.as_ref());
        results.filter(|result| result.completed)
    }

    pub fn completed_count(&self) -> usize {
        self.completed().count()
    }

    /// Missing if none is completed, or if one of them does not know its time.
    pub fn best_ms(&self) -> Option<u64> {
        let times: Option<Vec<u64>> = self.completed().map(|result| result.elapsed_ms).collect();
        times?.into_iter().min()
    }

    pub fn total_ms(&self) -> Option<u64> {
        let results = self.rows.iter().filter_map(|row| row.result.as_ref());
        results.map(|result| result.elapsed_ms).sum()
    }
}

fn summarise(puzzle: &FinalizedPuzzle, record: AttemptRecord) -> AttemptResult {
    let clues = puzzle.clues();
    let last = record.moves.last();
    let PositionRecord {
        board, mistakes, ..
    } = last.map_or(&record.initial, |played| &played.position);
    let to_fill = |cell: &(&u8, &u8)| *cell.0 == 0;
    let cells = || clues.cells().iter().zip(board.cells()).filter(to_fill);
    let completed = record.completed_at.is_some();
    AttemptResult {
        completed,
        moves: record.moves.len(),
        mistakes: *mistakes,
        filled: cells().filter(|(_, value)| **value != 0).count(),
        to_fill: cells().count(),
        elapsed_ms: if completed {
            record.duration_ms
        } else {
            let last_move = last.map_or(0, |played| played.elapsed_ms);
            Some(record.active_ms.unwrap_or(last_move))
        },
        board: board.clone(),
        whole: Session::restore(puzzle, record).is_ok(),
    }
}

#[cfg(test)]
mod tests {
    use sudoku_core::puzzle::DraftPuzzle;

    use super::*;

    const CLUES: &str =
        "530070000600195000098000060800060003400803001700020006060000280000419005000080079";

    fn puzzle() -> FinalizedPuzzle {
        let clues = Board::parse(CLUES).unwrap();
        let draft = DraftPuzzle::new("p".into(), "Quiet Meadow", clues, 1).unwrap();
        draft.finalize(1).unwrap()
    }

    fn attempt(id: &str, change: impl FnOnce(&mut AttemptRecord)) -> SavedAttempt {
        let session = Session::new(id.into(), &puzzle(), 1).unwrap();
        let mut record = session.record().clone();
        change(&mut record);
        SavedAttempt {
            id: id.into(),
            started_at: 1,
            record: Some(record),
        }
    }

    fn completed(id: &str, duration_ms: Option<u64>) -> SavedAttempt {
        attempt(id, |record| {
            record.completed_at = Some(9);
            record.duration_ms = duration_ms;
        })
    }

    #[test]
    fn attempts_are_numbered_from_the_oldest() {
        let unreadable = SavedAttempt {
            id: "newest".into(),
            started_at: 3,
            record: None,
        };
        let skewed = attempt("skewed", |record| record.revision = 7);
        let whole = attempt("whole", |record| record.active_ms = Some(500));
        let saved = vec![unreadable, skewed, whole, completed("done", Some(200))];
        let attempts = Attempts::new(&puzzle(), saved);
        let numbers: Vec<_> = attempts.rows.iter().map(|row| row.number).collect();
        assert_eq!(numbers, [4, 3, 2, 1]);
        assert_eq!(attempts.to_continue().unwrap().id, "whole");
        assert_eq!(attempts.completed_count(), 1);
        assert_eq!(attempts.best_ms(), Some(200));
        assert_eq!(attempts.total_ms(), Some(700));
        let shown = attempts.to_show().unwrap();
        assert!(!shown.whole && !shown.completed);
        assert_eq!((shown.filled, shown.to_fill), (0, 51));
    }

    #[test]
    fn a_time_that_is_not_known_is_not_guessed() {
        let saved = vec![completed("a", None), completed("b", Some(200))];
        let attempts = Attempts::new(&puzzle(), saved);
        assert_eq!((attempts.best_ms(), attempts.total_ms()), (None, None));
        let none = Attempts::new(&puzzle(), Vec::new());
        assert_eq!((none.best_ms(), none.total_ms()), (None, Some(0)));
    }
}
