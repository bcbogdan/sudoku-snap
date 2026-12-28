use rune::{Pixels, Tx, Waker, task::Reply};
use sudoku_core::board::Digit;
use sudoku_store::Store;

use super::{Screen, State, announce, announce_error, is_rule, now, pixels};
use crate::{
    cell::Flag,
    photo::{PhotoError, SavedPhoto, open_saved},
    review::Review,
};

pub const ZOOM_LEVELS: [f32; 7] = [1.0, 1.5, 2.0, 2.5, 3.0, 3.5, 4.0];

pub enum ReviewPhoto {
    None,
    Loading(Reply<Result<SavedPhoto, PhotoError>>),
    Ready(Pixels),
    Failed,
}

impl ReviewPhoto {
    /// Opens the saved photo on another thread. A photo that cannot be shown does not stop the
    /// clues from being checked.
    pub fn load(store: &Store, puzzle_id: &str, wake: Option<Waker>) -> Self {
        let photo = match store.photo(puzzle_id) {
            Ok(Some(photo)) => photo,
            Ok(None) => return Self::None,
            Err(_) => return Self::Failed,
        };
        match rune::task::spawn_reply("open-photo", wake, move || open_saved(photo)) {
            Ok(reply) => Self::Loading(reply),
            Err(_) => Self::Failed,
        }
    }
}

pub struct ReviewScreen {
    pub review: Review,
    pub photo: ReviewPhoto,
    pub zoom: usize,
    pub problem: Option<String>,
}

impl ReviewScreen {
    pub fn new(review: Review, photo: ReviewPhoto) -> Self {
        Self {
            review,
            photo,
            zoom: 0,
            problem: None,
        }
    }

    fn fail(&mut self, message: String, tx: &mut Tx) {
        announce_error(&message, tx);
        self.problem = Some(message);
    }
}

impl State {
    pub(super) fn enter_clue(&mut self, value: Digit, tx: &mut Tx) {
        let (Some(store), Screen::Review(screen)) = (&self.store, &mut self.screen) else {
            return;
        };
        match screen.review.enter(value, store, now(tx)) {
            Ok(cell) => {
                screen.problem = None;
                let message = match (cell.value, cell.flag) {
                    (Digit::EMPTY, _) => "Clue cleared.".into(),
                    (value, Some(Flag::Repeated)) => format!(
                        "{} entered. It is already in this row, column or box.",
                        value.get()
                    ),
                    (value, _) => format!("{} entered.", value.get()),
                };
                announce(&message, tx);
            }
            Err(error) => screen.fail(error.to_string(), tx),
        }
    }

    pub(crate) fn finish_review(&mut self, tx: &mut Tx) {
        let (Some(store), Screen::Review(screen)) = (&self.store, &mut self.screen) else {
            return;
        };
        let started = screen.review.finish(store, now(tx));
        let shown = started.and_then(|(puzzle, attempt)| self.show_play(puzzle, attempt, tx));
        if let (Err(error), Screen::Review(screen)) = (shown, &mut self.screen) {
            if is_rule(&error)
                && let Some(cell) = screen.review.first_repeat()
            {
                screen.review.select(cell);
            }
            screen.fail(error.to_string(), tx);
            self.focus_board(tx.focus_visible(), tx);
        }
    }

    pub(crate) fn zoom_photo(&mut self, step: isize, tx: &mut Tx) {
        if let Screen::Review(screen) = &mut self.screen {
            let last = ZOOM_LEVELS.len() - 1;
            screen.zoom = screen.zoom.saturating_add_signed(step).min(last);
            announce(&format!("Photo zoom {}×.", ZOOM_LEVELS[screen.zoom]), tx);
        }
    }

    pub(super) fn poll_photo(&mut self, tx: &mut Tx) -> bool {
        let Screen::Review(screen) = &mut self.screen else {
            return false;
        };
        let ReviewPhoto::Loading(reply) = &mut screen.photo else {
            return false;
        };
        let Some(result) = reply.take() else {
            return false;
        };
        screen.photo = match result {
            Ok(Ok(photo)) => {
                if let (Some(turns), Some(store)) = (photo.found_turns, &self.store) {
                    // If this fails, the next visit just finds out again.
                    let _ = store.set_photo_turns(&screen.review.record().id, turns);
                }
                ReviewPhoto::Ready(pixels(photo.upright))
            }
            _ => {
                announce("Could not open the original photo.", tx);
                ReviewPhoto::Failed
            }
        };
        true
    }
}
