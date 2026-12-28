//! What just happened, and how to say it.

use std::fmt;

use sudoku_core::{
    board::{CellIndex, Digit},
    time::duration_label,
};

use crate::cell::{Cell, Flag};

const LOCKED: &str = "This attempt is locked.";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Event {
    Entered(Cell),
    Erased(CellIndex),
    Note { value: Digit, added: bool },
    Undone(Cell),
    Completed { elapsed_ms: u64 },
    NotesMode(bool),
    Check(bool),
    Unchanged,
    NothingToUndo,
    GivenCell(CellIndex),
    Locked,
}

impl fmt::Display for Event {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Entered(cell) if cell.flag == Some(Flag::Incorrect) => {
                write!(f, "{} entered. Incorrect number.", cell.value.get())
            }
            Self::Entered(cell) => write!(f, "{} entered.", cell.value.get()),
            Self::Erased(_) => f.write_str("Cell erased."),
            Self::Note { value, added: true } => write!(f, "Pencil note {} added.", value.get()),
            Self::Note { value, .. } => write!(f, "Pencil note {} removed.", value.get()),
            Self::Undone(cell) => write!(f, "Move undone. {cell}."),
            Self::Completed { elapsed_ms } => {
                write!(f, "Completed in {}. {LOCKED}", time_label(*elapsed_ms))
            }
            Self::NotesMode(true) => f.write_str("Pencil notes on."),
            Self::NotesMode(false) => f.write_str("Pencil notes off."),
            Self::Check(true) => f.write_str("Mistake check on."),
            Self::Check(false) => f.write_str("Mistake check off."),
            Self::Unchanged => f.write_str("Nothing to change here."),
            Self::NothingToUndo => f.write_str("Nothing to undo."),
            Self::GivenCell(_) => f.write_str("This number is given and cannot be changed."),
            Self::Locked => f.write_str(LOCKED),
        }
    }
}

pub fn time_label(elapsed_ms: u64) -> String {
    duration_label(i64::try_from(elapsed_ms).unwrap_or(i64::MAX))
}
