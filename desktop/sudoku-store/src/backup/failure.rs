use std::{fmt, io};

use sudoku_core::backup::BackupError;

use crate::StoreError;

/// Every one of them leaves the collection as it was and no backup behind. The messages are
/// shown to the player as they are.
#[derive(Debug)]
pub enum BackupFailure {
    Cancelled,
    /// The contents break the format, or do not fit in it.
    Format(BackupError),
    Read(io::Error),
    Write(io::Error),
    /// Another backup is being written under the same name.
    InUse,
    Store(StoreError),
}

impl fmt::Display for BackupFailure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        const FULL: &str = "There is not enough space on this device, so nothing was changed. \
                            Free some space, then try again.";
        match self {
            Self::Cancelled => f.write_str("Cancelled."),
            Self::Format(error) => error.fmt(f),
            Self::Read(_) => f.write_str(
                "This file could not be read. If it is stored online, download it to this device \
                 first.",
            ),
            Self::Write(error) if error.kind() == io::ErrorKind::StorageFull => f.write_str(FULL),
            Self::Write(error) if error.kind() == io::ErrorKind::PermissionDenied => {
                f.write_str("This folder cannot be written to. Choose another one.")
            }
            Self::Write(error) => write!(f, "The file could not be written: {error}."),
            Self::InUse => f.write_str(
                "Another copy of the app is saving a backup with this name. Choose another name.",
            ),
            Self::Store(StoreError::Full) => f.write_str(FULL),
            Self::Store(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for BackupFailure {}

impl From<BackupError> for BackupFailure {
    fn from(error: BackupError) -> Self {
        Self::Format(error)
    }
}

impl From<StoreError> for BackupFailure {
    fn from(error: StoreError) -> Self {
        Self::Store(error)
    }
}

impl From<rusqlite::Error> for BackupFailure {
    fn from(error: rusqlite::Error) -> Self {
        Self::Store(error.into())
    }
}
