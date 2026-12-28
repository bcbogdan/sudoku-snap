//! The puzzle built into the trial.

use sudoku_core::{
    board::Board,
    error::Result,
    puzzle::{DraftPuzzle, FinalizedPuzzle},
};

const NAME: &str = "Desktop trial";
const CLUES: &str =
    "530070000600195000098000060800060003400803001700020006060000280000419005000080079";

pub fn built_in(now: u64) -> Result<FinalizedPuzzle> {
    DraftPuzzle::new("desktop-trial".into(), NAME, Board::parse(CLUES)?, now)?.finalize(now)
}
