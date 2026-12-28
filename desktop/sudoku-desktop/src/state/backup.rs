use std::path::{Path, PathBuf};

use rune::{FileDialogOptions, FileDialogResult, Tx};
use sudoku_store::backup::{BackupMade, OpenedBackup, Progress, RestorePreview};

use super::{LibraryScreen, Screen, State, announce, announce_error, now};
use crate::{
    backup::{BackupJob, Done, Stopped, text::step_label},
    dates,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Work {
    Creating,
    Opening,
    Restoring,
}

/// What the page about backups shows. The work goes on here if the player leaves that page,
/// until it has noticed that it was cancelled.
#[derive(Default)]
pub enum Backup {
    #[default]
    Idle,
    Working {
        work: Work,
        progress: Progress,
        job: BackupJob,
    },
    Made {
        made: BackupMade,
        path: PathBuf,
    },
    Opened {
        backup: Box<OpenedBackup>,
        preview: RestorePreview,
        /// An earlier preview was out of date, and nothing was saved.
        changed: bool,
    },
    Restored(RestorePreview),
    Cancelled(Work),
    Failed(Work, String),
}

impl Backup {
    pub fn work(&self) -> Option<Work> {
        match self {
            Self::Working { work, .. } => Some(*work),
            _ => None,
        }
    }
}

impl State {
    pub(crate) fn show_backup(&mut self, tx: &mut Tx) {
        if self.store.is_none() || matches!(self.screen, Screen::Backup { .. }) {
            return;
        }
        let empty = match &self.screen {
            Screen::Library(screen) => screen.library.entries.is_empty(),
            _ => false,
        };
        self.show_screen(Screen::Backup { empty }, tx);
    }

    fn backup_is_busy(&self) -> bool {
        self.store.is_none() || self.backup.work().is_some()
    }

    pub(crate) fn choose_backup_place(&mut self, tx: &mut Tx) {
        self.show_backup(tx);
        if self.backup_is_busy() {
            return;
        }
        let options = FileDialogOptions {
            title: "Save your backup".into(),
            file_name: Some(dates::backup_file_name(now(tx))),
            ..FileDialogOptions::new()
        };
        tx.save_file(options, |state: &mut Self, answer: FileDialogResult, tx| {
            if let Some(path) = state.chosen(answer, Work::Creating, tx) {
                state.back_up(path, tx);
            }
        });
    }

    /// Any file can be chosen, because a backup may have been renamed.
    pub(crate) fn choose_backup(&mut self, tx: &mut Tx) {
        self.show_backup(tx);
        if self.backup_is_busy() {
            return;
        }
        let options = FileDialogOptions {
            title: "Choose a backup".into(),
            ..FileDialogOptions::new()
        };
        tx.open_file(options, |state: &mut Self, answer: FileDialogResult, tx| {
            if let Some(path) = state.chosen(answer, Work::Opening, tx) {
                state.open_backup(&path, tx);
            }
        });
    }

    fn chosen(&mut self, answer: FileDialogResult, work: Work, tx: &mut Tx) -> Option<PathBuf> {
        match answer {
            Ok(path) => path,
            Err(_) => {
                self.finish_backup(
                    Backup::Failed(work, "The file dialog could not open.".into()),
                    tx,
                );
                None
            }
        }
    }

    fn back_up(&mut self, destination: PathBuf, tx: &mut Tx) {
        let (waker, now) = (self.waker.clone(), now(tx));
        self.backup_file.clone_from(&destination);
        let start = move |database| BackupJob::back_up(database, destination, now, waker);
        self.start_backup(Work::Creating, start, tx);
    }

    pub(super) fn open_backup(&mut self, file: &Path, tx: &mut Tx) {
        self.show_backup(tx);
        let (file, waker) = (file.to_path_buf(), self.waker.clone());
        self.start_backup(
            Work::Opening,
            |database| BackupJob::open(database, file, waker),
            tx,
        );
    }

    pub(crate) fn restore_backup(&mut self, tx: &mut Tx) {
        if !matches!(self.backup, Backup::Opened { .. }) {
            return;
        }
        let Backup::Opened {
            backup, preview, ..
        } = std::mem::take(&mut self.backup)
        else {
            return;
        };
        let waker = self.waker.clone();
        let start = |database| BackupJob::restore(database, backup, preview, waker);
        self.start_backup(Work::Restoring, start, tx);
    }

    fn start_backup(
        &mut self,
        work: Work,
        start: impl FnOnce(PathBuf) -> std::io::Result<BackupJob>,
        tx: &mut Tx,
    ) {
        let Some(database) = self.database.clone().filter(|_| !self.backup_is_busy()) else {
            return;
        };
        match start(database) {
            Ok(job) => {
                let progress = job.progress();
                announce(step_label(progress.step), tx);
                self.backup = Backup::Working {
                    work,
                    progress,
                    job,
                };
                tx.focus_when_shown("cancel-backup", tx.focus_visible());
            }
            Err(error) => self.finish_backup(Backup::Failed(work, error.to_string()), tx),
        }
    }

    pub(crate) fn cancel_backup(&mut self, _: &mut Tx) {
        if let Backup::Working { job, .. } = &self.backup {
            job.cancel();
        }
    }

    pub(crate) fn close_backup(&mut self, tx: &mut Tx) {
        if self.backup.work().is_none() {
            self.backup = Backup::Idle;
            tx.focus_when_shown(self.first_stop(), tx.focus_visible());
        }
    }

    /// Leaving the page is changing one's mind, as closing the web page is.
    pub(super) fn leave_backup(&mut self) {
        match &self.backup {
            Backup::Working { job, .. } => job.cancel(),
            _ => self.backup = Backup::Idle,
        }
    }

    /// A restore holds the database for as long as it runs, so anything else that saves would
    /// make the window wait.
    pub(super) fn is_restoring(&self) -> bool {
        self.backup.work() == Some(Work::Restoring)
    }

    pub(super) fn poll_backup(&mut self, tx: &mut Tx) -> bool {
        let Backup::Working {
            work,
            progress,
            job,
        } = &mut self.backup
        else {
            return false;
        };
        let work = *work;
        let Some(result) = job.take() else {
            let latest = job.progress();
            if latest == *progress {
                return false;
            }
            if step_label(latest.step) != step_label(progress.step) {
                announce(step_label(latest.step), tx);
            }
            *progress = latest;
            return true;
        };
        let finished = match result {
            Ok(Done::Made(made)) => Backup::Made {
                made,
                path: std::mem::take(&mut self.backup_file),
            },
            Ok(Done::Opened(backup, preview)) => Backup::Opened {
                backup,
                preview,
                changed: false,
            },
            Ok(Done::Changed(backup, preview)) => Backup::Opened {
                backup,
                preview,
                changed: true,
            },
            Ok(Done::Restored(done)) => Backup::Restored(done),
            Err(Stopped::Cancelled) => Backup::Cancelled(work),
            Err(Stopped::Failed(message)) => Backup::Failed(work, message),
        };
        self.finish_backup(finished, tx);
        self.save_delayed_settings(tx);
        true
    }

    fn finish_backup(&mut self, finished: Backup, tx: &mut Tx) {
        if !matches!(self.screen, Screen::Backup { .. }) {
            // The cancel came too late to stop a restore, so show what it brought.
            if let (Backup::Restored(_), Some(store), Screen::Library(_)) =
                (&finished, &self.store, &self.screen)
            {
                self.screen = LibraryScreen::load(store);
                announce("Your backup is restored.", tx);
                self.arrive(tx);
            }
            self.backup = Backup::Idle;
            return;
        }
        match &finished {
            Backup::Made { .. } => announce("Your backup is saved.", tx),
            Backup::Opened { preview, .. } if preview.summary.changes_nothing() => {
                announce("Nothing to restore. Everything in it is already here.", tx);
            }
            Backup::Opened { changed: true, .. } => announce_error(CHANGED, tx),
            Backup::Opened { .. } => announce("Restore this backup?", tx),
            Backup::Restored(_) => announce("Your backup is restored.", tx),
            Backup::Cancelled(work) => announce(cancelled(*work), tx),
            Backup::Failed(work, message) => announce_error(&failed(*work, message), tx),
            Backup::Idle | Backup::Working { .. } => {}
        }
        let next = match &finished {
            Backup::Opened { preview, .. } if !preview.summary.changes_nothing() => {
                "restore".into()
            }
            Backup::Cancelled(_) => self.first_stop(),
            _ => "close-backup".into(),
        };
        self.backup = finished;
        tx.focus_when_shown(next, tx.focus_visible());
    }
}

pub const CHANGED: &str =
    "Your puzzles changed in another window, so nothing was restored. Check the new list.";

pub fn cancelled(work: Work) -> &'static str {
    match work {
        Work::Creating => "Cancelled. No backup was made.",
        Work::Opening | Work::Restoring => "Cancelled. Your puzzles are as they were.",
    }
}

pub fn failed(work: Work, message: &str) -> String {
    match work {
        Work::Creating => format!("No backup was made. {message}"),
        Work::Opening | Work::Restoring => format!("Nothing was restored. {message}"),
    }
}

/// How far the work is, from 0 to 1. The steps count different things, so each starts again.
pub fn share_done(progress: &Progress) -> f64 {
    match progress {
        Progress { total: 0, .. } => 0.0,
        Progress { done, total, .. } => (*done as f64 / *total as f64).clamp(0.0, 1.0),
    }
}

#[cfg(test)]
mod tests {
    use sudoku_store::backup::Step;

    use super::*;

    #[test]
    fn progress_stays_within_bounds() {
        let share = |done, total| {
            share_done(&Progress {
                step: Step::CheckingFile,
                done,
                total,
            })
        };
        assert_eq!((share(0, 0), share(1, 4), share(9, 4)), (0.0, 0.25, 1.0));
    }
}
