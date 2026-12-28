use std::path::PathBuf;

use rune::{
    ClipboardContent, FileDialogOptions, FileDialogResult, TextEdit, Tx,
    task::{Reply, spawn_reply},
};
use sudoku_core::{
    difficulty::Difficulty,
    generator::{GeneratedPuzzle, generate},
};
use sudoku_store::Result;

use super::{Dialog, ReviewPhoto, Screen, State, announce, announce_error, now, pixels};
use crate::{
    backup::is_backup,
    photo::{PhotoScan, Progress, ScannedPhoto, Source},
    puzzles, sharing,
};

/// Which part of the screen a notice belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Task {
    Add,
    Generate,
}

pub struct Notice {
    pub task: Task,
    pub message: String,
    pub failed: bool,
}

/// Dropping it cancels the work, or at least ignores what comes of it.
enum Job {
    Photo(PhotoScan, Progress),
    Generate(
        Reply<sudoku_core::error::Result<GeneratedPuzzle>>,
        Difficulty,
    ),
}

pub struct CreateScreen {
    pub difficulty: Difficulty,
    pub notice: Option<Notice>,
    pub dragging: bool,
    job: Option<Job>,
}

impl Default for CreateScreen {
    fn default() -> Self {
        Self {
            difficulty: Difficulty::Easy,
            notice: None,
            dragging: false,
            job: None,
        }
    }
}

impl CreateScreen {
    pub fn running(&self) -> Option<Task> {
        self.job.as_ref().map(|job| match job {
            Job::Photo(..) => Task::Add,
            Job::Generate(..) => Task::Generate,
        })
    }

    fn say(&mut self, task: Task, message: impl Into<String>, tx: &mut Tx) {
        let message = message.into();
        announce(&message, tx);
        self.notice = Some(Notice {
            task,
            message,
            failed: false,
        });
    }

    fn fail(&mut self, task: Task, message: impl Into<String>, tx: &mut Tx) {
        let message = message.into();
        announce_error(&message, tx);
        self.job = None;
        self.notice = Some(Notice {
            task,
            message,
            failed: true,
        });
    }
}

impl State {
    /// Works from every screen, and shows what happens on the one for new puzzles.
    fn create_screen(&mut self, tx: &mut Tx) -> Option<&mut CreateScreen> {
        self.show_create(tx);
        match &mut self.screen {
            Screen::Create(screen) => Some(screen),
            _ => None,
        }
    }

    pub(crate) fn choose_photo(&mut self, tx: &mut Tx) {
        let options = FileDialogOptions {
            title: "Choose a Sudoku photo".into(),
            ..FileDialogOptions::new()
        }
        .filter("Images", &["jpg", "jpeg", "png", "webp", "gif"]);
        tx.open_file(options, Self::photo_chosen);
    }

    fn photo_chosen(&mut self, answer: FileDialogResult, tx: &mut Tx) {
        match answer {
            Ok(Some(path)) => self.read_photo(Source::File(path), tx),
            Ok(None) => {}
            Err(_) => {
                if let Some(screen) = self.create_screen(tx) {
                    let message = "The file dialog could not open. Drop a photo here or paste one.";
                    screen.fail(Task::Add, message, tx);
                }
            }
        }
    }

    pub(crate) fn paste_photo(&mut self, tx: &mut Tx) {
        tx.read_clipboard(Self::pasted);
    }

    pub(crate) fn pasted(&mut self, content: &ClipboardContent, tx: &mut Tx) {
        if self.dialog.is_some() {
            return;
        }
        if let Some(image) = content.image() {
            self.read_photo(Source::Encoded(image.png().into()), tx);
        } else if let Some(path) = content.files().first() {
            self.read_photo(Source::File(path.clone()), tx);
        } else if sharing::looks_like_link(content.text()) {
            let text = content.text().to_owned();
            if let Err(message) = self.open_link(&text, tx) {
                self.show_dialog(Dialog::OpenLink, tx);
                self.field = TextEdit::new(text);
                self.dialog_problem(message, tx);
            }
        } else if let Screen::Create(screen) = &mut self.screen {
            let message = "No image on the clipboard. Copy an image, then paste again.";
            if screen.job.is_none() {
                screen.fail(Task::Add, message, tx);
            }
        }
    }

    pub(crate) fn dropped(&mut self, files: &[PathBuf], tx: &mut Tx) {
        self.drag_over(false);
        if self.dialog.is_some() {
            return;
        }
        if let Some(path) = files.first() {
            if is_backup(path) {
                self.open_backup(path, tx);
            } else {
                self.read_photo(Source::File(path.clone()), tx);
            }
        }
    }

    pub(crate) fn drag_over(&mut self, over: bool) {
        if let Screen::Create(screen) = &mut self.screen {
            screen.dragging = over && screen.job.is_none();
        }
    }

