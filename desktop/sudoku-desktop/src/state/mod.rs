//! What is on screen, and how the player and the window change it.

mod backup;
mod create;
mod details;
mod library;
mod play;
mod preferences;
mod puzzle;
mod replay;
mod review;
pub mod scenes;

use std::{path::PathBuf, rc::Rc, time::Duration};

use rune::{KeyEvent, LiveRegion, PowerEvent, TextEdit, Tx, Waker, WindowPlacement};
use sudoku_core::{
    board::{CellIndex, Digit},
    puzzle::{DraftPuzzle, FinalizedPuzzle},
    record::AttemptRecord,
};
use sudoku_store::{Result, Store, StoreError};

use crate::{
    game::{Game, Suspension},
    keys::{Command, Shortcut, shortcut},
    photo::Image,
    puzzles,
    review::Review,
    view,
};
pub use backup::{Backup, CHANGED, cancelled, failed, share_done};
pub use create::{CreateScreen, Task};
pub use details::DetailsScreen;
pub use library::{Filter, LibraryScreen};
pub use play::PlayScreen;
pub use preferences::{Preferences, Theme};
pub use puzzle::{NAME_LENGTH, Removal};
pub use replay::{HISTORY, ReplayScreen};
pub use review::{ReviewPhoto, ReviewScreen, ZOOM_LEVELS};

pub const APP_NAME: &str = "Sudoku Snap";
const TICK: Duration = Duration::from_secs(1);
/// A window being dragged or resized reports its place many times a second.
const PLACEMENT_SETTLES: Duration = Duration::from_millis(800);
/// As in the web app.
const NOTICE_STAYS: Duration = Duration::from_secs(3);

pub enum Screen {
    /// The saved puzzles cannot be reached, so nothing else can work.
    Unavailable(String),
    Library(LibraryScreen),
    Create(CreateScreen),
    Review(Box<ReviewScreen>),
    Play(Box<PlayScreen>),
    Replay(Box<ReplayScreen>),
    Details(Box<DetailsScreen>),
    /// `empty` if there was nothing to back up, so the page is only a place to restore.
    Backup {
        empty: bool,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dialog {
    Preferences,
    About,
    Rename,
    Remove,
    ShareLink,
    OpenLink,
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
    /// What is typed in the dialog, if it has a field.
    pub(crate) field: TextEdit,
    pub(crate) dialog_problem: Option<String>,
    pub(crate) removal: Option<Removal>,
    pub(crate) backup: Backup,
    /// Where the backup being made will be.
    backup_file: PathBuf,
    /// Good news that goes away by itself.
    pub(crate) notice: Option<(String, f64)>,
    pub(crate) preferences: Preferences,
    settings_delayed: bool,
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
            field: TextEdit::new(""),
            dialog_problem: None,
            removal: None,
            backup: Backup::Idle,
            backup_file: PathBuf::new(),
            notice: None,
            settings_delayed: false,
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
            Command::Back => self.go_back(tx),
            Command::MoveHistory => self.toggle_replay(tx),
            Command::Undo => self.undo(tx),
            Command::Preferences => self.show_dialog(Dialog::Preferences, tx),
            Command::Close => tx.close_window(),
            Command::Quit => tx.quit(),
        }
    }

    pub(crate) fn show_library(&mut self, tx: &mut Tx) {
        // Leaving a game saves its last seconds, which the library then shows.
        self.leave_screen(tx);
        if let Some(store) = &self.store {
            let library = LibraryScreen::load(store);
            self.show_screen(library, tx);
        }
    }

    pub(crate) fn show_create(&mut self, tx: &mut Tx) {
        if self.store.is_none() || matches!(self.screen, Screen::Create(_)) {
            return;
        }
        self.show_screen(Screen::Create(CreateScreen::default()), tx);
    }

    fn show_draft(&mut self, id: &str, tx: &mut Tx) -> Result<()> {
        let Some(store) = self.store.clone() else {
            return Ok(());
        };
        let draft = puzzles::draft(store.puzzle(id)?)?;
        let photo = ReviewPhoto::load(&store, id, self.waker.clone());
        self.show_review(draft, photo, tx)
    }

    fn show_review(&mut self, draft: DraftPuzzle, photo: ReviewPhoto, tx: &mut Tx) -> Result<()> {
        let review = Review::new(draft)?;
        self.show_screen(Screen::Review(ReviewScreen::new(review, photo).into()), tx);
        Ok(())
    }

    fn show_play(
        &mut self,
        puzzle: FinalizedPuzzle,
        attempt: AttemptRecord,
        tx: &mut Tx,
    ) -> Result<()> {
        if let Some(store) = self.store.clone() {
            self.show_game(Game::resume(puzzle, attempt, store)?, tx);
        }
        Ok(())
    }

    fn show_game(&mut self, mut game: Game<Store>, tx: &mut Tx) {
        game.set_check(self.preferences.mistake_check);
        self.show_screen(Screen::Play(PlayScreen::new(game).into()), tx);
        self.resume_timer(tx);
    }

