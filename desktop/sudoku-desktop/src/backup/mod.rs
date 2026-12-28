//! Backups on another thread, so that the window keeps working. Has no UI types.

pub mod text;

use std::{
    fs, io,
    ops::ControlFlow,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

use rune::{Waker, task::Reply};
use sudoku_store::{
    Store,
    backup::{BackupFailure, BackupMade, OpenedBackup, Outcome, Progress, RestorePreview, Step},
};

/// Drawing progress more often than this only slows the work down.
const REPORT_EVERY: Duration = Duration::from_millis(50);
/// How long to wait for cancelled work when the app quits.
const STOPS_WITHIN: Duration = Duration::from_secs(2);

pub enum Done {
    Made(BackupMade),
    Opened(Box<OpenedBackup>, RestorePreview),
    Restored(RestorePreview),
    /// Nothing was saved. Here is what restoring would do now.
    Changed(Box<OpenedBackup>, RestorePreview),
}

/// Why there is no result. Either way nothing was changed.
pub enum Stopped {
    Cancelled,
    /// In words for the player.
    Failed(String),
}

type Result = std::result::Result<Done, BackupFailure>;

struct Shared {
    cancelled: AtomicBool,
    progress: Mutex<Progress>,
}

/// Dropping it does not stop the work, because only the result says whether a restore was
/// already saved when it was cancelled.
pub struct BackupJob {
    reply: Reply<Result>,
    shared: Arc<Shared>,
}

impl BackupJob {
    pub fn back_up(
        database: PathBuf,
        destination: PathBuf,
        now: u64,
        wake: Option<Waker>,
    ) -> io::Result<Self> {
        Self::start(Step::ReadingPuzzles, wake, move |watch| {
            let store = Store::open(&database)?;
            Ok(Done::Made(store.back_up(&destination, now, watch)?))
        })
    }

    pub fn open(database: PathBuf, file: PathBuf, wake: Option<Waker>) -> io::Result<Self> {
        Self::start(Step::CheckingFile, wake, move |watch| {
            let backup = OpenedBackup::open(&file, watch)?;
            let preview = Store::open(&database)?.preview_restore(&backup, watch)?;
            Ok(Done::Opened(Box::new(backup), preview))
        })
    }

    pub fn restore(
        database: PathBuf,
        backup: Box<OpenedBackup>,
        agreed: RestorePreview,
        wake: Option<Waker>,
    ) -> io::Result<Self> {
        Self::start(Step::SavingPuzzles, wake, move |watch| {
            let outcome = Store::open(&database)?.restore(&backup, &agreed, watch)?;
            Ok(match outcome {
                Outcome::Restored(done) => Done::Restored(done),
                Outcome::Changed(preview) => Done::Changed(backup, preview),
            })
        })
    }

    fn start(
        step: Step,
        wake: Option<Waker>,
        work: impl FnOnce(&mut sudoku_store::backup::Watch) -> Result + Send + 'static,
    ) -> io::Result<Self> {
        let shared = Arc::new(Shared {
            cancelled: AtomicBool::new(false),
            progress: Mutex::new(Progress {
                step,
                done: 0,
                total: 0,
            }),
        });
        let worker = Arc::clone(&shared);
        let progressed = wake.clone();
        let reply = rune::task::spawn_reply("backup", wake, move || {
            let mut reported = (step, Instant::now());
            work(&mut |progress| {
                if worker.cancelled.load(Ordering::Relaxed) {
                    return ControlFlow::Break(());
                }
                *worker.progress() = progress;
                if progress.step != reported.0 || reported.1.elapsed() >= REPORT_EVERY {
                    reported = (progress.step, Instant::now());
                    if let Some(wake) = &progressed {
                        wake();
                    }
                }
                ControlFlow::Continue(())
            })
        })?;
        Ok(Self { reply, shared })
    }

    pub fn progress(&self) -> Progress {
        *self.shared.progress()
    }

    /// The work ends soon, usually as [`BackupFailure::Cancelled`].
    pub fn cancel(&self) {
        self.shared.cancelled.store(true, Ordering::Relaxed);
    }

    /// The result, once.
    pub fn take(&mut self) -> Option<std::result::Result<Done, Stopped>> {
        Some(match self.reply.take()? {
            Ok(Ok(done)) => Ok(done),
            Ok(Err(BackupFailure::Cancelled)) => Err(Stopped::Cancelled),
            Ok(Err(failure)) => Err(Stopped::Failed(failure.to_string())),
            Err(_) => {
                let message = "Something went wrong, so nothing was changed. Please try again.";
                Err(Stopped::Failed(message.into()))
            }
        })
    }

    /// Cancels the work and gives it time to clean up after itself.
    pub fn stop(self) {
        self.cancel();
        let begun = Instant::now();
        while self.reply.is_pending() && begun.elapsed() < STOPS_WITHIN {
            thread::sleep(Duration::from_millis(5));
        }
    }
}

impl Shared {
    fn progress(&self) -> std::sync::MutexGuard<'_, Progress> {
        self.progress.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Tells a backup from a photo among dropped files. The name is only a hint, so a renamed
/// backup still counts by its first bytes.
pub fn is_backup(path: &Path) -> bool {
    let named = path
        .extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("sudokubackup"));
    named || starts_like_backup(path).unwrap_or(false)
}

fn starts_like_backup(path: &Path) -> io::Result<bool> {
    const SIGNATURE: &[u8] = b"\x89SUDOKU\n";
    let mut start = [0; SIGNATURE.len()];
    io::Read::read_exact(&mut fs::File::open(path)?, &mut start)?;
    Ok(start == SIGNATURE)
}
