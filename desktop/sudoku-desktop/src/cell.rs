//! One square of a board, as it is drawn and spoken. Has no UI types.

use std::fmt;

use sudoku_core::board::{Board, CellIndex, Digit, NoteSet, peers};

pub const SIDE: usize = 9;
pub const CELLS: usize = SIDE * SIDE;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    Up,
    Down,
    Left,
    Right,
}

/// Why a square needs the player's attention.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Flag {
    /// Not the number in the solution.
    Incorrect,
    /// The same clue is already in this row, column or box.
    Repeated,
    /// The photo reader was not sure.
    Uncertain,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cell {
    pub index: CellIndex,
    pub value: Digit,
    pub notes: NoteSet,
    pub given: bool,
    pub flag: Option<Flag>,
    pub selected: bool,
    pub peer: bool,
    pub matches_selection: bool,
    /// The move a replay stands on was made here.
    pub replayed: bool,
}

impl Cell {
    pub fn on(board: &Board, index: CellIndex, selected: CellIndex) -> Self {
        let value = board.get(index);
        Self {
            index,
            value,
            notes: NoteSet::default(),
            given: false,
            flag: None,
            selected: index == selected,
            peer: peers(selected, index),
            matches_selection: value != Digit::EMPTY && value == board.get(selected),
            replayed: false,
        }
    }
}

pub fn all_cells() -> impl Iterator<Item = CellIndex> {
    (0..CELLS).filter_map(|index| CellIndex::new(index).ok())
}

/// Stops at the edges, as the web board does.
pub fn neighbour(from: CellIndex, direction: Direction) -> CellIndex {
    let cell = from.get();
    let (row, column) = (cell / SIDE, cell % SIDE);
    let next = match direction {
        Direction::Up if row > 0 => cell - SIDE,
        Direction::Down if row < SIDE - 1 => cell + SIDE,
        Direction::Left if column > 0 => cell - 1,
        Direction::Right if column < SIDE - 1 => cell + 1,
        _ => cell,
    };
    CellIndex::new(next).unwrap_or(from)
}

/// How many of each digit are still to be placed, for digits 1 to 9.
pub fn remaining(board: &Board) -> [usize; SIDE] {
    let mut remaining = [SIDE; SIDE];
    for &value in board.cells() {
        if let Some(left) = usize::from(value)
            .checked_sub(1)
            .and_then(|digit| remaining.get_mut(digit))
        {
            *left = left.saturating_sub(1);
        }
    }
    remaining
}

pub fn place(cell: CellIndex) -> String {
    let (row, column) = (cell.get() / SIDE + 1, cell.get() % SIDE + 1);
    format!("Row {row}, column {column}")
}

/// Everything about the square in the order it matters. It is all one name because not every
/// screen reader reads a separate description.
impl fmt::Display for Cell {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&place(self.index))?;
        if self.value == Digit::EMPTY {
            f.write_str(", empty")?;
        } else {
            write!(f, ", {}", self.value.get())?;
        }
        if self.given {
            f.write_str(", given")?;
        }
        if self.notes != NoteSet::default() {
            f.write_str(", pencil notes")?;
            for digit in self.notes.digits() {
                write!(f, " {}", digit.get())?;
            }
        }
        f.write_str(match self.flag {
            None => "",
            Some(Flag::Incorrect) => ", incorrect number",
            Some(Flag::Repeated) => ", repeats a clue in its row, column or box",
            Some(Flag::Uncertain) => ", needs review",
        })?;
        f.write_str(if self.replayed {
            ", current replay move"
        } else {
            ""
        })
    }
}
