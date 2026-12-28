#![allow(dead_code, reason = "each test file uses its own part of this")]

use sudoku_core::{
    board::{Board, CellIndex, Digit},
    puzzle::{DraftPuzzle, FinalizedPuzzle},
    session::{Command, CommandContext, Session},
    time::ActiveInterval,
};
use sudoku_store::{Result, Store};

pub const START: u64 = 1_000_000;
const CLUES: &str =
    "530070000600195000098000060800060003400803001700020006060000280000419005000080079";

pub fn puzzle(id: &str) -> FinalizedPuzzle {
    let clues = Board::parse(CLUES).unwrap();
    let draft = DraftPuzzle::new(id.into(), "Quiet Meadow 1A2B", clues, START).unwrap();
    draft.finalize(START).unwrap()
}

/// Saves a new puzzle with one attempt.
pub fn start(store: &Store, id: &str) -> Session {
    let puzzle = puzzle(&format!("{id}-puzzle"));
    let session = Session::new(id.into(), &puzzle, START).unwrap();
    store.add_game(puzzle.record(), session.record()).unwrap();
    session
}

pub fn reopen(store: &Store, id: &str) -> Session {
    let record = store.attempt(id).unwrap();
    let puzzle = FinalizedPuzzle::from_record(store.puzzle(&record.puzzle_id).unwrap()).unwrap();
    Session::restore(&puzzle, record).unwrap()
}

pub fn cell(index: usize) -> CellIndex {
    CellIndex::new(index).unwrap()
}

pub fn digit(value: u8) -> Digit {
    Digit::new(value).unwrap()
}

/// Never completes the puzzle, however often it is called.
pub fn endless_move(step: u64) -> Command {
    match step % 7 {
        6 => Command::Undo,
        5 => Command::ToggleNote {
            cell: cell(3),
            value: digit(1 + (step / 7 % 9) as u8),
        },
        _ => Command::SetEntry {
            cell: cell(2),
            value: digit(1 + (step % 9) as u8),
            check: true,
        },
    }
}

pub fn play(store: &Store, session: &mut Session, command: Command, at: u64) -> Result<()> {
    let record = session.record();
    let candidate = store.record(&record.id, record.revision, |saved_timing| {
        session.prepare(
            command,
            CommandContext {
                at,
                saved_timing,
                focused_interval: Some(ActiveInterval::new(at.saturating_sub(10), at)?),
                normalize_legacy_time: false,
            },
        )
    })?;
    session.accept(candidate)?;
    Ok(())
}
