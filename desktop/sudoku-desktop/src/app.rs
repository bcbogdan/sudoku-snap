//! App state and how window events reach the game.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use rune::{
    App, AppSpec, ClipboardContent, FileDialogOptions, FileDialogResult, KeyEvent, LiveRegion,
    PowerEvent, Tx, Waker,
};
use sudoku_core::board::{CellIndex, Digit};

use crate::{
    game::{Event, Game, GameError, MemoryStore, Suspension},
    keys::{Shortcut, shortcut},
    photo::{Photo, Source},
    puzzle, theme, view,
};

const TICK: Duration = Duration::from_secs(1);

pub struct State {
    pub(crate) game: Game<MemoryStore>,
    pub(crate) message: String,
    pub(crate) photo: Photo,
    attempts: u32,
    next_tick: f64,
    started: bool,
    waker: Option<Waker>,
}

impl State {
    fn new() -> Self {
        let now = system_now();
        let puzzle = puzzle::built_in(now).expect("the built-in puzzle is valid");
        let game = Game::start(puzzle, attempt_id(1), MemoryStore::default(), now)
            .expect("a new attempt fits in memory");
        Self {
            game,
            message: "Select a cell and type a number.".into(),
            photo: Photo::None,
            attempts: 1,
            next_tick: 0.0,
            started: false,
            waker: None,
        }
    }

    pub(crate) fn enter(&mut self, value: Digit, tx: &mut Tx) {
        let result = self.game.enter(value, now(tx));
        self.report(result, tx);
    }

    pub(crate) fn erase(&mut self, tx: &mut Tx) {
        let result = self.game.erase(now(tx));
        self.report(result, tx);
    }

    pub(crate) fn undo(&mut self, tx: &mut Tx) {
        let result = self.game.undo(now(tx));
        self.report(result, tx);
    }

    pub(crate) fn restart(&mut self, tx: &mut Tx) {
        self.attempts += 1;
        let result = self.game.restart(attempt_id(self.attempts), now(tx));
        self.report(result, tx);
    }

    pub(crate) fn toggle_notes(&mut self, tx: &mut Tx) {
        let event = self.game.toggle_notes_mode();
        self.say(event.to_string(), tx);
    }

    pub(crate) fn toggle_check(&mut self, tx: &mut Tx) {
        let event = self.game.toggle_check();
        self.say(event.to_string(), tx);
    }

    pub(crate) fn select(&mut self, cell: CellIndex) {
        self.game.select(cell);
    }

    pub(crate) fn focus_board(&self, ring: bool, tx: &mut Tx) {
        tx.focus(view::cell_key(self.game.selected()), ring);
    }

    pub(crate) fn open_image(&mut self, tx: &mut Tx) {
        let options = FileDialogOptions {
            title: "Open a puzzle photo".into(),
            ..FileDialogOptions::new()
        }
        .filter("Images", &["png", "jpg", "jpeg", "webp"]);
        tx.open_file(options, Self::image_chosen);
    }

    pub(crate) fn paste_image(&mut self, tx: &mut Tx) {
        tx.read_clipboard(Self::pasted);
    }

    pub(crate) fn pasted(&mut self, content: &ClipboardContent, tx: &mut Tx) {
        let source = if let Some(image) = content.image() {
            Source::Encoded(image.png().into())
        } else if let Some(path) = content.files().first() {
            Source::File(path.clone())
        } else {
            self.say("There is no image to paste.".into(), tx);
            return;
        };
        self.photo.load(source, self.waker.clone());
    }

    fn image_chosen(&mut self, answer: FileDialogResult, tx: &mut Tx) {
        match answer {
            Ok(Some(path)) => self.photo.load(Source::File(path), self.waker.clone()),
            Ok(None) => {}
            Err(error) => {
                self.photo.fail(error.to_string());
                self.say("The file dialog could not open.".into(), tx);
            }
        }
    }

