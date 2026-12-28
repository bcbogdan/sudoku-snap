use rune::Tx;
use sudoku_store::{Library, LibraryEntry, Result, Store};

use super::{Screen, State, announce};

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

pub struct LibraryScreen {
    pub library: Library,
    pub filter: Filter,
    /// Places in `library.entries`.
    pub shown: Vec<usize>,
    pub problem: Option<String>,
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

    /// Goes to the library to say why a puzzle did not open.
    pub(super) fn explain_in_library(&mut self, result: Result<()>, tx: &mut Tx) {
        if let Err(error) = result {
            if !matches!(self.screen, Screen::Library(_)) {
                self.show_library(tx);
            }
            self.show_problem(error.to_string(), tx);
        }
    }
}
