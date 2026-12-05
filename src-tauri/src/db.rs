use std::{
    path::Path,
    sync::{Mutex, MutexGuard, PoisonError},
};

use rusqlite::{params, Connection, OptionalExtension, Row};
use serde::Serialize;

use crate::error::Result;

const COLOR_SLOTS: i64 = 4;

/// Applied in order. `user_version` records how many have run.
const MIGRATIONS: &[&str] = &[
    "
    CREATE TABLE accounts (
        id                 INTEGER PRIMARY KEY AUTOINCREMENT,
        display_name       TEXT NOT NULL UNIQUE COLLATE NOCASE,
        rclone_remote_name TEXT NOT NULL UNIQUE,
        provider           TEXT NOT NULL,
        color_slot         INTEGER NOT NULL CHECK (color_slot BETWEEN 0 AND 3),
        created_at         TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now'))
    );
    CREATE TABLE settings (
        key   TEXT PRIMARY KEY,
        value TEXT NOT NULL
    );
    ",
    "
    CREATE TABLE folder_pairs (
        id          INTEGER PRIMARY KEY AUTOINCREMENT,
        account_id  INTEGER NOT NULL REFERENCES accounts (id) ON DELETE CASCADE,
        local_path  TEXT NOT NULL,
        remote_path TEXT NOT NULL,
        mode        TEXT NOT NULL CHECK (mode IN ('one_way_up', 'one_way_down', 'two_way')),
        skip_gdocs  INTEGER NOT NULL DEFAULT 1,
        schedule    TEXT NOT NULL DEFAULT 'manual'
                    CHECK (schedule IN ('manual', 'hourly', 'daily')),
        enabled     INTEGER NOT NULL DEFAULT 1,
        reviewed_at TEXT,
        last_run_at TEXT,
        last_status TEXT
    );
    CREATE TABLE sync_jobs (
        id            INTEGER PRIMARY KEY AUTOINCREMENT,
        pair_id       INTEGER NOT NULL REFERENCES folder_pairs (id) ON DELETE CASCADE,
        started_at    TEXT NOT NULL,
        finished_at   TEXT,
        status        TEXT NOT NULL,
        files_added   INTEGER NOT NULL DEFAULT 0,
        files_updated INTEGER NOT NULL DEFAULT 0,
        files_trashed INTEGER NOT NULL DEFAULT 0,
        bytes         INTEGER NOT NULL DEFAULT 0,
        error_summary TEXT
    );
    CREATE INDEX sync_jobs_by_pair ON sync_jobs (pair_id, id);
    ",
    "ALTER TABLE accounts ADD COLUMN email TEXT;",
];

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Account {
    pub id: i64,
    pub display_name: String,
    pub rclone_remote_name: String,
    pub provider: String,
    pub color_slot: i64,
    pub created_at: String,
    /// The Google account signed in to, once Google has said.
    pub email: Option<String>,
}

const ACCOUNT_COLUMNS: &str =
    "id, display_name, rclone_remote_name, provider, color_slot, created_at, email";

impl Account {
    fn from_row(row: &Row) -> rusqlite::Result<Self> {
        Ok(Self {
            id: row.get(0)?,
            display_name: row.get(1)?,
            rclone_remote_name: row.get(2)?,
            provider: row.get(3)?,
            color_slot: row.get(4)?,
            created_at: row.get(5)?,
            email: row.get(6)?,
        })
    }
}

pub struct Db(Mutex<Connection>);

impl Db {
    pub fn open(path: &Path) -> Result<Self> {
        Self::from_connection(Connection::open(path)?)
    }

    fn from_connection(mut connection: Connection) -> Result<Self> {
        connection.pragma_update(None, "journal_mode", "WAL")?;
        connection.pragma_update(None, "foreign_keys", true)?;
        migrate(&mut connection)?;
        Ok(Self(Mutex::new(connection)))
    }

