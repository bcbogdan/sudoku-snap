//! The tables, and how an older file reaches them.

use std::{fs::File, io::Read, path::Path, thread, time::Duration};

use rusqlite::{Connection, ErrorCode, Transaction, TransactionBehavior};

use crate::{Result, StoreError};

/// "Sudk". Marks the file as ours, so another program's database is never altered.
const APPLICATION_ID: u32 = 0x5375_646b;

type Migration = fn(&Transaction) -> rusqlite::Result<()>;

/// The migration at index N brings a file from version N to N + 1. Never edit one that has
/// shipped; add another.
const MIGRATIONS: &[Migration] = &[create_tables, accept_restored_records];

/// Mirrors web storage schema 3: photos, moves and timers are apart from the headers, so a
/// list reads no photo and a move rewrites no history.
fn create_tables(transaction: &Transaction) -> rusqlite::Result<()> {
    transaction.execute_batch(
        "CREATE TABLE puzzles (
            id TEXT PRIMARY KEY,
            name TEXT NOT NULL,
            created_at INTEGER NOT NULL,
            updated_at INTEGER NOT NULL,
            clues TEXT NOT NULL,
            status TEXT NOT NULL,
            uncertain TEXT NOT NULL,
            revision INTEGER NOT NULL,
            share_key TEXT
        ) STRICT;
        CREATE TABLE photos (
            puzzle_id TEXT PRIMARY KEY REFERENCES puzzles ON DELETE CASCADE,
            media_type TEXT NOT NULL,
            quarter_turns INTEGER NOT NULL,
            bytes BLOB NOT NULL
        ) STRICT;
        CREATE TABLE attempts (
            id TEXT PRIMARY KEY,
            puzzle_id TEXT NOT NULL REFERENCES puzzles ON DELETE CASCADE,
            started_at INTEGER NOT NULL,
            completed_at INTEGER,
            duration_ms INTEGER,
            revision INTEGER NOT NULL,
            board TEXT NOT NULL,
            notes BLOB NOT NULL,
            mistakes INTEGER NOT NULL
        ) STRICT;
        CREATE INDEX attempts_by_puzzle ON attempts (puzzle_id);
        CREATE TABLE moves (
            attempt_id TEXT NOT NULL REFERENCES attempts ON DELETE CASCADE,
            step INTEGER NOT NULL,
            cell INTEGER NOT NULL,
            kind TEXT NOT NULL,
            undo_of INTEGER,
            value INTEGER NOT NULL,
            at INTEGER NOT NULL,
            elapsed_ms INTEGER NOT NULL,
            board TEXT NOT NULL,
            notes BLOB NOT NULL,
            mistakes INTEGER NOT NULL,
            PRIMARY KEY (attempt_id, step)
        ) STRICT, WITHOUT ROWID;
        CREATE TABLE timers (
            attempt_id TEXT PRIMARY KEY REFERENCES attempts ON DELETE CASCADE,
            active_ms INTEGER,
            last_active_end INTEGER
        ) STRICT;
        CREATE TABLE settings (
            name TEXT PRIMARY KEY,
            value TEXT NOT NULL
        ) STRICT;",
    )
}

/// A backup keeps damaged attempts as they are, so their revision need not be their number of
/// moves, and does not say how to turn a photo.
fn accept_restored_records(transaction: &Transaction) -> rusqlite::Result<()> {
    transaction.execute_batch(
        "ALTER TABLE attempts ADD COLUMN move_count INTEGER NOT NULL DEFAULT 0;
        UPDATE attempts SET move_count = revision;
        ALTER TABLE photos ALTER COLUMN quarter_turns DROP NOT NULL;",
    )
}

/// Reads the version straight from the file header, because merely opening a database in
/// SQLite can write to it.
pub fn refuse_foreign_file(path: &Path) -> Result<()> {
    let Ok(file) = File::open(path) else {
        return Ok(());
    };
    let mut header = Vec::new();
    file.take(100).read_to_end(&mut header)?;
    let number = |at: usize| {
        let bytes = header.get(at..)?.first_chunk()?;
        Some(u32::from_be_bytes(*bytes))
    };
    let (Some(version), Some(application)) = (number(60), number(68)) else {
        // Too short for a database. SQLite treats an empty file as new and refuses the rest.
        return Ok(());
    };
    if !header.starts_with(b"SQLite format 3\0") {
        return Err(StoreError::Foreign);
    }
    check_identity(version, application, MIGRATIONS.len())
}

fn check_identity(version: u32, application: u32, supported: usize) -> Result<()> {
    if application != APPLICATION_ID && (application, version) != (0, 0) {
        return Err(StoreError::Foreign);
    }
    if version as usize > supported {
        return Err(StoreError::Newer);
    }
    Ok(())
}

pub fn prepare(connection: &mut Connection) -> Result<()> {
    migrate(connection, MIGRATIONS)?;
    use_write_ahead_log(connection)?;
    // Each commit reaches the disk before it returns. The Mac needs `fullfsync` for that.
    connection.execute_batch(
        "PRAGMA synchronous = FULL;
         PRAGMA fullfsync = ON;
         PRAGMA foreign_keys = ON;",
    )?;
    Ok(())
}

