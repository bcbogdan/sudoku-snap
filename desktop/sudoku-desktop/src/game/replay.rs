use std::fmt;

use sudoku_core::{
    board::{Board, CellIndex, Digit},
    record::{AttemptRecord, MoveKind, MoveRecord, PositionRecord},
};

use crate::{
    cell::{Cell, Direction, Flag, neighbour, place},
    dates::date_and_time,
};

/// Steps through the moves of an attempt without changing it. Every position is already in the
/// record, so this also works for a history whose moves do not add up.
#[derive(Debug)]
pub struct Replay {
    attempt: AttemptRecord,
    clues: Board,
    /// Marks mistakes, if there is one.
    solution: Option<Board>,
    /// How many moves are on the board.
    step: usize,
    selected: CellIndex,
}

impl Replay {
    /// Starts at the latest move, and on its square if none is given.
    pub fn new(
        attempt: AttemptRecord,
        clues: Board,
        solution: Option<Board>,
        selected: Option<CellIndex>,
    ) -> Self {
        let last = attempt.moves.last().map(|last| last.cell);
        Self {
            step: attempt.moves.len(),
            attempt,
            clues,
            solution,
            selected: selected.or(last).unwrap_or_else(first_cell),
        }
    }

    pub fn step(&self) -> usize {
        self.step
    }

    pub fn move_count(&self) -> usize {
        self.attempt.moves.len()
    }

    pub fn selected(&self) -> CellIndex {
        self.selected
    }

    pub fn select(&mut self, cell: CellIndex) {
        self.selected = cell;
    }

    pub fn move_selection(&mut self, direction: Direction) {
        self.selected = neighbour(self.selected, direction);
    }

    /// Returns whether that changed anything.
    pub fn go_to(&mut self, step: usize) -> bool {
        let step = step.min(self.move_count());
        let changed = step != self.step;
        self.step = step;
        changed
    }

    pub fn move_by(&mut self, steps: isize) -> bool {
        self.go_to(self.step.saturating_add_signed(steps))
    }

    fn last_move(&self) -> Option<&MoveRecord> {
        self.attempt.moves.get(self.step.checked_sub(1)?)
    }

    fn position(&self) -> &PositionRecord {
        self.last_move()
            .map_or(&self.attempt.initial, |played| &played.position)
    }

    /// Marks mistakes only if `check` is set, as while playing.
    pub fn cell(&self, index: CellIndex, check: bool) -> Cell {
        let position = self.position();
        let given = self.clues.get(index) != Digit::EMPTY;
        let cell = Cell::on(&position.board, index, self.selected);
        let incorrect = |solution: &Board| {
            check && !given && cell.value != Digit::EMPTY && cell.value != solution.get(index)
        };
        Cell {
            // Longer notes than squares cannot be saved, but a history like this is not trusted.
            notes: position.notes.get(index.get()).copied().unwrap_or_default(),
            given,
            flag: self
                .solution
                .as_ref()
                .is_some_and(incorrect)
                .then_some(Flag::Incorrect),
            replayed: self.last_move().is_some_and(|played| played.cell == index),
            // A replay is about the moves, so nothing else is marked.
            peer: false,
            matches_selection: false,
            ..cell
        }
    }

    pub fn place(&self) -> String {
        format!("Move {} of {}", self.step, self.move_count())
    }

    /// What the last move on the board was, and when.
    pub fn description(&self) -> String {
        match self.last_move() {
            Some(played) => format!(
                "{} · {} · {}",
                Description(played),
                place(played.cell),
                date_and_time(played.at)
            ),
            None => format!(
                "Original puzzle · {}",
                date_and_time(self.attempt.started_at)
            ),
        }
    }

    /// The same for the ear, without the date.
    pub fn spoken(&self) -> String {
        match self.last_move() {
            Some(played) => format!(
                "{}. {}. {}.",
                self.place(),
                Description(played),
                place(played.cell)
            ),
            None => format!("{}. Original puzzle.", self.place()),
        }
    }
}

fn first_cell() -> CellIndex {
    CellIndex::new(0).expect("0 is a square")
}

struct Description<'a>(&'a MoveRecord);

impl fmt::Display for Description<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let MoveRecord {
            cell,
            kind,
            value,
            position,
            ..
        } = self.0;
        match kind {
            MoveKind::Undo => f.write_str("Move undone"),
            MoveKind::Note => {
                let notes = position.notes.get(cell.get()).copied().unwrap_or_default();
                let added = notes.digits().any(|note| note == *value);
                let verb = if added { "added" } else { "removed" };
                write!(f, "Pencil note {} {verb}", value.get())
            }
            MoveKind::Entry if *value == Digit::EMPTY => f.write_str("Cell erased"),
            MoveKind::Entry => write!(f, "Number {} entered", value.get()),
        }
    }
}
