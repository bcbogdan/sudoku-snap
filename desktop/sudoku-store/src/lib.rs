#![doc = include_str!("../README.md")]

mod attempts;
pub mod backup;
mod error;
mod library;
mod location;
mod puzzles;
mod rows;
mod schema;
mod settings;

use std::{fs, path::Path, time::Duration};

use rusqlite::{Connection, Transaction, TransactionBehavior};

pub use attempts::SavedAttempt;
pub use error::{Result, StoreError};
pub use library::{AttemptSummary, Library, LibraryEntry, Preview};
pub use location::{DATA_DIR_VARIABLE, database_path};
pub use puzzles::{Photo, PuzzleContents};

/// Another copy of the app holds the write lock for milliseconds. Waiting longer than this
/// would freeze the window, so the player gets an error to retry instead.
const LOCK_WAIT: Duration = Duration::from_secs(2);

/// Saved puzzles, photos, attempts and settings in one SQLite file.
#[derive(Debug)]
pub struct Store {
    connection: Connection,
}

impl Store {
    /// Opens the file, creating it or updating its schema if needed. A file from a newer
    /// version is refused without being written to.
    pub fn open(path: &Path) -> Result<Self> {
        schema::refuse_foreign_file(path)?;
        if let Some(folder) = path.parent() {
            create_private_folder(folder)?;
        }
        let mut connection = Connection::open(path)?;
        connection.busy_timeout(LOCK_WAIT)?;
        schema::prepare(&mut connection)?;
        Ok(Self { connection })
    }

    /// Keeps everything in memory, for tests and previews.
    pub fn in_memory() -> Result<Self> {
        let mut connection = Connection::open_in_memory()?;
        schema::prepare(&mut connection)?;
        Ok(Self { connection })
    }

    /// Takes the write lock before reading, so nothing read here can change before the commit.
    fn write(&self) -> Result<Transaction<'_>> {
        let transaction =
            Transaction::new_unchecked(&self.connection, TransactionBehavior::Immediate)?;
        Ok(transaction)
    }

    /// Everything read inside comes from the same moment.
    fn read(&self) -> Result<Transaction<'_>> {
        let transaction =
            Transaction::new_unchecked(&self.connection, TransactionBehavior::Deferred)?;
        Ok(transaction)
    }
}

fn create_private_folder(folder: &Path) -> Result<()> {
    let mut builder = fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    builder.create(folder)?;
    Ok(())
}