    fn show_screen(&mut self, screen: Screen, tx: &mut Tx) {
        self.leave_screen(tx);
        self.screen = screen;
        self.arrive(tx);
    }

    fn leave_screen(&mut self, tx: &mut Tx) {
        self.forget_dialog();
        self.pause_timer(tx);
        if matches!(self.screen, Screen::Backup { .. }) {
            self.leave_backup();
        }
    }

    /// Names the window after the new screen and puts the keyboard at its start.
    fn arrive(&mut self, tx: &mut Tx) {
        self.name_window(tx);
        tx.focus_when_shown(self.first_stop(), tx.focus_visible());
    }

    fn name_window(&self, tx: &mut Tx) {
        let title = match &self.screen {
            Screen::Unavailable(_) => None,
            Screen::Library(_) => Some("My puzzles"),
            Screen::Create(_) => Some("New puzzle"),
            Screen::Backup { .. } => Some("Backup"),
            _ => self.puzzle().map(|puzzle| puzzle.name.as_str()),
        };
        tx.set_title(match title {
            Some(title) => format!("{title} - {APP_NAME}"),
            None => APP_NAME.into(),
        });
    }

    fn first_stop(&self) -> String {
        match &self.screen {
            Screen::Unavailable(_) => "retry".into(),
            Screen::Library(screen) => screen.first_stop(),
            Screen::Create(_) => "choose-photo".into(),
            Screen::Review(screen) => view::cell_key(screen.review.selected()),
            Screen::Play(screen) => match &screen.replay {
                None => view::cell_key(screen.game.selected()),
                Some(replay) if replay.move_count() == 0 => "history-toggle".into(),
                Some(_) => HISTORY.into(),
            },
            Screen::Replay(screen) if screen.replay.move_count() == 0 => "new-attempt".into(),
            Screen::Replay(_) => HISTORY.into(),
            Screen::Details(screen) => screen.first_stop().into(),
            Screen::Backup { empty: true } => "open-backup".into(),
            Screen::Backup { empty: false } => "create-backup".into(),
        }
    }

    /// Hands the keyboard back to the board after the mouse used a control beside it.
    pub(crate) fn focus_board(&self, ring: bool, tx: &mut Tx) {
        if self.has_board() {
            tx.focus(self.first_stop(), ring);
        }
    }

    fn has_board(&self) -> bool {
        matches!(
            self.screen,
            Screen::Review(_) | Screen::Play(_) | Screen::Replay(_)
        )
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
        if let Some(replay) = self.replay_mut() {
            return replay.select(cell);
        }
        match &mut self.screen {
            Screen::Review(screen) => screen.review.select(cell),
            Screen::Play(screen) => screen.game.select(cell),
            _ => {}
        }
    }

    pub(crate) fn enter(&mut self, value: Digit, tx: &mut Tx) {
        if self.replay().is_some() {
            return;
        }
        match self.screen {
            Screen::Review(_) => self.enter_clue(value, tx),
            Screen::Play(_) => self.play(value, tx),
            _ => {}
        }
    }

    pub(crate) fn show_dialog(&mut self, dialog: Dialog, tx: &mut Tx) {
        self.forget_dialog();
        self.dialog = Some(dialog);
        tx.focus_when_shown(view::dialog_key(dialog), tx.focus_visible());
    }

    pub(crate) fn close_dialog(&mut self, tx: &mut Tx) {
        self.forget_dialog();
        self.focus_board(tx.focus_visible(), tx);
    }

    fn forget_dialog(&mut self) {
        self.dialog = None;
        self.dialog_problem = None;
        self.removal = None;
        self.field = TextEdit::new("");
    }

    pub(crate) fn show_notice(&mut self, message: &str, tx: &mut Tx) {
        announce(message, tx);
        self.notice = Some((message.into(), tx.clock() + NOTICE_STAYS.as_secs_f64()));
        tx.wake_after(NOTICE_STAYS);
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
        if self.dialog.is_some() || !self.has_board() {
            return false;
        }
        if self.replay().is_some() {
            if let Shortcut::Move(direction) = shortcut {
                self.arrow_in_replay(direction, tx);
            }
            return true;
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
        if let Backup::Working { job, .. } = std::mem::take(&mut self.backup) {
            job.stop();
        }
        self.save_placement();
    }

    pub fn poll(&mut self, clock: f64, tx: &mut Tx) -> bool {
        let mut changed = false;
        if !self.started {
            self.started = true;
            self.arrive(tx);
        }
        if self.unsaved_placement.is_some_and(|(_, due)| clock >= due) && !self.is_restoring() {
            self.save_placement();
        }
        if self.notice.as_ref().is_some_and(|(_, due)| clock >= *due) {
            self.notice = None;
            changed = true;
        }
        changed |= self.poll_backup(tx);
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
