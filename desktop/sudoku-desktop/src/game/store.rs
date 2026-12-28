//! Where played moves are kept. SQLite replaces [`MemoryStore`] behind the same trait.

use std::{fmt, io};

use sudoku_core::{
    record::{AttemptRecord, MoveRecord},
    session::AttemptHeader,
};

#[derive(Debug)]
pub struct StoreError(pub String);

impl fmt::Display for StoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Could not save: {}", self.0)
    }
}

impl std::error::Error for StoreError {}

impl From<io::Error> for StoreError {
    fn from(error: io::Error) -> Self {
        Self(error.to_string())
    }
}

pub trait AttemptStore {
    fn create(&mut self, attempt: &AttemptRecord) -> Result<(), StoreError>;

    /// Writes the header and the move, if any, as one transaction. An error must leave the
    /// stored attempt as it was.
    fn save(
        &mut self,
        header: &AttemptHeader,
        appended: Option<&MoveRecord>,
    ) -> Result<(), StoreError>;
}

/// Keeps the current attempt until the app closes.
#[derive(Debug, Default)]
pub struct MemoryStore {
    attempt: Option<AttemptRecord>,
}

impl MemoryStore {
    pub fn attempt(&self) -> Option<&AttemptRecord> {
        self.attempt.as_ref()
    }
}

impl AttemptStore for MemoryStore {
    fn create(&mut self, attempt: &AttemptRecord) -> Result<(), StoreError> {
        self.attempt = Some(attempt.clone());
        Ok(())
    }

    fn save(
        &mut self,
        header: &AttemptHeader,
        appended: Option<&MoveRecord>,
    ) -> Result<(), StoreError> {
        let attempt = self
            .attempt
            .as_mut()
            .filter(|attempt| attempt.id == header.id)
            .ok_or_else(|| StoreError("this attempt is not stored.".into()))?;
        attempt.moves.extend(appended.cloned());
        attempt.completed_at = header.completed_at;
        attempt.duration_ms = header.duration_ms;
        attempt.active_ms = header.active_ms;
        attempt.last_active_end = header.last_active_end;
        attempt.revision = header.revision;
        Ok(())
    }
}
