//! One play-through of a puzzle, with no UI types.

mod event;
mod replay;
mod store;
mod timer;

use std::rc::Rc;

use sudoku_core::{
    board::{Board, CellIndex, Digit},
    puzzle::FinalizedPuzzle,
    record::{AttemptRecord, PositionRecord},
    session::{Command, CommandContext, Session},
};
use sudoku_store::{Result, StoreError};

use crate::cell::{Cell, Direction, Flag, neighbour};

pub use event::{Event, time_label};
pub use replay::Replay;
pub use store::AttemptStore;
use timer::PlayTimer;
pub use timer::Suspension;

/// Play time waits this long to be saved, so an idle board does not write every second. Moves
/// and pauses save it at once.
const SAVE_TIME_EVERY_MS: u64 = 5_000;

#[derive(Debug)]
pub struct Game<S> {
    puzzle: FinalizedPuzzle,
    session: Session,
    store: Rc<S>,
    timer: PlayTimer,
    /// Play time as last saved, which may include time from another window.
    saved_ms: u64,
    tried_saving_time_at: u64,
    selected: CellIndex,
    notes_mode: bool,
    check: bool,
}

impl<S: AttemptStore> Game<S> {
    /// Goes on with a saved attempt. Fails if its history contradicts itself.
    pub fn resume(puzzle: FinalizedPuzzle, attempt: AttemptRecord, store: Rc<S>) -> Result<Self> {
        let session =
            Session::restore(&puzzle, attempt).map_err(|_| StoreError::Damaged("attempt"))?;
        Self::open(puzzle, session, store)
    }

    fn open(puzzle: FinalizedPuzzle, session: Session, store: Rc<S>) -> Result<Self> {
        let first_empty = puzzle.clues().cells().iter().position(|&value| value == 0);
        let selected = match session.record().moves.last() {
            Some(last) => last.cell,
            None => CellIndex::new(first_empty.unwrap_or(0))?,
        };
        Ok(Self {
            saved_ms: active_ms(&session),
            tried_saving_time_at: 0,
            puzzle,
            session,
            store,
            timer: PlayTimer::new(),
            selected,
            notes_mode: false,
            check: true,
        })
    }

    pub fn puzzle(&self) -> &FinalizedPuzzle {
        &self.puzzle
    }

    /// Copies the history once, so stepping through it does not hold up the game.
    pub fn replay(&self) -> Replay {
        Replay::new(
            self.session.export_record(),
            self.puzzle.clues().clone(),
            Some(self.puzzle.solution().clone()),
            Some(self.selected),
        )
    }

    /// Takes the puzzle with its new name.
    pub fn rename(&mut self, puzzle: FinalizedPuzzle) {
        if puzzle.clues() == self.puzzle.clues() {
            self.puzzle = puzzle;
        }
    }

    pub fn attempt_id(&self) -> &str {
        &self.session.record().id
    }

    pub fn name(&self) -> &str {
        &self.puzzle.record().name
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
        let unsaved = self.timer.unsaved_ms();
        let completed = self.session.record().duration_ms;
        completed.unwrap_or(self.saved_ms + unsaved)
    }

    pub fn has_unsaved_time(&self) -> bool {
        self.timer.next_unsaved().is_some()
    }

    pub fn timer_running(&self) -> bool {
        self.timer.running() && !self.completed()
    }

    pub fn board(&self) -> &Board {
        &self.position().board
    }

    pub fn cell(&self, index: CellIndex) -> Cell {
        let position = self.position();
        let given = self.is_given(index);
        let cell = Cell::on(&position.board, index, self.selected);
        let incorrect = self.check
            && !given
            && cell.value != Digit::EMPTY
            && cell.value != self.puzzle.solution().get(index);
        Cell {
            notes: position.notes[index.get()],
            given,
            flag: incorrect.then_some(Flag::Incorrect),
            ..cell
        }
    }

