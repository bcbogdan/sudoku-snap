use rusqlite::{Connection, OptionalExtension, named_params, params};
use serde_json::json;
use sudoku_core::{
    board::CellIndex,
    record::{AttemptRecord, PuzzleRecord, PuzzleStatus},
};

use crate::{
    Result, Store, StoreError,
    attempts::insert_attempt,
    rows::{Reader, dump, find, integer},
};

const PUZZLE: &str = "puzzle";
const PHOTO: &str = "photo";

/// The file the player chose, exactly as it was.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Photo {
    pub media_type: String,
    /// Clockwise quarter turns that show the puzzle upright. Backups do not record this, so it
    /// is missing for a restored photo until the app has worked it out again.
    pub quarter_turns: Option<u8>,
    pub bytes: Vec<u8>,
}

/// What removing a puzzle deletes. The player agrees to exactly this.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PuzzleContents {
    pub attempts: u64,
    pub moves: u64,
    pub photo: bool,
    revision: u64,
}

impl Store {
    pub fn puzzle(&self, id: &str) -> Result<PuzzleRecord> {
        read_saved_puzzle(&self.connection, id)?.ok_or(StoreError::Missing(PUZZLE))
    }

    pub fn photo(&self, puzzle_id: &str) -> Result<Option<Photo>> {
        read_photo(&self.connection, puzzle_id)
    }

    /// Remembers how to turn a photo that came without it.
    pub fn set_photo_turns(&self, puzzle_id: &str, quarter_turns: u8) -> Result<()> {
        self.connection.execute(
            "UPDATE photos SET quarter_turns = ? WHERE puzzle_id = ? AND quarter_turns IS NULL",
            params![quarter_turns, puzzle_id],
        )?;
        Ok(())
    }

    pub fn add_puzzle(&self, puzzle: &PuzzleRecord, photo: Option<&Photo>) -> Result<()> {
        let transaction = self.write()?;
        insert_puzzle(&transaction, puzzle)?;
        if let Some(photo) = photo {
            let Photo {
                media_type,
                quarter_turns,
                bytes,
            } = photo;
            insert_photo(&transaction, &puzzle.id, media_type, *quarter_turns, bytes)?;
        }
        Ok(transaction.commit()?)
    }

    /// Adds a puzzle that needs no review together with its first attempt.
    pub fn add_game(&self, puzzle: &PuzzleRecord, attempt: &AttemptRecord) -> Result<()> {
        let transaction = self.write()?;
        insert_puzzle(&transaction, puzzle)?;
        insert_attempt(&transaction, attempt)?;
        Ok(transaction.commit()?)
    }

    /// Replaces the puzzle saved at `revision`.
    pub fn save_puzzle(&self, puzzle: &PuzzleRecord, revision: u64) -> Result<()> {
        let transaction = self.write()?;
        update_puzzle(&transaction, puzzle, revision)?;
        Ok(transaction.commit()?)
    }

    /// Counts rows, so it works for damaged attempts too.
    pub fn puzzle_contents(&self, id: &str) -> Result<PuzzleContents> {
        puzzle_contents(&self.connection, id)?.ok_or(StoreError::Missing(PUZZLE))
    }

    /// Deletes the puzzle with its photo and attempts, unless something was added to it since
    /// `agreed` was read. Another copy of the app that has it open can then save nothing more.
    pub fn remove_puzzle(&self, id: &str, agreed: &PuzzleContents) -> Result<()> {
        let transaction = self.write()?;
        match puzzle_contents(&transaction, id)? {
            None => return Err(StoreError::Missing(PUZZLE)),
            Some(contents) if contents != *agreed => return Err(StoreError::Changed),
            Some(_) => {}
        }
        transaction.execute("DELETE FROM puzzles WHERE id = ?", [id])?;
        Ok(transaction.commit()?)
    }

    /// Saves a puzzle that came from a link, or returns the ID of the one that came from the
    /// same link before, whatever has happened to it since.
    pub fn import_shared(&self, puzzle: &PuzzleRecord, legacy_share_key: &str) -> Result<String> {
        let transaction = self.write()?;
        let sql = "SELECT id FROM puzzles WHERE share_key IN (?1, ?2) ORDER BY id LIMIT 1";
        let existing = transaction
            .query_row(sql, params![puzzle.share_key, legacy_share_key], |row| {
                row.get(0)
            })
            .optional()?;
        if let Some(id) = existing {
            return Ok(id);
        }
        insert_puzzle(&transaction, puzzle)?;
        transaction.commit()?;
        Ok(puzzle.id.clone())
    }

    /// Replaces the draft saved at `revision` with its finished clues and starts playing it.
    pub fn finish_review(
        &self,
        puzzle: &PuzzleRecord,
        revision: u64,
        attempt: &AttemptRecord,
    ) -> Result<()> {
        let transaction = self.write()?;
        update_puzzle(&transaction, puzzle, revision)?;
        insert_attempt(&transaction, attempt)?;
        Ok(transaction.commit()?)
    }
}