/// All or nothing: a failed migration leaves the file at its old version.
fn migrate(connection: &mut Connection, migrations: &[Migration]) -> Result<()> {
    // Checked again under the lock: another copy may be migrating the same file.
    if version(connection, migrations.len())? == migrations.len() {
        return Ok(());
    }
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let from = version(&transaction, migrations.len())?;
    if from == 0 {
        let tables: u32 =
            transaction.query_row("SELECT count(*) FROM sqlite_schema", [], |row| row.get(0))?;
        if tables > 0 {
            return Err(StoreError::Foreign);
        }
    }
    for migration in &migrations[from..] {
        migration(&transaction)?;
    }
    transaction.pragma_update(None, "application_id", APPLICATION_ID)?;
    transaction.pragma_update(None, "user_version", migrations.len() as u32)?;
    transaction.commit()?;
    Ok(())
}

/// The file's version, unless this app must not write to it.
fn version(connection: &Connection, supported: usize) -> Result<usize> {
    let number = |name: &str| connection.pragma_query_value(None, name, |row| row.get::<_, u32>(0));
    let version = number("user_version")?;
    check_identity(version, number("application_id")?, supported)?;
    Ok(version as usize)
}

/// Lets one copy of the app read while another writes. SQLite does not wait for the lock on
/// this one switch, which two copies opening a new file at once can both want.
fn use_write_ahead_log(connection: &Connection) -> Result<()> {
    for _ in 0..100 {
        let switched = connection.pragma_update(None, "journal_mode", "WAL");
        match switched {
            Err(error) if error.sqlite_error_code() == Some(ErrorCode::DatabaseBusy) => {
                thread::sleep(Duration::from_millis(20));
            }
            result => return Ok(result?),
        }
    }
    Err(StoreError::Busy)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn add_colour(transaction: &Transaction) -> rusqlite::Result<()> {
        transaction.execute_batch(
            "ALTER TABLE puzzles ADD COLUMN colour TEXT NOT NULL DEFAULT 'blue';
             UPDATE puzzles SET name = name || '!';",
        )
    }

    fn fail_halfway(transaction: &Transaction) -> rusqlite::Result<()> {
        transaction.execute_batch("DROP TABLE settings; SELECT * FROM nowhere;")
    }

    fn version_one() -> Connection {
        let mut connection = Connection::open_in_memory().unwrap();
        migrate(&mut connection, &[create_tables]).unwrap();
        connection
            .execute(
                "INSERT INTO puzzles VALUES ('p', 'Old', 1, 1, '', 'draft', '[]', 0, NULL)",
                [],
            )
            .unwrap();
        connection
    }

    #[test]
    fn a_migration_keeps_existing_rows_and_runs_once() {
        let mut connection = version_one();
        for _ in 0..2 {
            migrate(&mut connection, &[create_tables, add_colour]).unwrap();
            let row = connection
                .query_row("SELECT name, colour FROM puzzles", [], |row| {
                    Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
                })
                .unwrap();
            assert_eq!(row, ("Old!".into(), "blue".into()));
            assert_eq!(version(&connection, 2).unwrap(), 2);
        }
    }

    #[test]
    fn a_failed_migration_changes_nothing() {
        let mut connection = version_one();
        migrate(&mut connection, &[create_tables, add_colour, fail_halfway]).unwrap_err();
        assert_eq!(version(&connection, 1).unwrap(), 1);
        let name: String = connection
            .query_row("SELECT name FROM puzzles", [], |row| row.get(0))
            .unwrap();
        assert_eq!(name, "Old");
        connection.execute("DELETE FROM settings", []).unwrap();
    }

    #[test]
    fn a_newer_version_is_refused() {
        let mut connection = version_one();
        connection.pragma_update(None, "user_version", 9).unwrap();
        let refused = migrate(&mut connection, MIGRATIONS);
        assert!(matches!(refused, Err(StoreError::Newer)));
    }

    #[test]
    fn records_from_the_first_version_keep_their_moves_and_turns() {
        let mut connection = version_one();
        connection
            .execute_batch(
                "INSERT INTO photos VALUES ('p', 'image/png', 3, x'00');
                 INSERT INTO attempts VALUES ('a', 'p', 1, NULL, NULL, 7, '', x'', 0);",
            )
            .unwrap();
        migrate(&mut connection, MIGRATIONS).unwrap();
        let sql = "SELECT move_count, quarter_turns FROM attempts JOIN photos";
        let row = connection.query_row(sql, [], |row| {
            Ok((row.get::<_, u32>(0)?, row.get::<_, Option<u8>>(1)?))
        });
        assert_eq!(row.unwrap(), (7, Some(3)));
        connection
            .execute("UPDATE photos SET quarter_turns = NULL", [])
            .unwrap();
    }
}
