use rune::Tx;
use sudoku_core::{puzzle::FinalizedPuzzle, record::AttemptRecord};

use super::{Screen, State, announce};
use crate::{cell::Direction, game::Replay, view};

/// An attempt that can only be replayed, because its moves do not add up.
pub struct ReplayScreen {
    pub puzzle: FinalizedPuzzle,
    pub replay: Replay,
    pub problem: Option<String>,
}

impl ReplayScreen {
    pub fn new(puzzle: FinalizedPuzzle, attempt: AttemptRecord) -> Self {
        let (clues, solution) = (puzzle.clues().clone(), puzzle.solution().clone());
        Self {
            replay: Replay::new(attempt, clues, Some(solution), None),
            puzzle,
            problem: None,
        }
    }
}

/// The slider that holds the keyboard during a replay.
pub const HISTORY: &str = "history";

impl State {
    pub(crate) fn replay(&self) -> Option<&Replay> {
        match &self.screen {
            Screen::Play(screen) => screen.replay.as_ref(),
            Screen::Replay(screen) => Some(&screen.replay),
            _ => None,
        }
    }

    pub(super) fn replay_mut(&mut self) -> Option<&mut Replay> {
        match &mut self.screen {
            Screen::Play(screen) => screen.replay.as_mut(),
            Screen::Replay(screen) => Some(&mut screen.replay),
            _ => None,
        }
    }

    /// Shows the moves of the game on screen, or goes back to playing it.
    pub(crate) fn toggle_replay(&mut self, tx: &mut Tx) {
        let Screen::Play(screen) = &mut self.screen else {
            return;
        };
        if screen.replay.take().is_some() {
            announce("Back to playing.", tx);
        } else {
            let replay = screen.game.replay();
            announce(&format!("Move history. {}", replay.spoken()), tx);
            screen.replay = Some(replay);
        }
        self.arrive(tx);
    }

    pub(crate) fn replay_step(&mut self, step: usize, tx: &mut Tx) {
        let Some(replay) = self.replay_mut() else {
            return;
        };
        if !replay.go_to(step) {
            return;
        }
        announce(&replay.spoken(), tx);
        let at_an_end = replay.step() == 0 || replay.step() == replay.move_count();
        // Reaching either end disables the button just used, which would drop the keyboard.
        if tx.focused().is_none() || at_an_end {
            tx.focus(HISTORY, tx.focus_visible());
        }
    }

    pub(crate) fn replay_by(&mut self, steps: isize, tx: &mut Tx) {
        if let Some(replay) = self.replay() {
            self.replay_step(replay.step().saturating_add_signed(steps), tx);
        }
    }

    /// Arrow keys walk the board while it has the keyboard, and the moves otherwise.
    pub(super) fn arrow_in_replay(&mut self, direction: Direction, tx: &mut Tx) {
        let on_board = tx.focused().is_some_and(|key| key.starts_with("cell-"));
        match (on_board, direction) {
            (true, _) => {
                if let Some(replay) = self.replay_mut() {
                    replay.move_selection(direction);
                    tx.focus(view::cell_key(replay.selected()), true);
                }
            }
            (false, Direction::Left) => self.replay_by(-1, tx),
            (false, Direction::Right) => self.replay_by(1, tx),
            (false, _) => {}
        }
    }
}