fn puzzle_contents(connection: &Connection, id: &str) -> Result<Option<PuzzleContents>> {
    let sql = "SELECT revision,
            (SELECT count(*) FROM attempts WHERE puzzle_id = ?1) AS attempts,
            (SELECT count(*) FROM moves JOIN attempts ON attempts.id = attempt_id
             WHERE puzzle_id = ?1) AS moves,
            EXISTS (SELECT 1 FROM photos WHERE puzzle_id = ?1) AS photo
        FROM puzzles WHERE id = ?1";
    find(connection, sql, id, PUZZLE, |row| {
        Ok(PuzzleContents {
            attempts: row.number("attempts")?,
            moves: row.number("moves")?,
            photo: row.get("photo")?,
            revision: row.number("revision")?,
        })
    })
}

pub fn read_puzzle(row: &Reader) -> Result<PuzzleRecord> {
    let uncertain: Vec<CellIndex> =
        serde_json::from_str(&row.get::<String>("uncertain")?).map_err(|_| row.damaged())?;
    Ok(PuzzleRecord {
        id: row.get("id")?,
        name: row.get("name")?,
        created_at: row.number("created_at")?,
        updated_at: row.number("updated_at")?,
        clues: row.board("clues")?,
        status: match row.get::<String>("status")?.as_str() {
            "draft" => PuzzleStatus::Draft,
            "ready" => PuzzleStatus::Ready,
            _ => return Err(row.damaged()),
        },
        uncertain,
        revision: row.number("revision")?,
        share_key: row.get("share_key")?,
    })
}

pub fn puzzle_ids(connection: &Connection) -> Result<Vec<String>> {
    let mut statement = connection.prepare("SELECT id FROM puzzles ORDER BY rowid")?;
    let ids = statement.query_map([], |row| row.get(0))?;
    Ok(ids.collect::<rusqlite::Result<_>>()?)
}

pub fn read_saved_puzzle(connection: &Connection, id: &str) -> Result<Option<PuzzleRecord>> {
    let sql = "SELECT * FROM puzzles WHERE id = ?";
    find(connection, sql, id, PUZZLE, read_puzzle)
}

pub fn damaged_puzzle(connection: &Connection, id: &str) -> Result<String> {
    let rows = dump(connection, "SELECT * FROM puzzles WHERE id = ?", id)?;
    Ok(json!({ "puzzle": rows }).to_string())
}

pub fn read_photo(connection: &Connection, puzzle_id: &str) -> Result<Option<Photo>> {
    let sql = "SELECT * FROM photos WHERE puzzle_id = ?";
    find(connection, sql, puzzle_id, PHOTO, |row| {
        let turns = row.optional_number("quarter_turns")?.map(u8::try_from);
        Ok(Photo {
            media_type: row.get("media_type")?,
            quarter_turns: turns.transpose().map_err(|_| row.damaged())?,
            bytes: row.get("bytes")?,
        })
    })
}

pub fn insert_photo(
    connection: &Connection,
    puzzle_id: &str,
    media_type: &str,
    quarter_turns: Option<u8>,
    bytes: &[u8],
) -> Result<()> {
    connection.execute(
        "INSERT INTO photos (puzzle_id, media_type, quarter_turns, bytes) VALUES (?, ?, ?, ?)",
        params![puzzle_id, media_type, quarter_turns, bytes],
    )?;
    Ok(())
}

pub fn insert_puzzle(connection: &Connection, puzzle: &PuzzleRecord) -> Result<()> {
    write_puzzle(
        connection,
        "INSERT INTO puzzles
            (id, name, created_at, updated_at, clues, status, uncertain, revision, share_key)
         VALUES
            (:id, :name, :created_at, :updated_at, :clues, :status, :uncertain, :revision,
             :share_key)",
        puzzle,
    )
}

fn update_puzzle(connection: &Connection, puzzle: &PuzzleRecord, revision: u64) -> Result<()> {
    let saved = find(
        connection,
        "SELECT revision FROM puzzles WHERE id = ?",
        &puzzle.id,
        PUZZLE,
        |row| row.number("revision"),
    )?;
    match saved {
        None => return Err(StoreError::Missing(PUZZLE)),
        Some(saved) if saved != revision => return Err(StoreError::Changed),
        Some(_) => {}
    }
    write_puzzle(
        connection,
        "UPDATE puzzles SET
            name = :name, created_at = :created_at, updated_at = :updated_at, clues = :clues,
            status = :status, uncertain = :uncertain, revision = :revision,
            share_key = :share_key
         WHERE id = :id",
        puzzle,
    )
}

fn write_puzzle(connection: &Connection, sql: &str, puzzle: &PuzzleRecord) -> Result<()> {
    let uncertain: Vec<usize> = puzzle.uncertain.iter().map(|cell| cell.get()).collect();
    connection.prepare_cached(sql)?.execute(named_params! {
        ":id": puzzle.id,
        ":name": puzzle.name,
        ":created_at": integer(puzzle.created_at)?,
        ":updated_at": integer(puzzle.updated_at)?,
        ":clues": puzzle.clues.digits(),
        ":status": match puzzle.status {
            PuzzleStatus::Draft => "draft",
            PuzzleStatus::Ready => "ready",
        },
        ":uncertain": serde_json::Value::from(uncertain).to_string(),
        ":revision": integer(puzzle.revision)?,
        ":share_key": puzzle.share_key,
    })?;
    Ok(())
}
