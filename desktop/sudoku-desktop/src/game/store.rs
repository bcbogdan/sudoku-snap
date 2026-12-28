use sudoku_core::{
    session::{Candidate, SavedTiming},
    time::ActiveInterval,
};
use sudoku_store::{Result, Store};

/// Prepares a move, given the play time saved so far.
pub type Prepare<'a> =
    &'a mut dyn FnMut(Option<SavedTiming>) -> sudoku_core::error::Result<Candidate>;

/// What a game needs from storage. Each call is one transaction: an error means nothing was
/// saved.
pub trait AttemptStore {
    fn record(&self, attempt_id: &str, revision: u64, prepare: Prepare) -> Result<Candidate>;
    fn add_time(&self, attempt_id: &str, interval: ActiveInterval) -> Result<Option<SavedTiming>>;
}

impl AttemptStore for Store {
    fn record(&self, attempt_id: &str, revision: u64, prepare: Prepare) -> Result<Candidate> {
        Store::record(self, attempt_id, revision, prepare)
    }

    fn add_time(&self, attempt_id: &str, interval: ActiveInterval) -> Result<Option<SavedTiming>> {
        Store::add_time(self, attempt_id, interval)
    }
}
