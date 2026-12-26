use std::{
    path::Path,
    sync::{Mutex, MutexGuard, PoisonError},
};

use rusqlite::{params, types::Type, Connection, OptionalExtension, Row};
use serde::Serialize;

use crate::{error::Result, provider::Provider};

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
    // A drive belongs to one combined drive at most.
    "
    CREATE TABLE combined_members (
        member_id   INTEGER PRIMARY KEY REFERENCES accounts (id) ON DELETE CASCADE,
        combined_id INTEGER NOT NULL REFERENCES accounts (id) ON DELETE CASCADE
    );
    ",
];

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Account {
    pub id: i64,
    pub display_name: String,
    pub rclone_remote_name: String,
    pub provider: Provider,
    pub color_slot: i64,
    pub created_at: String,
    /// The address signed in with, once the service has said.
    pub email: Option<String>,
    /// The drives a combined drive is made of. Empty for any other.
    pub members: Vec<i64>,
}

const ACCOUNT_COLUMNS: &str =
    "id, display_name, rclone_remote_name, provider, color_slot, created_at, email, \
     (SELECT group_concat(member_id) FROM combined_members WHERE combined_id = accounts.id)";

impl Account {
    fn from_row(row: &Row) -> rusqlite::Result<Self> {
        let provider: String = row.get(3)?;
        let members: Option<String> = row.get(7)?;
        let mut members: Vec<i64> = members
            .iter()
            .flat_map(|ids| ids.split(','))
            .filter_map(|id| id.parse().ok())
            .collect();
        members.sort_unstable();
        let provider = Provider::from_key(&provider).map_err(|error| {
            rusqlite::Error::FromSqlConversionFailure(3, Type::Text, Box::new(error))
        })?;
        Ok(Self {
            id: row.get(0)?,
            display_name: row.get(1)?,
            rclone_remote_name: row.get(2)?,
            provider,
            color_slot: own_color(provider).unwrap_or(row.get(4)?),
            created_at: row.get(5)?,
            email: row.get(6)?,
            members,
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

    /// Takes over what another device knows a drive by. Services with a colour of their
    /// own keep it.
    pub fn set_details(&self, id: i64, name: &str, color: i64, email: Option<&str>) -> Result<()> {
        let color = (0..COLOR_SLOTS).contains(&color).then_some(color);
        self.lock().execute(
            "UPDATE accounts SET display_name = ?2, color_slot = coalesce(?3, color_slot),
             email = ?4 WHERE id = ?1",
            params![id, name, color, email],
        )?;
        Ok(())
    }

    pub fn delete_account(&self, id: i64) -> Result<()> {
        self.lock()
            .execute("DELETE FROM accounts WHERE id = ?1", [id])?;
        Ok(())
    }

    pub fn insert_account(&self, name: &str, remote: &str, provider: Provider) -> Result<Account> {
        Ok(insert_account(&self.lock(), name, remote, provider)?)
    }

    /// Records a drive made of others, or nothing at all if any step fails.
    pub fn insert_combined(&self, name: &str, remote: &str, members: &[i64]) -> Result<Account> {
        let mut connection = self.lock();
        let transaction = connection.transaction()?;
        let mut account = insert_account(&transaction, name, remote, Provider::Combined)?;
        insert_members(&transaction, account.id, members)?;
        transaction.commit()?;
        account.members = members.to_vec();
        account.members.sort_unstable();
        Ok(account)
    }

    pub fn set_members(&self, id: i64, members: &[i64]) -> Result<()> {
        let mut connection = self.lock();
        let transaction = connection.transaction()?;
        transaction.execute("DELETE FROM combined_members WHERE combined_id = ?1", [id])?;
        insert_members(&transaction, id, members)?;
        transaction.commit()?;
        Ok(())
    }

    /// The combined drive an account is part of.
    pub fn combined_with(&self, id: i64) -> Result<Option<i64>> {
        Ok(self
            .lock()
            .query_row(
                "SELECT combined_id FROM combined_members WHERE member_id = ?1",
                [id],
                |row| row.get(0),
            )
            .optional()?)
    }

    pub fn setting(&self, key: &str) -> Result<Option<String>> {
        Ok(self
            .lock()
            .query_row("SELECT value FROM settings WHERE key = ?1", [key], |row| {
                row.get(0)
            })
            .optional()?)
    }

    /// How long ago a date like 2026-12-09 was. None when it is not a date.
    pub fn days_since(&self, date: &str) -> Result<Option<f64>> {
        Ok(self
            .lock()
            .query_row("SELECT julianday('now') - julianday(?1)", [date], |row| {
                row.get(0)
            })?)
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

fn insert_account(
    connection: &Connection,
    name: &str,
    remote: &str,
    provider: Provider,
) -> rusqlite::Result<Account> {
    connection.query_row(
        &format!(
            "INSERT INTO accounts (display_name, rclone_remote_name, provider, color_slot)
             VALUES (?1, ?2, ?3, coalesce(
                 (SELECT (color_slot + 1) % ?4 FROM accounts
                     WHERE provider NOT IN ('mega', 'koofr', 'backblaze') ORDER BY id DESC LIMIT 1), 0))
             RETURNING {ACCOUNT_COLUMNS}"
        ),
        params![name, remote, provider.key(), COLOR_SLOTS],
        Account::from_row,
    )
}

fn insert_members(connection: &Connection, id: i64, members: &[i64]) -> rusqlite::Result<()> {
    for member in members {
        connection.execute(
            "INSERT INTO combined_members (member_id, combined_id) VALUES (?1, ?2)",
            [*member, id],
        )?;
    }
    Ok(())
}

/// Services with a colour of their own, after the ones the others take turns with.
fn own_color(provider: Provider) -> Option<i64> {
    match provider {
        Provider::Mega => Some(COLOR_SLOTS),
        Provider::Koofr => Some(COLOR_SLOTS + 1),
        Provider::Backblaze => Some(COLOR_SLOTS + 2),
        _ => None,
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
                db.insert_account(&format!("Drive {n}"), &format!("gd_{n}"), Provider::Google)
                    .unwrap()
                    .color_slot
            })
            .collect();
        assert_eq!(slots, [0, 1, 2, 3, 0, 1]);
    }

    #[test]
    fn account_names_are_unique_ignoring_case() {
        let db = db();
        db.insert_account("Personal", "gd_a", Provider::Google)
            .unwrap();
        assert!(db.account_name_taken("personal", None).unwrap());
        assert!(db
            .insert_account("PERSONAL", "gd_b", Provider::Google)
            .is_err());
    }

    #[test]
    fn an_account_can_be_renamed_and_removed() {
        let db = db();
        let account = db
            .insert_account("Personal", "gd_a", Provider::Google)
            .unwrap();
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
        let account = db
            .insert_account("Personal", "gd_a", Provider::Google)
            .unwrap();
        assert_eq!(account.email, None);
        let email = || db.account(account.id).unwrap().unwrap().email;
        db.set_account_email(account.id, Some("me@example.com"))
            .unwrap();
        assert_eq!(email().as_deref(), Some("me@example.com"));
        db.set_account_email(account.id, None).unwrap();
        assert_eq!(email(), None);
    }

    #[test]
    fn a_drive_belongs_to_one_combined_drive() {
        let db = db();
        let ids: Vec<i64> = (0..3)
            .map(|n| {
                db.insert_account(&format!("Drive {n}"), &format!("r_{n}"), Provider::Mega)
                    .unwrap()
                    .id
            })
            .collect();
        let all = db
            .insert_combined("All", "cb_1", &[ids[1], ids[0]])
            .unwrap();
        assert_eq!(all.members, [ids[0], ids[1]]);
        assert_eq!(
            db.account(all.id).unwrap().unwrap().members,
            [ids[0], ids[1]]
        );
        assert_eq!(db.combined_with(ids[0]).unwrap(), Some(all.id));
        assert_eq!(db.combined_with(ids[2]).unwrap(), None);

        // Nothing is left behind when a member is already taken.
        assert!(db
            .insert_combined("Second", "cb_2", &[ids[2], ids[0]])
            .is_err());
        assert_eq!(db.accounts().unwrap().len(), 4);
        assert_eq!(db.combined_with(ids[2]).unwrap(), None);

        db.set_members(all.id, &[ids[1], ids[2]]).unwrap();
        assert_eq!(db.combined_with(ids[0]).unwrap(), None);
        db.delete_account(all.id).unwrap();
        assert_eq!(db.accounts().unwrap().len(), 3);
        assert_eq!(db.combined_with(ids[1]).unwrap(), None);
    }

    #[test]
    fn settings_are_overwritten() {
        let db = db();
        db.set_setting("client_id", "one").unwrap();
        db.set_setting("client_id", "two").unwrap();
        assert_eq!(db.setting("client_id").unwrap().as_deref(), Some("two"));
    }
}