    pub(crate) fn lock(&self) -> MutexGuard<'_, Connection> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn accounts(&self) -> Result<Vec<Account>> {
        let connection = self.lock();
        let mut statement = connection.prepare(&format!(
            "SELECT {ACCOUNT_COLUMNS} FROM accounts ORDER BY id"
        ))?;
        let accounts = statement
            .query_map([], Account::from_row)?
            .collect::<rusqlite::Result<_>>()?;
        Ok(accounts)
    }

    pub fn account(&self, id: i64) -> Result<Option<Account>> {
        Ok(self
            .lock()
            .query_row(
                &format!("SELECT {ACCOUNT_COLUMNS} FROM accounts WHERE id = ?1"),
                [id],
                Account::from_row,
            )
            .optional()?)
    }

    /// `except` skips the account being renamed, so it can change only its letter case.
    pub fn account_name_taken(&self, name: &str, except: Option<i64>) -> Result<bool> {
        Ok(self.lock().query_row(
            "SELECT EXISTS (SELECT 1 FROM accounts WHERE display_name = ?1 AND id IS NOT ?2)",
            params![name, except],
            |row| row.get(0),
        )?)
    }

    pub fn rename_account(&self, id: i64, name: &str) -> Result<()> {
        self.lock().execute(
            "UPDATE accounts SET display_name = ?2 WHERE id = ?1",
            params![id, name],
        )?;
        Ok(())
    }

    pub fn set_account_email(&self, id: i64, email: Option<&str>) -> Result<()> {
        self.lock().execute(
            "UPDATE accounts SET email = ?2 WHERE id = ?1",
            params![id, email],
        )?;
        Ok(())
    }

    pub fn delete_account(&self, id: i64) -> Result<()> {
        self.lock()
            .execute("DELETE FROM accounts WHERE id = ?1", [id])?;
        Ok(())
    }

    pub fn insert_account(&self, name: &str, remote: &str, provider: &str) -> Result<Account> {
        let account = self.lock().query_row(
            &format!(
                "INSERT INTO accounts (display_name, rclone_remote_name, provider, color_slot)
                 VALUES (?1, ?2, ?3, coalesce(
                     (SELECT (color_slot + 1) % ?4 FROM accounts ORDER BY id DESC LIMIT 1), 0))
                 RETURNING {ACCOUNT_COLUMNS}"
            ),
            params![name, remote, provider, COLOR_SLOTS],
            Account::from_row,
        )?;
        Ok(account)
    }

    pub fn setting(&self, key: &str) -> Result<Option<String>> {
        Ok(self
            .lock()
            .query_row("SELECT value FROM settings WHERE key = ?1", [key], |row| {
                row.get(0)
            })
            .optional()?)
    }

    pub fn set_setting(&self, key: &str, value: &str) -> Result<()> {
        self.lock().execute(
            "INSERT INTO settings (key, value) VALUES (?1, ?2)
             ON CONFLICT (key) DO UPDATE SET value = excluded.value",
            [key, value],
        )?;
        Ok(())
    }
}

fn migrate(connection: &mut Connection) -> Result<()> {
    let applied: usize = connection.query_row("PRAGMA user_version", [], |row| {
        row.get::<_, i64>(0).map(|version| version as usize)
    })?;
    for (index, sql) in MIGRATIONS.iter().enumerate().skip(applied) {
        let transaction = connection.transaction()?;
        transaction.execute_batch(sql)?;
        transaction.pragma_update(None, "user_version", index as i64 + 1)?;
        transaction.commit()?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn db() -> Db {
        Db::from_connection(Connection::open_in_memory().unwrap()).unwrap()
    }

    #[test]
    fn color_slots_cycle_in_account_order() {
        let db = db();
        let slots: Vec<i64> = (0..6)
            .map(|n| {
                db.insert_account(&format!("Drive {n}"), &format!("gd_{n}"), "gdrive")
                    .unwrap()
                    .color_slot
            })
            .collect();
        assert_eq!(slots, [0, 1, 2, 3, 0, 1]);
    }

    #[test]
    fn account_names_are_unique_ignoring_case() {
        let db = db();
        db.insert_account("Personal", "gd_a", "gdrive").unwrap();
        assert!(db.account_name_taken("personal", None).unwrap());
        assert!(db.insert_account("PERSONAL", "gd_b", "gdrive").is_err());
    }

    #[test]
    fn an_account_can_be_renamed_and_removed() {
        let db = db();
        let account = db.insert_account("Personal", "gd_a", "gdrive").unwrap();
        assert!(!db.account_name_taken("PERSONAL", Some(account.id)).unwrap());
        db.rename_account(account.id, "PERSONAL").unwrap();
        assert_eq!(
            db.account(account.id).unwrap().unwrap().display_name,
            "PERSONAL"
        );
        db.delete_account(account.id).unwrap();
        assert!(db.accounts().unwrap().is_empty());
    }

    #[test]
    fn the_google_address_is_kept_and_forgotten() {
        let db = db();
        let account = db.insert_account("Personal", "gd_a", "gdrive").unwrap();
        assert_eq!(account.email, None);
        let email = || db.account(account.id).unwrap().unwrap().email;
        db.set_account_email(account.id, Some("me@example.com"))
            .unwrap();
        assert_eq!(email().as_deref(), Some("me@example.com"));
        db.set_account_email(account.id, None).unwrap();
        assert_eq!(email(), None);
    }

    #[test]
    fn settings_are_overwritten() {
        let db = db();
        db.set_setting("client_id", "one").unwrap();
        db.set_setting("client_id", "two").unwrap();
        assert_eq!(db.setting("client_id").unwrap().as_deref(), Some("two"));
    }
}