    pub fn select(&mut self, cell: CellIndex) {
        self.selected = cell;
    }

    pub fn move_selection(&mut self, direction: Direction) {
        self.selected = neighbour(self.selected, direction);
    }

    pub fn toggle_notes_mode(&mut self) -> Event {
        self.notes_mode = !self.notes_mode;
        Event::NotesMode(self.notes_mode)
    }

    pub fn set_notes_mode(&mut self, on: bool) {
        self.notes_mode = on;
    }

    pub fn set_check(&mut self, on: bool) -> Event {
        self.check = on;
        Event::Check(on)
    }

    /// Enters the digit, or toggles it as a note in notes mode. Entering a cell's own digit
    /// again clears it.
    pub fn enter(&mut self, value: Digit, now: u64) -> Result<Event> {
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

    pub fn erase(&mut self, now: u64) -> Result<Event> {
        let cell = self.selected;
        self.edit(Command::Erase { cell }, now)
    }

    pub fn undo(&mut self, now: u64) -> Result<Event> {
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

    pub fn set_focused(&mut self, focused: bool, now: u64) -> Result<()> {
        self.timer.set_focused(focused, now)?;
        self.save_time()
    }

    pub fn set_suspended(&mut self, reason: Suspension, active: bool, now: u64) -> Result<()> {
        self.timer.set_suspended(reason, active, now)?;
        self.save_time()
    }

    /// Counts the time played so far. Call every second while the timer runs.
    pub fn tick(&mut self, now: u64) -> Result<()> {
        self.timer.checkpoint(now)?;
        let waited = now.saturating_sub(self.tried_saving_time_at);
        if self.timer.unsaved_ms() < SAVE_TIME_EVERY_MS || waited < SAVE_TIME_EVERY_MS {
            return Ok(());
        }
        self.tried_saving_time_at = now;
        self.save_time()
    }

    fn position(&self) -> &PositionRecord {
        self.session.current()
    }

    fn is_given(&self, cell: CellIndex) -> bool {
        self.puzzle.clues().get(cell) != Digit::EMPTY
    }

    fn edit(&mut self, command: Command, now: u64) -> Result<Event> {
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

    /// Prepare, save, accept: a failed save leaves the game and its unsaved time untouched.
    fn run(&mut self, command: Command, now: u64) -> Result<()> {
        if !self.completed() {
            self.timer.checkpoint(now)?;
        }
        // A move carries one stretch of time, and there is more than one only if saving failed
        // or the machine slept.
        while self.timer.unsaved_count() > 1 {
            self.save_next_stretch()?;
        }
        let context = CommandContext {
            at: now,
            saved_timing: None,
            focused_interval: self.timer.next_unsaved(),
            normalize_legacy_time: false,
        };
        let record = self.session.record();
        let candidate = self
            .store
            .record(&record.id, record.revision, &mut |saved_timing| {
                let context = CommandContext {
                    saved_timing,
                    ..context
                };
                self.session.prepare(command, context)
            })?;
        self.session.accept(candidate)?;
        self.timer.mark_saved();
        self.saved_ms = active_ms(&self.session);
        Ok(())
    }

    fn save_time(&mut self) -> Result<()> {
        while self.timer.next_unsaved().is_some() {
            self.save_next_stretch()?;
        }
        Ok(())
    }

    fn save_next_stretch(&mut self) -> Result<()> {
        if let Some(interval) = self.timer.next_unsaved() {
            let id = &self.session.record().id;
            if let Some(time) = self.store.add_time(id, interval)? {
                self.saved_ms = time.active_ms;
            }
            self.timer.mark_saved();
        }
        Ok(())
    }
}

/// Attempts from before active time was recorded only know the time of their last move.
fn active_ms(session: &Session) -> u64 {
    let record = session.record();
    let last_move = record.moves.last().map_or(0, |last| last.elapsed_ms);
    record.active_ms.unwrap_or(last_move)
}

#[cfg(test)]
mod tests;
