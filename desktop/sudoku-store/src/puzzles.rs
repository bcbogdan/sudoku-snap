use rusqlite::{Connection, named_params, params};
use sudoku_core::{
    board::CellIndex,
    record::{AttemptRecord, PuzzleRecord, PuzzleStatus},
};

use crate::{
    Result, Store, StoreError,
    attempts::insert_attempt,
    rows::{Reader, find, integer},
};

const PUZZLE: &str = "puzzle";
const PHOTO: &str = "photo";

/// The file the player chose, exactly as it was.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Photo {
    pub media_type: String,
    /// Clockwise quarter turns that show the puzzle upright. The web app does not record this,
    /// so it is 0 for a photo from there.
    pub quarter_turns: u8,
    pub bytes: Vec<u8>,
}

impl Store {
    pub fn puzzle(&self, id: &str) -> Result<PuzzleRecord> {
        let sql = "SELECT * FROM puzzles WHERE id = ?";
        find(&self.connection, sql, id, PUZZLE, read_puzzle)?.ok_or(StoreError::Missing(PUZZLE))
    }

    pub fn photo(&self, puzzle_id: &str) -> Result<Option<Photo>> {
        let sql = "SELECT * FROM photos WHERE puzzle_id = ?";
        find(&self.connection, sql, puzzle_id, PHOTO, |row| {
            let turns = row.number("quarter_turns")?;
            Ok(Photo {
                media_type: row.get("media_type")?,
                quarter_turns: u8::try_from(turns).map_err(|_| row.damaged())?,
                bytes: row.get("bytes")?,
            })
        })
    }

    pub fn add_puzzle(&self, puzzle: &PuzzleRecord, photo: Option<&Photo>) -> Result<()> {
        let transaction = self.write()?;
        insert_puzzle(&transaction, puzzle)?;
        if let Some(photo) = photo {
            transaction.execute(
                "INSERT INTO photos (puzzle_id, media_type, quarter_turns, bytes)
                 VALUES (?, ?, ?, ?)",
                params![
                    puzzle.id,
                    photo.media_type,
                    photo.quarter_turns,
                    photo.bytes
                ],
            )?;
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

fn insert_puzzle(connection: &Connection, puzzle: &PuzzleRecord) -> Result<()> {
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
