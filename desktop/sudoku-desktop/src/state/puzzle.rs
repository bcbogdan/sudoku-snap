//! What can be done to the puzzle on screen as a whole: naming, sharing and removing it.

use rune::{TextEdit, Tx};
use sudoku_core::record::{PuzzleRecord, PuzzleStatus};
use sudoku_store::{PuzzleContents, Result, StoreError};

use super::{Dialog, Screen, State, announce, announce_error, now};
use crate::{puzzles, sharing};

/// As in the web app.
pub const NAME_LENGTH: usize = 80;

/// A puzzle the player was asked about, with what they were told they would lose.
pub struct Removal {
    pub id: String,
    pub name: String,
    pub contents: PuzzleContents,
}

/// A field whose text the first key replaces.
fn selected(text: String) -> TextEdit {
    let mut field = TextEdit::new(text);
    field.set_selection(0, field.text.len());
    field
}

impl State {
    pub(crate) fn puzzle(&self) -> Option<&PuzzleRecord> {
        match &self.screen {
            Screen::Review(screen) => Some(screen.review.record()),
            Screen::Details(screen) => Some(screen.puzzle.record()),
            Screen::Play(screen) => Some(screen.game.puzzle().record()),
            Screen::Replay(screen) => Some(screen.puzzle.record()),
            _ => None,
        }
    }

    /// Says on screen why something did not work.
    pub(super) fn show_problem(&mut self, message: String, tx: &mut Tx) {
        announce_error(&message, tx);
        let problem = match &mut self.screen {
            Screen::Review(screen) => &mut screen.problem,
            Screen::Details(screen) => &mut screen.problem,
            Screen::Play(screen) => &mut screen.problem,
            Screen::Replay(screen) => &mut screen.problem,
            Screen::Library(screen) => &mut screen.problem,
            _ => return,
        };
        *problem = Some(message);
    }

    pub(super) fn dialog_problem(&mut self, message: String, tx: &mut Tx) {
        announce_error(&message, tx);
        self.dialog_problem = Some(message);
    }

    pub(crate) fn ask_name(&mut self, tx: &mut Tx) {
        let Some(name) = self.puzzle().map(|puzzle| puzzle.name.clone()) else {
            return;
        };
        self.show_dialog(Dialog::Rename, tx);
        self.field = selected(name);
    }

    pub(crate) fn save_name(&mut self, tx: &mut Tx) {
        let (Some(store), Some(record)) = (self.store.clone(), self.puzzle().cloned()) else {
            return;
        };
        let renamed = puzzles::rename(&store, &record, &self.field.text, now(tx));
        match renamed.and_then(|record| self.take_name(record)) {
            Ok(name) => {
                self.close_dialog(tx);
                announce(&format!("Renamed to {name}."), tx);
                self.name_window(tx);
            }
            Err(StoreError::Rules(_)) => {
                let message = format!("Use a puzzle name between 1 and {NAME_LENGTH} characters.");
                self.dialog_problem(message, tx);
            }
            Err(error) => self.dialog_problem(error.to_string(), tx),
        }
    }

    fn take_name(&mut self, record: PuzzleRecord) -> Result<String> {
        let name = record.name.clone();
        if record.status == PuzzleStatus::Draft {
            if let Screen::Review(screen) = &mut self.screen {
                screen.review.rename(puzzles::draft(record)?);
            }
            return Ok(name);
        }
        let puzzle = puzzles::finalized(record)?;
        match &mut self.screen {
            Screen::Details(screen) => screen.puzzle = puzzle,
            Screen::Play(screen) => screen.game.rename(puzzle),
            Screen::Replay(screen) => screen.puzzle = puzzle,
            _ => {}
        }
        Ok(name)
    }

    pub(crate) fn ask_to_remove(&mut self, tx: &mut Tx) {
        let (Some(store), Some(puzzle)) = (self.store.clone(), self.puzzle()) else {
            return;
        };
        let (id, name) = (puzzle.id.clone(), puzzle.name.clone());
        match store.puzzle_contents(&id) {
            Ok(contents) => {
                self.show_dialog(Dialog::Remove, tx);
                self.removal = Some(Removal { id, name, contents });
            }
            Err(error) => self.show_problem(error.to_string(), tx),
        }
    }

    pub(crate) fn remove(&mut self, tx: &mut Tx) {
        let (Some(store), Some(removal)) = (self.store.clone(), &mut self.removal) else {
            return;
        };
        match store.remove_puzzle(&removal.id, &removal.contents) {
            // Gone already is what the player wanted.
            Ok(()) | Err(StoreError::Missing(_)) => {
                let message = format!("{} removed.", removal.name);
                self.show_library(tx);
                self.show_notice(&message, tx);
            }
            Err(StoreError::Changed) => {
                // What they agreed to lose is not all of it any more, so ask again.
                match store.puzzle_contents(&removal.id) {
                    Ok(contents) => removal.contents = contents,
                    Err(error) => return self.dialog_problem(error.to_string(), tx),
                }
                let message = "This puzzle changed in another window. Check what will be removed.";
                self.dialog_problem(message.into(), tx);
                tx.focus("close-dialog", tx.focus_visible());
            }
            Err(error) => self.dialog_problem(error.to_string(), tx),
        }
    }

    pub(crate) fn share(&mut self, tx: &mut Tx) {
        let Some(puzzle) = self.puzzle() else {
            return;
        };
        let link = match sharing::link(&puzzle.clues, &puzzle.name) {
            Ok(link) => link,
            Err(error) => return self.show_problem(error.to_string(), tx),
        };
        tx.copy_then(link.clone(), move |state: &mut Self, copied, tx| {
            if copied.is_ok() {
                state.show_notice("Link copied to clipboard.", tx);
            } else {
                state.show_dialog(Dialog::ShareLink, tx);
                state.field = selected(link);
            }
        });
    }

    pub(crate) fn ask_for_link(&mut self, tx: &mut Tx) {
        if self.store.is_some() {
            self.show_dialog(Dialog::OpenLink, tx);
        }
    }

    pub(crate) fn open_typed_link(&mut self, tx: &mut Tx) {
        let text = self.field.text.clone();
        if let Err(message) = self.open_link(&text, tx) {
            self.dialog_problem(message, tx);
        }
    }

    /// Reads the puzzle out of the link itself. Nothing is fetched.
    pub(super) fn open_link(&mut self, text: &str, tx: &mut Tx) -> std::result::Result<(), String> {
        let Some(store) = self.store.clone() else {
            return Ok(());
        };
        let shared = sharing::read_link(text).map_err(|error| match error {
            sudoku_core::error::Error::ConflictingClues => {
                "This puzzle link contains conflicting clues.".into()
            }
            sudoku_core::error::Error::InvalidName => {
                format!("The shared puzzle name must be between 1 and {NAME_LENGTH} characters.")
            }
            error => error.to_string(),
        })?;
        let shown = puzzles::import_shared(&store, shared, now(tx)).and_then(|id| {
            if store.puzzle(&id)?.status == PuzzleStatus::Draft {
                self.show_draft(&id, tx)
            } else {
                self.show_details(&id, None, tx)
            }
        });
        shown.map_err(|error| error.to_string())
    }
}
