use rune::Tx;
use sudoku_core::{puzzle::FinalizedPuzzle, record::PuzzleStatus};
use sudoku_store::{Result, StoreError};

use super::{ReplayScreen, Screen, State, announce_error, now};
use crate::{attempts::Attempts, game::Game, puzzles};

/// One puzzle and everything played on it.
pub struct DetailsScreen {
    pub puzzle: FinalizedPuzzle,
    pub attempts: Attempts,
    pub problem: Option<String>,
}

impl DetailsScreen {
    pub fn first_stop(&self) -> &'static str {
        match self.attempts.to_continue() {
            Some(_) => "continue",
            None => "new-attempt",
        }
    }
}

impl State {
    /// Goes to the review of a draft, on with the attempt the library shows for a puzzle, or
    /// to the puzzle's page if there is no attempt to open.
    pub(crate) fn open_puzzle(&mut self, id: &str, tx: &mut Tx) {
        let opened = self.try_open(id, tx);
        self.explain_in_library(opened, tx);
    }

    fn try_open(&mut self, id: &str, tx: &mut Tx) -> Result<()> {
        let Some(store) = self.store.clone() else {
            return Ok(());
        };
        if store.puzzle(id)?.status == PuzzleStatus::Draft {
            return self.show_draft(id, tx);
        }
        match store.current_attempt(id)? {
            Some(attempt) => self.try_open_attempt(id, &attempt, tx),
            None => self.show_details(id, None, tx),
        }
    }

    pub(crate) fn open_attempt(&mut self, id: &str, tx: &mut Tx) {
        let Screen::Details(screen) = &self.screen else {
            return;
        };
        let puzzle_id = screen.puzzle.id().to_owned();
        let opened = self.try_open_attempt(&puzzle_id, id, tx);
        self.explain_in_library(opened, tx);
    }

    /// An attempt whose moves do not add up opens as a replay, and one that cannot be read is
    /// explained on the puzzle's page.
    fn try_open_attempt(&mut self, puzzle_id: &str, id: &str, tx: &mut Tx) -> Result<()> {
        let Some(store) = self.store.clone() else {
            return Ok(());
        };
        let puzzle = puzzles::finalized(store.puzzle(puzzle_id)?)?;
        let attempt = match store.attempt(id) {
            Ok(attempt) => attempt,
            Err(error @ StoreError::Damaged(_)) => {
                let problem = match error {
                    StoreError::Damaged("attempt") => {
                        "This attempt’s saved moves are damaged, so it cannot be opened.".into()
                    }
                    error => error.to_string(),
                };
                return self.show_details(puzzle_id, Some(problem), tx);
            }
            Err(error) => return Err(error),
        };
        match Game::resume(puzzle.clone(), attempt.clone(), store) {
            Ok(game) => self.show_game(game, tx),
            Err(StoreError::Damaged(_)) => {
                self.show_screen(
                    Screen::Replay(ReplayScreen::new(puzzle, attempt).into()),
                    tx,
                );
            }
            Err(error) => return Err(error),
        }
        Ok(())
    }

    pub(super) fn show_details(
        &mut self,
        id: &str,
        problem: Option<String>,
        tx: &mut Tx,
    ) -> Result<()> {
        // Leaving a game saves its last seconds, which the page then shows.
        self.leave_screen(tx);
        let Some(store) = self.store.clone() else {
            return Ok(());
        };
        let puzzle = puzzles::finalized(store.puzzle(id)?)?;
        let attempts = Attempts::new(&puzzle, store.attempts(id)?);
        if let Some(problem) = &problem {
            announce_error(problem, tx);
        }
        let screen = DetailsScreen {
            puzzle,
            attempts,
            problem,
        };
        self.show_screen(Screen::Details(screen.into()), tx);
        Ok(())
    }

    /// From a game to its puzzle's page, and from everywhere else to the library.
    pub(crate) fn go_back(&mut self, tx: &mut Tx) {
        let puzzle_id = match &self.screen {
            Screen::Play(screen) => screen.game.puzzle().id().to_owned(),
            Screen::Replay(screen) => screen.puzzle.id().to_owned(),
            Screen::Library(_) | Screen::Unavailable(_) => return,
            _ => return self.show_library(tx),
        };
        let shown = self.show_details(&puzzle_id, None, tx);
        self.explain_in_library(shown, tx);
    }

    /// Starts another attempt on the puzzle on screen, whatever became of the earlier ones.
    pub(crate) fn start_new_attempt(&mut self, tx: &mut Tx) {
        let puzzle = match &self.screen {
            Screen::Details(screen) => screen.puzzle.clone(),
            Screen::Play(screen) => screen.game.puzzle().clone(),
            Screen::Replay(screen) => screen.puzzle.clone(),
            _ => return,
        };
        let Some(store) = self.store.clone() else {
            return;
        };
        let started = puzzles::start_attempt(&store, &puzzle, now(tx))
            .and_then(|attempt| Game::resume(puzzle, attempt, store));
        match started {
            Ok(game) => self.show_game(game, tx),
            Err(error) => self.show_problem(error.to_string(), tx),
        }
    }
}
