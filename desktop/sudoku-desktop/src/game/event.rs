//! What just happened, and how to say it.

use std::fmt;

use sudoku_core::{
    board::{CellIndex, Digit, NoteSet},
    time::duration_label,
};

use super::{Cell, SIDE};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Event {
    Entered(Cell),
    Erased(CellIndex),
    Note { value: Digit, added: bool },
    Undone(Cell),
    Completed { elapsed_ms: u64, mistakes: u64 },
    NotesMode(bool),
    Check(bool),
    Restarted,
    Unchanged,
    NothingToUndo,
    GivenCell(CellIndex),
    Locked,
}

impl fmt::Display for Event {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Entered(cell) if cell.mistake => {
                write!(f, "{} entered. Incorrect number.", cell.value.get())
            }
            Self::Entered(cell) => write!(f, "{} entered.", cell.value.get()),
            Self::Erased(_) => f.write_str("Cell erased."),
            Self::Note { value, added: true } => write!(f, "Note {} added.", value.get()),
            Self::Note { value, .. } => write!(f, "Note {} removed.", value.get()),
            Self::Undone(cell) => write!(f, "Move undone. {cell}."),
            Self::Completed {
                elapsed_ms,
                mistakes,
            } => {
                let time = duration_label(i64::try_from(*elapsed_ms).unwrap_or(i64::MAX));
                let noun = if *mistakes == 1 {
                    "mistake"
                } else {
                    "mistakes"
                };
                write!(f, "Puzzle solved in {time} with {mistakes} {noun}.")
            }
            Self::NotesMode(true) => f.write_str("Pencil notes on."),
            Self::NotesMode(false) => f.write_str("Pencil notes off."),
            Self::Check(true) => f.write_str("Mistake check on."),
            Self::Check(false) => f.write_str("Mistake check off."),
            Self::Restarted => f.write_str("New attempt started."),
            Self::Unchanged => f.write_str("Nothing to change here."),
            Self::NothingToUndo => f.write_str("Nothing to undo."),
            Self::GivenCell(_) => f.write_str("This number is given and cannot be changed."),
            Self::Locked => f.write_str("This puzzle is solved. Start again to play."),
        }
    }
}

pub fn place(cell: CellIndex) -> String {
    let (row, column) = (cell.get() / SIDE + 1, cell.get() % SIDE + 1);
    format!("Row {row}, column {column}")
}

/// Row, column, value, whether it is given, notes and mistake, in the order they matter.
/// It is all one name because not every screen reader reads a separate description.
impl fmt::Display for Cell {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&place(self.index))?;
        if self.value != Digit::EMPTY {
            let origin = if self.given { "given" } else { "entered" };
            write!(f, ", {}, {origin}", self.value.get())?;
        } else {
            f.write_str(", empty")?;
        }
        if self.notes != NoteSet::default() {
            let label = if self.notes.bits().count_ones() == 1 {
                "note"
            } else {
                "notes"
            };
            write!(f, ", {label}")?;
            for digit in self.notes.digits() {
                write!(f, " {}", digit.get())?;
            }
        }
        if self.mistake {
            f.write_str(", incorrect")?;
        }
        Ok(())
    }
}
