use rusqlite::params;

use crate::{Result, Store, rows::find};

impl Store {
    pub fn setting(&self, name: &str) -> Result<Option<String>> {
        let sql = "SELECT value FROM settings WHERE name = ?";
        find(&self.connection, sql, name, "setting", |row| {
            row.get("value")
        })
    }

    pub fn save_setting(&self, name: &str, value: &str) -> Result<()> {
        self.connection.execute(
            "INSERT OR REPLACE INTO settings (name, value) VALUES (?, ?)",
            params![name, value],
        )?;
        Ok(())
    }
}
