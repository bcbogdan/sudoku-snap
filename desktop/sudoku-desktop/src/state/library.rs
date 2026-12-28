use rune::Tx;
use sudoku_core::puzzle::FinalizedPuzzle;
use sudoku_store::{Library, LibraryEntry, Result, Store, StoreError};

use super::{Screen, State, announce, announce_error, now};
use crate::puzzles;

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum Filter {
    #[default]
    All,
    InProgress,
    Completed,
}

impl Filter {
    pub const ALL: [Self; 3] = [Self::All, Self::InProgress, Self::Completed];

    pub fn label(self) -> &'static str {
        match self {
            Self::All => "All",
            Self::InProgress => "In progress",
            Self::Completed => "Completed",
        }
    }

    fn shows(self, entry: &LibraryEntry) -> bool {
        match self {
            Self::All => true,
            Self::InProgress => entry.in_progress(),
            Self::Completed => entry.completed_count() > 0,
        }
    }
}

pub struct Problem {
    pub message: String,
    /// A puzzle whose attempt is damaged can still be played from the start.
    pub playable_puzzle: Option<String>,
}

pub struct LibraryScreen {
    pub library: Library,
    pub filter: Filter,
    /// Places in `library.entries`.
    pub shown: Vec<usize>,
    pub problem: Option<Problem>,
}

impl LibraryScreen {
    pub fn load(store: &Store) -> Screen {
        match store.library() {
            Ok(library) => Screen::Library(Self {
                shown: (0..library.entries.len()).collect(),
                library,
                filter: Filter::All,
                problem: None,
            }),
            Err(error) => Screen::Unavailable(error.to_string()),
        }
    }

    pub fn count(&self, filter: Filter) -> usize {
        let entries = self.library.entries.iter();
        entries.filter(|entry| filter.shows(entry)).count()
    }

    pub fn entry(&self, position: usize) -> Option<&LibraryEntry> {
        self.library.entries.get(*self.shown.get(position)?)
    }

    pub fn first_stop(&self) -> String {
        match self.entry(0) {
            Some(entry) => entry.puzzle.id.clone(),
            None => "new-puzzle".into(),
        }
    }

    fn set_filter(&mut self, filter: Filter) {
        self.filter = filter;
        let entries = self.library.entries.iter().enumerate();
        self.shown = entries
            .filter(|(_, entry)| filter.shows(entry))
            .map(|(place, _)| place)
            .collect();
    }
}

impl State {
    pub(crate) fn set_filter(&mut self, filter: Filter, tx: &mut Tx) {
        if let Screen::Library(screen) = &mut self.screen {
            screen.set_filter(filter);
            let count = screen.shown.len();
            let noun = if count == 1 { "puzzle" } else { "puzzles" };
            announce(&format!("{count} {noun} shown."), tx);
        }
    }

    pub(super) fn library_problem(&mut self, puzzle_id: &str, error: &StoreError, tx: &mut Tx) {
        let damaged_attempt = matches!(error, StoreError::Damaged("attempt"));
        let message = if damaged_attempt {
            "This attempt’s saved moves are damaged, so it cannot be opened.".into()
        } else {
            error.to_string()
        };
        announce_error(&message, tx);
        if let Screen::Library(screen) = &mut self.screen {
            if damaged_attempt {
                tx.focus_when_shown("start-again", tx.focus_visible());
            }
            screen.problem = Some(Problem {
                message,
                playable_puzzle: damaged_attempt.then(|| puzzle_id.into()),
            });
        }
    }

    /// Leaves a damaged attempt alone and starts another one on the same puzzle.
    pub(crate) fn start_again(&mut self, puzzle_id: &str, tx: &mut Tx) {
        if let Err(error) = self.try_start_again(puzzle_id, tx) {
            self.library_problem(puzzle_id, &error, tx);
        }
    }

    fn try_start_again(&mut self, puzzle_id: &str, tx: &mut Tx) -> Result<()> {
        let Some(store) = self.store.clone() else {
            return Ok(());
        };
        let puzzle = FinalizedPuzzle::from_record(store.puzzle(puzzle_id)?)?;
        let attempt = puzzles::start_attempt(&store, &puzzle, now(tx))?;
        self.show_play(puzzle, attempt, tx)
    }
}
