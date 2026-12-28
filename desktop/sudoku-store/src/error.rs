use std::{fmt, io};

use rusqlite::ErrorCode;

pub type Result<T> = std::result::Result<T, StoreError>;

/// Every message is shown to the player as it is.
#[derive(Debug)]
pub enum StoreError {
    /// The file was written by a newer version of the app.
    Newer,
    /// The file is a database of some other program.
    Foreign,
    /// Something else saved the same puzzle or attempt first. Load it again.
    Changed,
    Missing(&'static str),
    /// One record. The rest of the file is fine.
    Damaged(&'static str),
    /// The file itself, so nothing should be written to it.
    DamagedFile,
    /// The game rules refused the change.
    Rules(sudoku_core::error::Error),
    Busy,
    Full,
    ReadOnly,
    Io(io::Error),
    Sqlite(rusqlite::Error),
}

impl fmt::Display for StoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Newer => f.write_str(
                "Your puzzles were saved by a newer version of this app. Update the app to open \
                 them. Nothing has been changed.",
            ),
            Self::Foreign => f.write_str(
                "The saved puzzles file belongs to another program. Nothing has been changed.",
            ),
            Self::Changed => {
                f.write_str("This puzzle changed in another window. Open it again to continue.")
            }
            Self::Missing(what) => write!(f, "This {what} is no longer saved on this computer."),
            Self::Damaged(what) => write!(f, "This {what} is damaged, so it cannot be opened."),
            Self::DamagedFile => {
                f.write_str("The saved puzzles file is damaged, so this cannot be opened or saved.")
            }
            Self::Rules(error) => error.fmt(f),
            Self::Busy => {
                f.write_str("Another copy of the app is saving your puzzles. Please try again.")
            }
            Self::Full => f.write_str("Could not save. The disk is full."),
            Self::ReadOnly => {
                f.write_str("Could not save. The saved puzzles file cannot be changed.")
            }
            Self::Io(error) => write!(f, "Could not reach your saved puzzles: {error}."),
            Self::Sqlite(error) => write!(f, "Could not use your saved puzzles: {error}."),
        }
    }
}

impl std::error::Error for StoreError {}

impl From<rusqlite::Error> for StoreError {
    fn from(error: rusqlite::Error) -> Self {
        match error.sqlite_error_code() {
            Some(ErrorCode::DatabaseBusy | ErrorCode::DatabaseLocked) => Self::Busy,
            Some(ErrorCode::DiskFull) => Self::Full,
            Some(ErrorCode::ReadOnly) => Self::ReadOnly,
            Some(ErrorCode::DatabaseCorrupt | ErrorCode::NotADatabase) => Self::DamagedFile,
            _ => Self::Sqlite(error),
        }
    }
}

impl From<io::Error> for StoreError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

impl From<sudoku_core::error::Error> for StoreError {
    fn from(error: sudoku_core::error::Error) -> Self {
        Self::Rules(error)
    }
}
