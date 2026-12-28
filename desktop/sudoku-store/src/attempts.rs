use rusqlite::{Connection, params};
use serde_json::json;
use sudoku_core::{
    record::{AttemptRecord, MoveRecord},
    session::{Candidate, SavedTiming},
    time::ActiveInterval,
};

use crate::{
    Result, Store, StoreError,
    rows::{self, Reader, dump, find, integer, optional_integer},
};

const ATTEMPT: &str = "attempt";

/// An attempt in a list, where a damaged one must not hide the others.
#[derive(Debug)]
pub struct SavedAttempt {
    pub id: String,
    pub started_at: u64,
    /// Missing if what is saved cannot be read.
    pub record: Option<AttemptRecord>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Timer {
    /// Missing only in attempts from before the web app recorded active time.
    active_ms: Option<u64>,
    last_active_end: Option<u64>,
}

impl Timer {
    fn saved(self) -> Option<SavedTiming> {
        Some(SavedTiming {
            active_ms: self.active_ms?,
            last_active_end: self.last_active_end,
        })
    }
}

impl Store {
    pub fn add_attempt(&self, attempt: &AttemptRecord) -> Result<()> {
        let transaction = self.write()?;
        insert_attempt(&transaction, attempt)?;
        Ok(transaction.commit()?)
    }

    /// The whole attempt with its history. The caller checks it against the puzzle by
    /// restoring a `Session`.
    pub fn attempt(&self, id: &str) -> Result<AttemptRecord> {
        read_attempt(&*self.read()?, id)?.ok_or(StoreError::Missing(ATTEMPT))
    }

    /// Every attempt of a puzzle with its history, newest first, as in the library.
    pub fn attempts(&self, puzzle_id: &str) -> Result<Vec<SavedAttempt>> {
        let transaction = self.read()?;
        let mut statement = transaction.prepare(
            "SELECT id, started_at FROM attempts WHERE puzzle_id = ?
             ORDER BY started_at DESC, id",
        )?;
        let found = statement
            .query_map([puzzle_id], |row| Ok((row.get(0)?, row.get::<_, i64>(1)?)))?
            .collect::<rusqlite::Result<Vec<(String, _)>>>()?;
        let attempts = found.into_iter().map(|(id, started_at)| {
            let record = match read_attempt(&transaction, &id) {
                Ok(record) => record,
                Err(StoreError::Damaged(_) | StoreError::DamagedFile) => None,
                Err(error) => return Err(error),
            };
            Ok(SavedAttempt {
                id,
                started_at: u64::try_from(started_at).unwrap_or(0),
                record,
            })
        });
        attempts.collect()
    }

    /// Saves one command as one transaction. `prepare` gets the play time saved so far, which
    /// another window may have added to, and returns what to save; accept it only once this
    /// succeeds. Reads and writes a fixed number of rows, whatever the length of the history.
    pub fn record(
        &self,
        attempt_id: &str,
        revision: u64,
        prepare: impl FnOnce(Option<SavedTiming>) -> sudoku_core::error::Result<Candidate>,
    ) -> Result<Candidate> {
        let transaction = self.write()?;
        let saved = saved_state(&transaction, attempt_id)?;
        if saved.revision != revision || saved.completed {
            return Err(StoreError::Changed);
        }
        let before = timer(&transaction, attempt_id)?;
        let candidate = prepare(before.saved())?;
        let header = candidate.header();
        if header.id != attempt_id {
            return Err(StoreError::Changed);
        }
        if let Some(played) = candidate.appended_move() {
            insert_move(&transaction, attempt_id, revision, played)?;
            transaction
                .prepare_cached(
                    "UPDATE attempts SET completed_at = ?, duration_ms = ?, revision = ?,
                        move_count = move_count + 1
                     WHERE id = ?",
                )?
                .execute(params![
                    optional_integer(header.completed_at)?,
                    optional_integer(header.duration_ms)?,
                    integer(header.revision)?,
                    attempt_id,
                ])?;
        }
        let after = Timer {
            active_ms: header.active_ms,
            last_active_end: header.last_active_end,
        };
        if after != before {
            write_timer(&transaction, attempt_id, after)?;
        }
        transaction.commit()?;
        Ok(candidate)
    }

