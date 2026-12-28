use std::collections::HashMap;

use rusqlite::Connection;
use sudoku_core::{board::Board, record::PuzzleRecord};

use crate::{
    Result, Store, StoreError,
    puzzles::read_puzzle,
    rows::{Reader, find},
};

/// Everything a list of puzzles shows, without reading photos or histories.
#[derive(Debug, Default)]
pub struct Library {
    /// Newest first.
    pub entries: Vec<LibraryEntry>,
    /// Puzzles left out because their saved record cannot be read. They stay in the file.
    pub unreadable: usize,
}

#[derive(Debug)]
pub struct LibraryEntry {
    pub puzzle: PuzzleRecord,
    /// Newest first.
    pub attempts: Vec<AttemptSummary>,
    /// Where the attempt to show stands, if there is one and it can be read.
    pub preview: Option<Preview>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AttemptSummary {
    pub id: String,
    pub started_at: u64,
    pub completed: bool,
    move_count: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Preview {
    pub board: Board,
    pub completed: bool,
}

impl LibraryEntry {
    /// The attempt to go on with: the newest unfinished one, or else the newest.
    pub fn current_attempt(&self) -> Option<&AttemptSummary> {
        self.attempts
            .iter()
            .find(|attempt| !attempt.completed)
            .or(self.attempts.first())
    }

    pub fn completed_count(&self) -> usize {
        self.attempts.iter().filter(|it| it.completed).count()
    }

    pub fn in_progress(&self) -> bool {
        self.attempts.iter().any(|attempt| !attempt.completed)
    }

    /// The attempt to show exists, but its latest position cannot be read.
    pub fn damaged(&self) -> bool {
        self.preview.is_none() && !self.attempts.is_empty()
    }
}

impl Store {
    /// The attempt to go on with, chosen as [`LibraryEntry::current_attempt`] does.
    pub fn current_attempt(&self, puzzle_id: &str) -> Result<Option<String>> {
        let sql = "SELECT id FROM attempts WHERE puzzle_id = ?
                   ORDER BY completed_at IS NOT NULL, started_at DESC, id LIMIT 1";
        find(&self.connection, sql, puzzle_id, "attempt", |row| {
            row.get("id")
        })
    }

    /// A damaged puzzle or attempt never hides the healthy ones.
    pub fn library(&self) -> Result<Library> {
        let transaction = self.read()?;
        let mut attempts = attempts_by_puzzle(&transaction)?;
        let mut library = Library::default();
        let mut puzzles =
            transaction.prepare("SELECT * FROM puzzles ORDER BY created_at DESC, id")?;
        let mut found = puzzles.query([])?;
        while let Some(row) = found.next()? {
            let what = "puzzle";
            match read_puzzle(&Reader { row, what }) {
                Ok(puzzle) => {
                    let mut entry = LibraryEntry {
                        attempts: attempts.remove(&puzzle.id).unwrap_or_default(),
                        puzzle,
                        preview: None,
                    };
                    entry.preview = preview(&transaction, &entry)?;
                    library.entries.push(entry);
                }
                Err(StoreError::Damaged(_)) => library.unreadable += 1,
                Err(error) => return Err(error),
            }
        }
        Ok(library)
    }
}

fn attempts_by_puzzle(connection: &Connection) -> Result<HashMap<String, Vec<AttemptSummary>>> {
    let mut grouped = HashMap::<_, Vec<_>>::new();
    let mut attempts = connection.prepare(
        "SELECT id, puzzle_id, started_at, completed_at, move_count FROM attempts
         ORDER BY started_at DESC, id",
    )?;
    let mut found = attempts.query([])?;
    while let Some(row) = found.next()? {
        let row = Reader {
            row,
            what: "attempt",
        };
        // Columns are typed, so these fail only if the file itself is broken.
        grouped
            .entry(row.get("puzzle_id")?)
            .or_default()
            .push(AttemptSummary {
                id: row.get("id")?,
                started_at: row.number("started_at").unwrap_or(0),
                completed: row.optional_number("completed_at")?.is_some(),
                move_count: row.number("move_count").unwrap_or(0),
            });
    }
    Ok(grouped)
}

fn preview(connection: &Connection, entry: &LibraryEntry) -> Result<Option<Preview>> {
    let Some(attempt) = entry.current_attempt() else {
        return Ok(None);
    };
    // The last move must be the one the header counts, or the history is incomplete.
    let latest = if attempt.move_count == 0 {
        "SELECT board, 0 AS moves FROM attempts WHERE id = ?"
    } else {
        "SELECT board, step + 1 AS moves FROM moves WHERE attempt_id = ?
         ORDER BY step DESC LIMIT 1"
    };
    let board = find(connection, latest, &attempt.id, "attempt", |row| {
        let board = row.board("board")?;
        Ok((row.number("moves")? == attempt.move_count).then_some(board))
    });
    match board {
        Ok(board) => Ok(board.flatten().map(|board| Preview {
            board,
            completed: attempt.completed,
        })),
        Err(StoreError::Damaged(_) | StoreError::DamagedFile) => Ok(None),
        Err(error) => Err(error),
    }
}
