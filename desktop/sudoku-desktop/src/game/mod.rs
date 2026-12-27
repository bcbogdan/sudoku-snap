//! One play-through of a puzzle, with no UI types.

mod event;
mod store;
mod timer;

use std::fmt;

use sudoku_core::{
    board::{CellIndex, Digit, NoteSet, peers},
    puzzle::FinalizedPuzzle,
    record::PositionRecord,
    session::{Command, CommandContext, Session},
};

pub use event::{Event, place};
pub use store::{AttemptStore, MemoryStore, StoreError};
use timer::PlayTimer;
pub use timer::Suspension;

pub const SIDE: usize = 9;
pub const CELLS: usize = SIDE * SIDE;

#[derive(Debug)]
pub enum GameError {
    Rules(sudoku_core::error::Error),
    Store(StoreError),
}

impl fmt::Display for GameError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Rules(error) => error.fmt(f),
            Self::Store(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for GameError {}

impl From<sudoku_core::error::Error> for GameError {
    fn from(error: sudoku_core::error::Error) -> Self {
        Self::Rules(error)
    }
}

impl From<StoreError> for GameError {
    fn from(error: StoreError) -> Self {
        Self::Store(error)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    Up,
    Down,
    Left,
    Right,
}

/// Everything the view needs to draw and describe one cell.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cell {
    pub index: CellIndex,
    pub value: Digit,
    pub notes: NoteSet,
    pub given: bool,
    pub mistake: bool,
    pub selected: bool,
    pub peer: bool,
    pub matches_selection: bool,
}

#[derive(Debug)]
pub struct Game<S> {
    puzzle: FinalizedPuzzle,
    session: Session,
    store: S,
    timer: PlayTimer,
    selected: CellIndex,
    notes_mode: bool,
    check: bool,
}

impl<S: AttemptStore> Game<S> {
    pub fn start(
        puzzle: FinalizedPuzzle,
        attempt_id: String,
        mut store: S,
        now: u64,
    ) -> Result<Self, GameError> {
        let session = Session::new(attempt_id, &puzzle, now)?;
        store.create(session.record())?;
        let first_empty = puzzle
            .clues()
            .cells()
            .iter()
            .position(|&value| value == 0)
            .unwrap_or(0);
        Ok(Self {
            puzzle,
            session,
            store,
            timer: PlayTimer::new(),
            selected: CellIndex::new(first_empty)?,
            notes_mode: false,
            check: true,
        })
    }

    /// Starts the same puzzle again, keeping the player's settings.
    pub fn restart(&mut self, attempt_id: String, now: u64) -> Result<Event, GameError> {
        let session = Session::new(attempt_id, &self.puzzle, now)?;
        self.store.create(session.record())?;
        let focused = self.timer.running();
        self.session = session;
        self.timer = PlayTimer::new();
        self.timer.set_focused(focused, now)?;
        Ok(Event::Restarted)
    }

    pub fn name(&self) -> &str {
        &self.puzzle.record().name
    }

    pub fn store(&self) -> &S {
        &self.store
    }

    pub fn selected(&self) -> CellIndex {
        self.selected
    }

    pub fn notes_mode(&self) -> bool {
        self.notes_mode
    }

    pub fn check(&self) -> bool {
        self.check
    }

    pub fn mistakes(&self) -> u64 {
        self.position().mistakes
    }

    pub fn completed(&self) -> bool {
        self.session.record().completed_at.is_some()
    }

    pub fn can_undo(&self) -> bool {
        !self.completed() && self.session.undo_target().is_some()
    }

    pub fn elapsed_ms(&self) -> u64 {
        let record = self.session.record();
        record.duration_ms.or(record.active_ms).unwrap_or(0)
    }

    pub fn timer_running(&self) -> bool {
        self.timer.running() && !self.completed()
    }

    /// How many of each digit are still to be placed, for digits 1 to 9.
    pub fn remaining(&self) -> [usize; SIDE] {
        let mut remaining = [SIDE; SIDE];
        for &value in self.position().board.cells() {
            if let Some(left) = usize::from(value)
                .checked_sub(1)
                .and_then(|digit| remaining.get_mut(digit))
            {
                *left = left.saturating_sub(1);
            }
        }
        remaining
    }

    pub fn cell(&self, index: CellIndex) -> Cell {
        let position = self.position();
        let value = position.board.get(index);
        let given = self.is_given(index);
        Cell {
            index,
            value,
            notes: position.notes[index.get()],
            given,
            mistake: self.check
                && !given
                && value != Digit::EMPTY
                && value != self.puzzle.solution().get(index),
            selected: index == self.selected,
            peer: peers(self.selected, index),
            matches_selection: value != Digit::EMPTY && value == position.board.get(self.selected),
        }
    }

    pub fn select(&mut self, cell: CellIndex) {
        self.selected = cell;
    }

    /// Stops at the edges, as the web board does.
    pub fn move_selection(&mut self, direction: Direction) -> CellIndex {
        let cell = self.selected.get();
        let (row, column) = (cell / SIDE, cell % SIDE);
        let next = match direction {
            Direction::Up if row > 0 => cell - SIDE,
            Direction::Down if row < SIDE - 1 => cell + SIDE,
            Direction::Left if column > 0 => cell - 1,
            Direction::Right if column < SIDE - 1 => cell + 1,
            _ => cell,
        };
        self.selected = CellIndex::new(next).unwrap_or(self.selected);
        self.selected
    }

    pub fn toggle_notes_mode(&mut self) -> Event {
        self.notes_mode = !self.notes_mode;
        Event::NotesMode(self.notes_mode)
    }

    pub fn toggle_check(&mut self) -> Event {
        self.check = !self.check;
        Event::Check(self.check)
    }

    /// Enters the digit, or toggles it as a note in notes mode. Entering a cell's own digit
    /// again clears it.
    pub fn enter(&mut self, value: Digit, now: u64) -> Result<Event, GameError> {
        let cell = self.selected;
        let command = if self.notes_mode {
            Command::ToggleNote { cell, value }
        } else {
            Command::EnterDigit {
                cell,
                value,
                check: self.check,
            }
        };
        self.edit(command, now)
    }

    pub fn erase(&mut self, now: u64) -> Result<Event, GameError> {
        let cell = self.selected;
        self.edit(Command::Erase { cell }, now)
    }

    pub fn undo(&mut self, now: u64) -> Result<Event, GameError> {
        if self.completed() {
            return Ok(Event::Locked);
        }
        if !self.can_undo() {
            return Ok(Event::NothingToUndo);
        }
        self.run(Command::Undo, now)?;
        let cell = self
            .session
            .record()
            .moves
            .last()
            .map_or(self.selected, |undone| undone.cell);
        self.selected = cell;
        Ok(Event::Undone(self.cell(cell)))
    }

    pub fn set_focused(&mut self, focused: bool, now: u64) -> Result<(), GameError> {
        self.timer.set_focused(focused, now)?;
        self.save_time(now)
    }

    pub fn set_suspended(
        &mut self,
        reason: Suspension,
        active: bool,
        now: u64,
    ) -> Result<(), GameError> {
        self.timer.set_suspended(reason, active, now)?;
        self.save_time(now)
    }

    /// Saves the time played so far. Call every second while the timer runs.
    pub fn tick(&mut self, now: u64) -> Result<(), GameError> {
        self.timer.checkpoint(now)?;
        self.save_time(now)
    }

    fn position(&self) -> &PositionRecord {
        self.session.current()
    }

    fn is_given(&self, cell: CellIndex) -> bool {
        self.puzzle.clues().get(cell) != Digit::EMPTY
    }

    fn edit(&mut self, command: Command, now: u64) -> Result<Event, GameError> {
        let index = self.selected;
        if self.completed() {
            return Ok(Event::Locked);
        }
        if self.is_given(index) {
            return Ok(Event::GivenCell(index));
        }
        let before = self.cell(index);
        self.run(command, now)?;
        let after = self.cell(index);
        Ok(if self.completed() {
            Event::Completed {
                elapsed_ms: self.elapsed_ms(),
                mistakes: self.mistakes(),
            }
        } else if let Command::ToggleNote { value, .. } = command {
            if after.notes == before.notes {
                Event::Unchanged
            } else {
                let added = after.notes.bits() > before.notes.bits();
                Event::Note { value, added }
            }
        } else if after.value == before.value && after.notes == before.notes {
            Event::Unchanged
        } else if after.value == Digit::EMPTY {
            Event::Erased(index)
        } else {
            Event::Entered(after)
        })
    }

    fn run(&mut self, command: Command, now: u64) -> Result<(), GameError> {
        self.timer.checkpoint(now)?;
        while self.timer.unsaved_count() > 1 {
            self.commit(Command::Checkpoint, now)?;
        }
        self.commit(command, now)
    }

    fn save_time(&mut self, now: u64) -> Result<(), GameError> {
        while self.timer.unsaved_count() > 0 {
            self.commit(Command::Checkpoint, now)?;
        }
        Ok(())
    }

    /// Prepare, save, accept: a failed save leaves the game and its unsaved time untouched.
    fn commit(&mut self, command: Command, now: u64) -> Result<(), GameError> {
        let candidate = self.session.prepare(
            command,
            CommandContext {
                at: now,
                saved_timing: None,
                focused_interval: self.timer.next_unsaved(),
                normalize_legacy_time: false,
            },
        )?;
        self.store
            .save(candidate.header(), candidate.appended_move())?;
        self.session.accept(candidate)?;
        self.timer.mark_saved();
        Ok(())
    }
}

#[cfg(test)]
mod tests;
