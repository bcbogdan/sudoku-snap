//! How core values are written in columns. Reading never trusts what it finds.

use rusqlite::{
    Connection, OptionalExtension, Row,
    types::{FromSql, ValueRef},
};
use serde_json::{Map, Value};
use sudoku_core::{
    board::{Board, CellIndex, Digit, NoteSet},
    record::{MoveKind, MoveRecord, PositionRecord},
    time::MAX_SAFE_INTEGER,
};

use crate::{Result, StoreError};

const CELLS: usize = 81;

/// Core numbers stop at JavaScript's largest exact integer, well inside SQLite's range.
pub fn integer(value: u64) -> Result<i64> {
    i64::try_from(value)
        .ok()
        .filter(|_| value <= MAX_SAFE_INTEGER)
        .ok_or(StoreError::Rules(sudoku_core::error::Error::InvalidTime))
}

pub fn optional_integer(value: Option<u64>) -> Result<Option<i64>> {
    value.map(integer).transpose()
}

/// Reads one row whose contents may be damaged: `what` names it in the error.
pub struct Reader<'a> {
    pub row: &'a Row<'a>,
    pub what: &'static str,
}

impl Reader<'_> {
    pub fn damaged(&self) -> StoreError {
        StoreError::Damaged(self.what)
    }

    pub fn get<T: FromSql>(&self, column: &str) -> Result<T> {
        self.row.get(column).map_err(|_| self.damaged())
    }

    pub fn number(&self, column: &str) -> Result<u64> {
        self.optional_number(column)?.ok_or(self.damaged())
    }

    pub fn optional_number(&self, column: &str) -> Result<Option<u64>> {
        self.get::<Option<i64>>(column)?
            .map(|value| u64::try_from(value).map_err(|_| self.damaged()))
            .transpose()
    }

    pub fn board(&self, column: &str) -> Result<Board> {
        Board::parse(&self.get::<String>(column)?).map_err(|_| self.damaged())
    }

    pub fn position(&self) -> Result<PositionRecord> {
        Ok(PositionRecord {
            board: self.board("board")?,
            notes: read_notes(&self.get::<Vec<u8>>("notes")?).ok_or(self.damaged())?,
            mistakes: self.number("mistakes")?,
        })
    }

    pub fn played_move(&self) -> Result<MoveRecord> {
        let cell = usize::try_from(self.number("cell")?).map_err(|_| self.damaged())?;
        let value = u8::try_from(self.number("value")?).map_err(|_| self.damaged())?;
        let undo_of = self.optional_number("undo_of")?.map(usize::try_from);
        Ok(MoveRecord {
            cell: CellIndex::new(cell).map_err(|_| self.damaged())?,
            kind: read_kind(&self.get::<String>("kind")?).ok_or(self.damaged())?,
            undo_of: undo_of.transpose().map_err(|_| self.damaged())?,
            value: Digit::new(value).map_err(|_| self.damaged())?,
            at: self.number("at")?,
            elapsed_ms: self.number("elapsed_ms")?,
            position: self.position()?,
        })
    }
}

/// Whatever is left of rows that no app can read, as text for a backup.
pub fn dump(connection: &Connection, sql: &str, id: &str) -> Result<Value> {
    let mut statement = connection.prepare_cached(sql)?;
    let columns: Vec<String> = statement.column_names().map(Into::into).collect();
    let rows = statement.query_map([id], |row| {
        let mut fields = Map::new();
        for (index, column) in columns.iter().enumerate() {
            let value = match row.get_ref(index)? {
                ValueRef::Null => Value::Null,
                ValueRef::Integer(number) => number.into(),
                ValueRef::Real(number) => number.into(),
                ValueRef::Text(text) => String::from_utf8_lossy(text).into(),
                ValueRef::Blob(bytes) => {
                    let hex = bytes.iter().map(|byte| format!("{byte:02x}"));
                    hex.collect::<String>().into()
                }
            };
            fields.insert(column.clone(), value);
        }
        Ok(Value::Object(fields))
    })?;
    Ok(Value::Array(rows.collect::<rusqlite::Result<_>>()?))
}

/// Runs a query for at most one row and reads it.
pub fn find<T>(
    connection: &Connection,
    sql: &str,
    id: &str,
    what: &'static str,
    read: impl FnOnce(&Reader) -> Result<T>,
) -> Result<Option<T>> {
    connection
        .prepare_cached(sql)?
        .query_row([id], |row| Ok(read(&Reader { row, what })))
        .optional()?
        .transpose()
}

pub fn kind(kind: MoveKind) -> &'static str {
    match kind {
        MoveKind::Entry => "entry",
        MoveKind::Note => "note",
        MoveKind::Undo => "undo",
    }
}

fn read_kind(kind: &str) -> Option<MoveKind> {
    [MoveKind::Entry, MoveKind::Note, MoveKind::Undo]
        .into_iter()
        .find(|&known| self::kind(known) == kind)
}

/// Two bytes a cell, bit zero for a note of 1.
pub fn notes(notes: &[NoteSet]) -> Vec<u8> {
    notes
        .iter()
        .flat_map(|cell| cell.bits().to_le_bytes())
        .collect()
}

fn read_notes(bytes: &[u8]) -> Option<Vec<NoteSet>> {
    let (cells, rest) = bytes.as_chunks::<2>();
    if cells.len() != CELLS || !rest.is_empty() {
        return None;
    }
    cells
        .iter()
        .map(|&cell| NoteSet::from_bits(u16::from_le_bytes(cell)).ok())
        .collect()
}
