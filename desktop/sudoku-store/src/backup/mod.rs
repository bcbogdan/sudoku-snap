//! Moves a whole collection to and from one file. `sudoku_core::backup` owns the format and
//! decides what a restore does; this is the database and file around it.

mod create;
mod failure;
mod partial;
mod restore;

use std::ops::ControlFlow;

pub use create::{BackupMade, BackupReport};
pub use failure::BackupFailure;
pub use restore::{OpenedBackup, Outcome, RestorePreview};

type Result<T> = std::result::Result<T, BackupFailure>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    ReadingPuzzles,
    AddingPhotos,
    CheckingFile,
    SavingPuzzles,
    SavingAttempts,
}

/// `done` counts records, or bytes while a file is checked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Progress {
    pub step: Step,
    pub done: u64,
    pub total: u64,
}

/// Called before every record. Breaking off cancels the work and leaves nothing behind.
pub type Watch<'a> = dyn FnMut(Progress) -> ControlFlow<()> + 'a;

fn tell(watch: &mut Watch, step: Step, done: u64, total: u64) -> Result<()> {
    match watch(Progress { step, done, total }) {
        ControlFlow::Continue(()) => Ok(()),
        ControlFlow::Break(()) => Err(BackupFailure::Cancelled),
    }
}