    fn read_photo(&mut self, source: Source, tx: &mut Tx) {
        let waker = self.waker.clone();
        let Some(screen) = self.create_screen(tx) else {
            return;
        };
        if screen.job.is_some() {
            return;
        }
        match PhotoScan::start(source, waker) {
            Ok(scan) => {
                let progress = scan.progress();
                screen.say(Task::Add, progress.message(), tx);
                screen.job = Some(Job::Photo(scan, progress));
                tx.focus_when_shown("cancel-photo", tx.focus_visible());
            }
            Err(error) => screen.fail(Task::Add, error.to_string(), tx),
        }
    }

    pub(crate) fn set_difficulty(&mut self, difficulty: Difficulty) {
        if let Screen::Create(screen) = &mut self.screen {
            screen.difficulty = difficulty;
        }
    }

    pub(crate) fn generate(&mut self, tx: &mut Tx) {
        let waker = self.waker.clone();
        let Screen::Create(screen) = &mut self.screen else {
            return;
        };
        if screen.job.is_some() {
            return;
        }
        let difficulty = screen.difficulty;
        let seed = puzzles::random_seed();
        match spawn_reply("make-puzzle", waker, move || generate(difficulty, seed)) {
            Ok(reply) => {
                let label = puzzles::difficulty_label(difficulty);
                let message = format!("Making your puzzle. Level: {label}…");
                screen.say(Task::Generate, message, tx);
                screen.job = Some(Job::Generate(reply, difficulty));
                tx.focus_when_shown("cancel-generate", tx.focus_visible());
            }
            Err(error) => screen.fail(Task::Generate, error.to_string(), tx),
        }
    }

    pub(crate) fn cancel_job(&mut self, tx: &mut Tx) {
        let Screen::Create(screen) = &mut self.screen else {
            return;
        };
        let (task, message, origin) = match screen.job.take() {
            Some(Job::Photo(..)) => (
                Task::Add,
                "Photo processing cancelled. Choose another photo or enter clues manually.",
                "choose-photo",
            ),
            Some(Job::Generate(..)) => (
                Task::Generate,
                "Cancelled. No puzzle was saved.",
                "generate",
            ),
            None => return,
        };
        screen.say(task, message, tx);
        tx.focus_when_shown(origin, tx.focus_visible());
    }

    pub(crate) fn create_by_hand(&mut self, tx: &mut Tx) {
        let Some(store) = self.store.clone() else {
            return;
        };
        let created = puzzles::create_blank(&store, now(tx));
        let shown = created.and_then(|draft| self.show_review(draft, ReviewPhoto::None, tx));
        self.report_create(Task::Add, shown, tx);
    }

    pub(super) fn poll_create(&mut self, tx: &mut Tx) -> bool {
        let Screen::Create(screen) = &mut self.screen else {
            return false;
        };
        match &mut screen.job {
            None => false,
            Some(Job::Photo(scan, shown)) => {
                if let Some(result) = scan.take() {
                    screen.job = None;
                    match result {
                        Ok(photo) => {
                            let shown = self.review_photo(photo, tx);
                            self.report_create(Task::Add, shown, tx);
                        }
                        Err(error) => {
                            screen.fail(Task::Add, error.to_string(), tx);
                            tx.focus_when_shown("choose-photo", tx.focus_visible());
                        }
                    }
                    return true;
                }
                let progress = scan.progress();
                if progress == *shown {
                    return false;
                }
                *shown = progress;
                screen.say(Task::Add, progress.message(), tx);
                true
            }
            Some(Job::Generate(reply, difficulty)) => {
                let Some(result) = reply.take() else {
                    return false;
                };
                let difficulty = *difficulty;
                screen.job = None;
                match result {
                    Ok(Ok(made)) => {
                        let shown = self.play_generated(made, difficulty, tx);
                        self.report_create(Task::Generate, shown, tx);
                    }
                    Ok(Err(error)) => screen.fail(Task::Generate, error.to_string(), tx),
                    Err(_) => {
                        let error = sudoku_core::error::Error::GenerationFailed;
                        screen.fail(Task::Generate, error.to_string(), tx);
                    }
                }
                true
            }
        }
    }

    fn review_photo(&mut self, photo: ScannedPhoto, tx: &mut Tx) -> Result<()> {
        let Some(store) = self.store.clone() else {
            return Ok(());
        };
        let draft = puzzles::create_from_photo(&store, &photo, now(tx))?;
        let photo = ReviewPhoto::Ready(pixels(photo.upright));
        self.show_review(draft, photo, tx)
    }

    fn play_generated(
        &mut self,
        made: GeneratedPuzzle,
        difficulty: Difficulty,
        tx: &mut Tx,
    ) -> Result<()> {
        let Some(store) = self.store.clone() else {
            return Ok(());
        };
        let (puzzle, attempt) = puzzles::create_game(&store, made.clues, difficulty, now(tx))?;
        self.show_play(puzzle, attempt, tx)
    }

    /// Nothing was saved, so the player stays here and can try again.
    fn report_create(&mut self, task: Task, result: Result<()>, tx: &mut Tx) {
        if let (Err(error), Screen::Create(screen)) = (result, &mut self.screen) {
            screen.fail(task, error.to_string(), tx);
        }
    }
}