    fn announce_photo(&mut self, tx: &mut Tx) {
        let message = match &self.photo {
            Photo::Ready { image, .. } => {
                format!("Image opened, {} by {} pixels.", image.width, image.height)
            }
            Photo::Failed(message) => message.clone(),
            Photo::None | Photo::Loading(_) => return,
        };
        self.say(message, tx);
    }

    fn report(&mut self, result: Result<Event, GameError>, tx: &mut Tx) {
        let message = match result {
            Ok(event) => event.to_string(),
            Err(error) => error.to_string(),
        };
        self.say(message, tx);
    }

    fn report_failure(&mut self, result: Result<(), GameError>, tx: &mut Tx) {
        if let Err(error) = result {
            self.say(error.to_string(), tx);
        }
    }

    fn say(&mut self, message: String, tx: &mut Tx) {
        tx.announce(message.as_str(), LiveRegion::Polite);
        self.message = message;
    }

    fn on_key(&mut self, event: &KeyEvent, tx: &mut Tx) -> bool {
        let Some(shortcut) = shortcut(event) else {
            return false;
        };
        match shortcut {
            Shortcut::Move(direction) => {
                self.game.move_selection(direction);
                self.focus_board(true, tx);
            }
            Shortcut::Digit(value) => self.enter(value, tx),
            Shortcut::Erase => self.erase(tx),
            Shortcut::Undo => self.undo(tx),
            Shortcut::ToggleNotes => self.toggle_notes(tx),
            Shortcut::OpenImage => self.open_image(tx),
        }
        true
    }

    fn on_focus(&mut self, focused: bool, tx: &mut Tx) {
        let result = self.game.set_focused(focused, now(tx));
        self.report_failure(result, tx);
        self.schedule_tick(tx);
    }

    fn on_power(&mut self, event: PowerEvent, tx: &mut Tx) {
        let (reason, active) = match event {
            PowerEvent::WillSleep => (Suspension::Asleep, true),
            PowerEvent::DidWake { user: true } => (Suspension::Asleep, false),
            PowerEvent::ScreenLocked | PowerEvent::SessionInactive => (Suspension::Locked, true),
            PowerEvent::ScreenUnlocked | PowerEvent::SessionActive => (Suspension::Locked, false),
            _ => return,
        };
        let result = self.game.set_suspended(reason, active, now(tx));
        self.report_failure(result, tx);
        self.schedule_tick(tx);
    }

    fn poll(&mut self, clock: f64, tx: &mut Tx) -> bool {
        let mut changed = false;
        if !self.started {
            self.started = true;
            self.focus_board(false, tx);
        }
        if self.photo.poll() {
            self.announce_photo(tx);
            changed = true;
        }
        if self.game.timer_running() && clock >= self.next_tick {
            let result = self.game.tick(now(tx));
            self.report_failure(result, tx);
            self.schedule_tick(tx);
            changed = true;
        }
        changed
    }

    fn schedule_tick(&mut self, tx: &mut Tx) {
        if self.game.timer_running() {
            self.next_tick = tx.clock() + TICK.as_secs_f64();
            tx.wake_after(TICK);
        }
    }
}

/// For the few places Rune gives no `Tx` to ask.
pub(crate) fn system_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |time| {
            u64::try_from(time.as_millis()).unwrap_or(u64::MAX)
        })
}

fn now(tx: &Tx) -> u64 {
    u64::try_from(tx.unix_ms()).unwrap_or(0)
}

fn attempt_id(number: u32) -> String {
    format!("attempt-{number}")
}

pub fn app() -> App<State> {
    App::new(AppSpec {
        min_size: Some((820.0, 640.0)),
        fonts: theme::FONTS,
        families: theme::FAMILIES,
        setup: Some(|state: &mut State, waker| state.waker = Some(waker)),
        poll: Some(State::poll),
        on_key: Some(State::on_key),
        scenes: view::SCENES,
        ..AppSpec::new("Sudoku", (980.0, 720.0), State::new, view::root)
    })
    .app_id("nz.sudoku.desktop-trial")
    .on_focus(State::on_focus)
    .on_power(State::on_power)
}
