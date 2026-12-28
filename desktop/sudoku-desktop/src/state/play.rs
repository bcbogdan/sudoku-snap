use rune::Tx;
use sudoku_core::board::Digit;
use sudoku_store::{Result, Store};

use super::{Screen, State, TICK, announce, announce_error, now};
use crate::{
    game::{Event, Game},
    puzzles,
};

pub struct PlayScreen {
    pub game: Game<Store>,
    /// Why the last change was not saved. The board still shows what is.
    pub problem: Option<String>,
    pub timer_problem: Option<String>,
}

impl PlayScreen {
    pub fn new(game: Game<Store>) -> Self {
        Self {
            game,
            problem: None,
            timer_problem: None,
        }
    }

    fn report(&mut self, result: Result<Event>, tx: &mut Tx) {
        match result {
            Ok(event) => {
                self.problem = None;
                self.timer_problem = None;
                announce(&event.to_string(), tx);
            }
            Err(error) => {
                let message = error.to_string();
                announce_error(&message, tx);
                self.problem = Some(message);
            }
        }
    }

    /// Time that could not be saved is kept and tried again, so say it once.
    fn report_time(&mut self, result: Result<()>, tx: &mut Tx) {
        match result {
            Ok(()) if !self.game.has_unsaved_time() => self.timer_problem = None,
            Ok(()) => {}
            Err(error) => {
                let message = format!(
                    "Timer could not save: {error} Keep this window open; timing will retry \
                     automatically."
                );
                if self.timer_problem.is_none() {
                    announce_error(&message, tx);
                }
                self.timer_problem = Some(message);
            }
        }
    }
}

impl State {
    pub(super) fn play(&mut self, value: Digit, tx: &mut Tx) {
        let now = now(tx);
        self.change(tx, |game| {
            if value == Digit::EMPTY {
                game.erase(now)
            } else {
                game.enter(value, now)
            }
        });
    }

    pub(crate) fn undo(&mut self, tx: &mut Tx) {
        let now = now(tx);
        self.change(tx, |game| game.undo(now));
    }

    fn change(&mut self, tx: &mut Tx, change: impl FnOnce(&mut Game<Store>) -> Result<Event>) {
        if let Screen::Play(screen) = &mut self.screen {
            let result = change(&mut screen.game);
            let completed = matches!(result, Ok(Event::Completed { .. }));
            screen.report(result, tx);
            if completed {
                tx.focus_when_shown("new-attempt", tx.focus_visible());
            }
        }
    }

    pub(crate) fn toggle_notes(&mut self, tx: &mut Tx) {
        if let Screen::Play(screen) = &mut self.screen
            && !screen.game.completed()
        {
            let event = screen.game.toggle_notes_mode();
            announce(&event.to_string(), tx);
        }
    }

    pub(crate) fn toggle_check(&mut self, tx: &mut Tx) {
        let on = !self.preferences.mistake_check;
        self.set_mistake_check(on, tx);
        if let Screen::Play(screen) = &mut self.screen {
            let event = screen.game.set_check(on);
            announce(&event.to_string(), tx);
        }
    }

    pub(crate) fn start_new_attempt(&mut self, tx: &mut Tx) {
        let (Some(store), Screen::Play(screen)) = (self.store.clone(), &self.screen) else {
            return;
        };
        let puzzle = screen.game.puzzle().clone();
        let started = puzzles::start_attempt(&store, &puzzle, now(tx));
        let shown = started.and_then(|attempt| self.show_play(puzzle, attempt, tx));
        if let (Err(error), Screen::Play(screen)) = (shown, &mut self.screen) {
            screen.report(Err(error), tx);
        }
    }

    /// Changes whether time counts, and saves what was played until now.
    pub(super) fn with_timer(
        &mut self,
        tx: &mut Tx,
        change: impl FnOnce(&mut Game<Store>, u64) -> Result<()>,
    ) {
        if let Screen::Play(screen) = &mut self.screen {
            let result = change(&mut screen.game, now(tx));
            screen.report_time(result, tx);
            self.schedule_tick(tx);
        }
    }

    pub(super) fn pause_timer(&mut self, tx: &mut Tx) {
        self.with_timer(tx, |game, now| game.set_focused(false, now));
    }

    pub(super) fn resume_timer(&mut self, tx: &mut Tx) {
        let presence = self.presence;
        if presence.focused && !presence.asleep && !presence.locked {
            self.with_timer(tx, |game, now| game.set_focused(true, now));
        }
    }

    pub(super) fn poll_timer(&mut self, clock: f64, tx: &mut Tx) -> bool {
        let Screen::Play(screen) = &mut self.screen else {
            return false;
        };
        if !screen.game.timer_running() || clock < self.next_tick {
            return false;
        }
        let result = screen.game.tick(now(tx));
        screen.report_time(result, tx);
        self.schedule_tick(tx);
        true
    }

    fn schedule_tick(&mut self, tx: &mut Tx) {
        if let Screen::Play(screen) = &self.screen
            && screen.game.timer_running()
        {
            self.next_tick = tx.clock() + TICK.as_secs_f64();
            tx.wake_after(TICK);
        }
    }
}