    /// Adds play time without touching the attempt. Time already counted, here or in another
    /// window, is not counted twice. A completed attempt keeps its time.
    pub fn add_time(
        &self,
        attempt_id: &str,
        interval: ActiveInterval,
    ) -> Result<Option<SavedTiming>> {
        let transaction = self.write()?;
        let saved = saved_state(&transaction, attempt_id)?;
        let before = timer(&transaction, attempt_id)?;
        if saved.completed {
            return Ok(before.saved());
        }
        let so_far = match before.active_ms {
            Some(time) => time,
            None => last_move_time(&transaction, attempt_id)?,
        };
        let counted = before.last_active_end.unwrap_or(0);
        let added = interval.end().saturating_sub(interval.start().max(counted));
        let after = Timer {
            active_ms: Some(so_far + added),
            last_active_end: Some(interval.end().max(counted)),
        };
        write_timer(&transaction, attempt_id, after)?;
        transaction.commit()?;
        Ok(after.saved())
    }
}

/// Call it inside a transaction, because it takes several queries.
pub fn read_attempt(connection: &Connection, id: &str) -> Result<Option<AttemptRecord>> {
    let sql = "SELECT * FROM attempts WHERE id = ?";
    let read = |row: &Reader| Ok((read_header(row)?, row.number("move_count")?));
    let Some((mut attempt, move_count)) = find(connection, sql, id, ATTEMPT, read)? else {
        return Ok(None);
    };
    let timer = timer(connection, id)?;
    attempt.active_ms = timer.active_ms;
    attempt.last_active_end = timer.last_active_end;

    let mut moves =
        connection.prepare_cached("SELECT * FROM moves WHERE attempt_id = ? ORDER BY step")?;
    let mut found = moves.query([id])?;
    while let Some(row) = found.next()? {
        let row = Reader { row, what: ATTEMPT };
        if row.number("step")? != attempt.moves.len() as u64 {
            return Err(row.damaged());
        }
        attempt.moves.push(row.played_move()?);
    }
    if attempt.moves.len() as u64 != move_count {
        return Err(StoreError::Damaged(ATTEMPT));
    }
    Ok(Some(attempt))
}

/// Includes attempts of which only some rows are left.
pub fn attempt_ids(connection: &Connection) -> Result<Vec<String>> {
    let mut statement = connection.prepare(
        "SELECT id FROM attempts
         UNION SELECT attempt_id FROM timers
         UNION SELECT attempt_id FROM moves",
    )?;
    let ids = statement.query_map([], |row| row.get(0))?;
    Ok(ids.collect::<rusqlite::Result<_>>()?)
}

/// True if any row is left under this ID, so that nothing else may be saved there.
pub fn attempt_exists(connection: &Connection, id: &str) -> Result<bool> {
    let sql = "SELECT EXISTS (SELECT 1 FROM attempts WHERE id = ?1)
                   OR EXISTS (SELECT 1 FROM timers WHERE attempt_id = ?1)
                   OR EXISTS (SELECT 1 FROM moves WHERE attempt_id = ?1)";
    Ok(connection.query_row(sql, [id], |row| row.get(0))?)
}

pub fn damaged_attempt(connection: &Connection, id: &str) -> Result<String> {
    let rows = |sql| dump(connection, sql, id);
    let left = json!({
        "header": rows("SELECT * FROM attempts WHERE id = ?")?,
        "timer": rows("SELECT * FROM timers WHERE attempt_id = ?")?,
        "moves": rows("SELECT * FROM moves WHERE attempt_id = ? ORDER BY step")?,
    });
    Ok(left.to_string())
}

struct SavedState {
    revision: u64,
    completed: bool,
}

fn saved_state(connection: &Connection, id: &str) -> Result<SavedState> {
    let sql = "SELECT revision, completed_at FROM attempts WHERE id = ?";
    find(connection, sql, id, ATTEMPT, |row| {
        Ok(SavedState {
            revision: row.number("revision")?,
            completed: row.optional_number("completed_at")?.is_some(),
        })
    })?
    .ok_or(StoreError::Missing(ATTEMPT))
}

fn timer(connection: &Connection, id: &str) -> Result<Timer> {
    let sql = "SELECT * FROM timers WHERE attempt_id = ?";
    find(connection, sql, id, ATTEMPT, |row| {
        Ok(Timer {
            active_ms: row.optional_number("active_ms")?,
            last_active_end: row.optional_number("last_active_end")?,
        })
    })?
    .ok_or(StoreError::Damaged(ATTEMPT))
}

fn last_move_time(connection: &Connection, id: &str) -> Result<u64> {
    let sql = "SELECT elapsed_ms FROM moves WHERE attempt_id = ? ORDER BY step DESC LIMIT 1";
    let time = find(connection, sql, id, ATTEMPT, |row| row.number("elapsed_ms"))?;
    Ok(time.unwrap_or(0))
}

fn write_timer(connection: &Connection, id: &str, timer: Timer) -> Result<()> {
    connection
        .prepare_cached(
            "INSERT OR REPLACE INTO timers (attempt_id, active_ms, last_active_end)
             VALUES (?, ?, ?)",
        )?
        .execute(params![
            id,
            optional_integer(timer.active_ms)?,
            optional_integer(timer.last_active_end)?,
        ])?;
    Ok(())
}

fn read_header(row: &Reader) -> Result<AttemptRecord> {
    Ok(AttemptRecord {
        id: row.get("id")?,
        puzzle_id: row.get("puzzle_id")?,
        started_at: row.number("started_at")?,
        completed_at: row.optional_number("completed_at")?,
        duration_ms: row.optional_number("duration_ms")?,
        active_ms: None,
        last_active_end: None,
        initial: row.position()?,
        moves: Vec::new(),
        revision: row.number("revision")?,
    })
}

pub fn insert_attempt(connection: &Connection, attempt: &AttemptRecord) -> Result<()> {
    connection.execute(
        "INSERT INTO attempts
            (id, puzzle_id, started_at, completed_at, duration_ms, revision, move_count, board,
             notes, mistakes)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        params![
            attempt.id,
            attempt.puzzle_id,
            integer(attempt.started_at)?,
            optional_integer(attempt.completed_at)?,
            optional_integer(attempt.duration_ms)?,
            integer(attempt.revision)?,
            integer(attempt.moves.len() as u64)?,
            attempt.initial.board.digits(),
            rows::notes(&attempt.initial.notes),
            integer(attempt.initial.mistakes)?,
        ],
    )?;
    let timer = Timer {
        active_ms: attempt.active_ms,
        last_active_end: attempt.last_active_end,
    };
    write_timer(connection, &attempt.id, timer)?;
    for (step, played) in (0..).zip(&attempt.moves) {
        insert_move(connection, &attempt.id, step, played)?;
    }
    Ok(())
}

/// Adds the moves after the first `saved_moves`, which must be the ones already saved.
pub fn extend_attempt(
    connection: &Connection,
    attempt: &AttemptRecord,
    saved_moves: usize,
) -> Result<()> {
    connection.execute(
        "UPDATE attempts SET completed_at = ?, duration_ms = ?, revision = ?, move_count = ?
         WHERE id = ?",
        params![
            optional_integer(attempt.completed_at)?,
            optional_integer(attempt.duration_ms)?,
            integer(attempt.revision)?,
            integer(attempt.moves.len() as u64)?,
            attempt.id,
        ],
    )?;
    let timer = Timer {
        active_ms: attempt.active_ms,
        last_active_end: attempt.last_active_end,
    };
    write_timer(connection, &attempt.id, timer)?;
    for (step, played) in (0..).zip(&attempt.moves).skip(saved_moves) {
        insert_move(connection, &attempt.id, step, played)?;
    }
    Ok(())
}

fn insert_move(connection: &Connection, id: &str, step: u64, played: &MoveRecord) -> Result<()> {
    connection
        .prepare_cached(
            "INSERT INTO moves
                (attempt_id, step, cell, kind, undo_of, value, at, elapsed_ms, board, notes,
                 mistakes)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        )?
        .execute(params![
            id,
            integer(step)?,
            u8::from(played.cell),
            rows::kind(played.kind),
            optional_integer(played.undo_of.map(|step| step as u64))?,
            played.value.get(),
            integer(played.at)?,
            integer(played.elapsed_ms)?,
            played.position.board.digits(),
            rows::notes(&played.position.notes),
            integer(played.position.mistakes)?,
        ])?;
    Ok(())
}
