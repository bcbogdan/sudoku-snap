//! What is on screen, and how the player and the window change it.

mod create;
mod library;
mod play;
mod preferences;
mod review;
pub mod scenes;

use std::{path::PathBuf, rc::Rc, time::Duration};

use rune::{KeyEvent, LiveRegion, PowerEvent, Tx, Waker, WindowPlacement};
use sudoku_core::{
    board::{CellIndex, Digit},
    puzzle::{DraftPuzzle, FinalizedPuzzle},
    record::{AttemptRecord, PuzzleStatus},
};
use sudoku_store::{Store, StoreError};

use crate::{
    game::{Game, Suspension},
    keys::{Command, Shortcut, shortcut},
    photo::Image,
    puzzles,
    review::Review,
    view,
};
pub use create::{CreateScreen, Task};
pub use library::{Filter, LibraryScreen};
pub use play::PlayScreen;
pub use preferences::{Preferences, Theme};
pub use review::{ReviewPhoto, ReviewScreen, ZOOM_LEVELS};

pub const APP_NAME: &str = "Sudoku Snap";
const TICK: Duration = Duration::from_secs(1);
/// A window being dragged or resized reports its place many times a second.
const PLACEMENT_SETTLES: Duration = Duration::from_millis(800);

pub enum Screen {
    /// The saved puzzles cannot be reached, so nothing else can work.
    Unavailable(String),
    Library(LibraryScreen),
    Create(CreateScreen),
    Review(Box<ReviewScreen>),
    Play(Box<PlayScreen>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dialog {
    Preferences,
    About,
}

/// Whether the player can be playing, kept here because games come and go.
#[derive(Debug, Default, Clone, Copy)]
struct Presence {
    focused: bool,
    asleep: bool,
    locked: bool,
}

pub struct State {
    database: Option<PathBuf>,
    store: Option<Rc<Store>>,
    pub(crate) screen: Screen,
    pub(crate) dialog: Option<Dialog>,
    pub(crate) preferences: Preferences,
    presence: Presence,
    unsaved_placement: Option<(WindowPlacement, f64)>,
    next_tick: f64,
    started: bool,
    waker: Option<Waker>,
}

impl State {
    /// Never fails: a file that cannot be opened is explained on screen.
    pub fn open(database: Option<PathBuf>) -> Self {
        let opened = match &database {
            Some(path) => Store::open(path).map_err(|error| error.to_string()),
            None => Err("Could not find a folder for your puzzles.".into()),
        };
        let mut state = match opened {
            Ok(store) => Self::with_store(store),
            Err(message) => Self::new(None, Screen::Unavailable(message)),
        };
        state.database = database;
        state
    }

    pub fn with_store(store: Store) -> Self {
        let screen = LibraryScreen::load(&store);
        Self::new(Some(Rc::new(store)), screen)
    }

    fn new(store: Option<Rc<Store>>, screen: Screen) -> Self {
        Self {
            database: None,
            preferences: store.as_deref().map(Preferences::load).unwrap_or_default(),
            store,
            screen,
            dialog: None,
            presence: Presence::default(),
            unsaved_placement: None,
            next_tick: 0.0,
            started: false,
            waker: None,
        }
    }

    pub fn set_waker(&mut self, waker: Waker) {
        self.waker = Some(waker);
    }

    pub(crate) fn run(&mut self, command: Command, tx: &mut Tx) {
        match command {
            Command::NewPuzzle => self.show_create(tx),
            Command::OpenPhoto => self.choose_photo(tx),
            Command::ShowLibrary => self.show_library(tx),
            Command::Undo => self.undo(tx),
            Command::Preferences => self.show_dialog(Dialog::Preferences, tx),
            Command::Close => tx.close_window(),
            Command::Quit => tx.quit(),
        }
    }

    pub(crate) fn show_library(&mut self, tx: &mut Tx) {
        self.leave_screen(tx);
        let Some(store) = &self.store else {
            return;
        };
        self.screen = LibraryScreen::load(store);
        self.arrive(tx);
    }

    pub(crate) fn show_create(&mut self, tx: &mut Tx) {
        if self.store.is_none() || matches!(self.screen, Screen::Create(_)) {
            return;
        }
        self.leave_screen(tx);
        self.screen = Screen::Create(CreateScreen::default());
        self.arrive(tx);
    }

    /// Goes to the review of a draft, or on with the attempt the library shows for a puzzle.
    pub(crate) fn open_puzzle(&mut self, id: &str, tx: &mut Tx) {
        let Some(store) = self.store.clone() else {
            return;
        };
        if let Err(error) = self.try_open(id, &store, tx) {
            self.library_problem(id, &error, tx);
        }
    }

    fn try_open(&mut self, id: &str, store: &Rc<Store>, tx: &mut Tx) -> sudoku_store::Result<()> {
        let record = store.puzzle(id)?;
        if record.status == PuzzleStatus::Draft {
            let draft = DraftPuzzle::from_record(record)?;
            let photo = ReviewPhoto::load(store, id, self.waker.clone());
            return self.show_review(draft, photo, tx);
        }
        let puzzle = FinalizedPuzzle::from_record(record)?;
        let attempt = match store.current_attempt(id)? {
            Some(attempt) => store.attempt(&attempt)?,
            None => puzzles::start_attempt(store, &puzzle, now(tx))?,
        };
        self.show_play(puzzle, attempt, tx)
    }

    fn show_review(
        &mut self,
        draft: DraftPuzzle,
        photo: ReviewPhoto,
        tx: &mut Tx,
    ) -> sudoku_store::Result<()> {
        let review = Review::new(draft)?;
        self.leave_screen(tx);
        self.screen = Screen::Review(Box::new(ReviewScreen::new(review, photo)));
        self.arrive(tx);
        Ok(())
    }

    fn show_play(
        &mut self,
        puzzle: FinalizedPuzzle,
        attempt: AttemptRecord,
        tx: &mut Tx,
    ) -> sudoku_store::Result<()> {
        let Some(store) = self.store.clone() else {
            return Ok(());
        };
        let mut game = Game::resume(puzzle, attempt, store)?;
        game.set_check(self.preferences.mistake_check);
        self.leave_screen(tx);
        self.screen = Screen::Play(Box::new(PlayScreen::new(game)));
        self.arrive(tx);
        self.resume_timer(tx);
        Ok(())
    }

    fn leave_screen(&mut self, tx: &mut Tx) {
        self.dialog = None;
        self.pause_timer(tx);
    }

    /// Names the window after the new screen and puts the keyboard at its start.
    fn arrive(&mut self, tx: &mut Tx) {
        let title = match &self.screen {
            Screen::Unavailable(_) => None,
            Screen::Library(_) => Some("My puzzles"),
            Screen::Create(_) => Some("New puzzle"),
            Screen::Review(screen) => Some(screen.review.name()),
            Screen::Play(screen) => Some(screen.game.name()),
        };
        tx.set_title(match title {
            Some(title) => format!("{title} - {APP_NAME}"),
            None => APP_NAME.into(),
        });
        let ring = tx.focus_visible();
        tx.focus_when_shown(self.first_stop(), ring);
    }

    fn first_stop(&self) -> String {
        match &self.screen {
            Screen::Unavailable(_) => "retry".into(),
            Screen::Library(screen) => screen.first_stop(),
            Screen::Create(_) => "choose-photo".into(),
            Screen::Review(screen) => view::cell_key(screen.review.selected()),
            Screen::Play(screen) => view::cell_key(screen.game.selected()),
        }
    }

    /// Hands the keyboard back to the board after the mouse used a control beside it.
    pub(crate) fn focus_board(&self, ring: bool, tx: &mut Tx) {
        if matches!(self.screen, Screen::Review(_) | Screen::Play(_)) {
            tx.focus(self.first_stop(), ring);
        }
    }

    pub(crate) fn data_folder(&self) -> Option<String> {
        let folder = self.database.as_ref()?.parent()?;
        Some(folder.display().to_string())
    }

    pub(crate) fn retry(&mut self, tx: &mut Tx) {
        let opened = Self::open(self.database.clone());
        self.store = opened.store;
        self.screen = opened.screen;
        self.preferences = opened.preferences;
        self.arrive(tx);
        if let Screen::Unavailable(message) = &self.screen {
            announce_error(message, tx);
        }
    }

    pub(crate) fn select(&mut self, cell: CellIndex) {
        match &mut self.screen {
            Screen::Review(screen) => screen.review.select(cell),
            Screen::Play(screen) => screen.game.select(cell),
            _ => {}
        }
    }

    pub(crate) fn enter(&mut self, value: Digit, tx: &mut Tx) {
        match self.screen {
            Screen::Review(_) => self.enter_clue(value, tx),
            Screen::Play(_) => self.play(value, tx),
            _ => {}
        }
    }

    pub(crate) fn show_dialog(&mut self, dialog: Dialog, tx: &mut Tx) {
        self.dialog = Some(dialog);
        tx.focus_when_shown(view::dialog_key(dialog), tx.focus_visible());
    }

    pub(crate) fn close_dialog(&mut self, tx: &mut Tx) {
        self.dialog = None;
        self.focus_board(false, tx);
    }

    pub fn on_key(&mut self, event: &KeyEvent, tx: &mut Tx) -> bool {
        let Some(shortcut) = shortcut(event) else {
            return false;
        };
        if let Shortcut::App(command) = shortcut {
            if self.dialog.is_some() && !matches!(command, Command::Close | Command::Quit) {
                return false;
            }
            self.run(command, tx);
            return true;
        }
        if self.dialog.is_some() || !matches!(self.screen, Screen::Review(_) | Screen::Play(_)) {
            return false;
        }
        match shortcut {
            Shortcut::Move(direction) => {
                match &mut self.screen {
                    Screen::Review(screen) => screen.review.move_selection(direction),
                    Screen::Play(screen) => screen.game.move_selection(direction),
                    _ => {}
                }
                self.focus_board(true, tx);
            }
            Shortcut::Digit(value) => self.enter(value, tx),
            Shortcut::Erase => self.enter(Digit::EMPTY, tx),
            Shortcut::ToggleNotes => self.toggle_notes(tx),
            Shortcut::App(_) => {}
        }
        true
    }

    pub fn on_focus(&mut self, focused: bool, tx: &mut Tx) {
        self.presence.focused = focused;
        // As in the timer: a window that gains focus is awake and unlocked.
        self.presence.asleep &= !focused;
        self.presence.locked &= !focused;
        self.with_timer(tx, |game, now| game.set_focused(focused, now));
    }

    pub fn on_power(&mut self, event: PowerEvent, tx: &mut Tx) {
        let (reason, active) = match event {
            PowerEvent::WillSleep => (Suspension::Asleep, true),
            PowerEvent::DidWake { user: true } => (Suspension::Asleep, false),
            PowerEvent::ScreenLocked | PowerEvent::SessionInactive => (Suspension::Locked, true),
            PowerEvent::ScreenUnlocked | PowerEvent::SessionActive => (Suspension::Locked, false),
            _ => return,
        };
        match reason {
            Suspension::Asleep => self.presence.asleep = active,
            Suspension::Locked => self.presence.locked = active,
        }
        self.with_timer(tx, |game, now| game.set_suspended(reason, active, now));
    }

    pub fn on_placement(&mut self, placement: WindowPlacement, tx: &mut Tx) -> bool {
        let due = tx.clock() + PLACEMENT_SETTLES.as_secs_f64();
        self.unsaved_placement = Some((placement, due));
        tx.wake_after(PLACEMENT_SETTLES);
        false
    }

    pub fn on_quit(&mut self, tx: &mut Tx) {
        self.pause_timer(tx);
        self.save_placement();
    }

    pub fn poll(&mut self, clock: f64, tx: &mut Tx) -> bool {
        let mut changed = false;
        if !self.started {
            self.started = true;
            self.arrive(tx);
        }
        if self.unsaved_placement.is_some_and(|(_, due)| clock >= due) {
            self.save_placement();
        }
        changed |= match self.screen {
            Screen::Create(_) => self.poll_create(tx),
            Screen::Review(_) => self.poll_photo(tx),
            Screen::Play(_) => self.poll_timer(clock, tx),
            _ => false,
        };
        changed
    }

    fn save_placement(&mut self) {
        // Losing the window's place is not worth interrupting anyone for.
        if let (Some(store), Some((placement, _))) = (&self.store, self.unsaved_placement.take()) {
            let _ = preferences::save_placement(store, &placement);
        }
    }
}

fn announce(message: &str, tx: &mut Tx) {
    tx.announce(message, LiveRegion::Polite);
}

fn announce_error(message: &str, tx: &mut Tx) {
    tx.announce(message, LiveRegion::Assertive);
}

fn now(tx: &Tx) -> u64 {
    u64::try_from(tx.unix_ms()).unwrap_or(0)
}

fn pixels(image: Image) -> rune::Pixels {
    rune::Pixels::from_shared(image.width, image.height, image.rgba)
}

/// The rules explain themselves; anything else is about saving.
fn is_rule(error: &StoreError) -> bool {
    matches!(error, StoreError::Rules(_))
}
