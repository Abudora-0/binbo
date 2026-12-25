//! What the user can change in Settings, kept as key/value pairs.

use serde::{de::DeserializeOwned, Deserialize, Serialize};
use serde_json::Value;

use crate::{
    db::Db,
    error::{Error, Result},
};

const UPLOAD_LIMITS: [u64; 4] = [0, 1, 5, 10];
const REMOVAL_LIMITS: [u64; 3] = [10, 20, 30];
const DAY: u64 = 24 * 60;
const TRANSFERS: std::ops::RangeInclusive<u64> = 1..=16;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ThemeChoice {
    #[default]
    System,
    Light,
    Dark,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Preferences {
    pub theme: ThemeChoice,
    pub start_with_windows: bool,
    pub keep_in_tray: bool,
    pub close_to_tray: bool,
    pub notify_on_review: bool,
    pub max_transfers: u64,
    /// In MB per second, 0 for no limit.
    pub upload_limit_mb: u64,
    /// The share of a pair's files that may be removed before typing is required.
    pub mass_delete_limit_pct: u64,
    /// The first-run guide has been seen.
    pub welcomed: bool,
    /// Install updates without asking.
    pub auto_update: bool,
    /// Sync now starts by itself when nothing is removed, without showing the changes.
    pub sync_without_asking: bool,
    /// Windows opens Binbo once a day to sync, after which it closes again.
    pub daily_run: bool,
    /// When that is, in minutes after midnight.
    pub daily_run_at: u64,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            theme: ThemeChoice::System,
            start_with_windows: false,
            keep_in_tray: true,
            close_to_tray: true,
            notify_on_review: false,
            max_transfers: 8,
            upload_limit_mb: 0,
            mass_delete_limit_pct: 20,
            welcomed: false,
            auto_update: false,
            sync_without_asking: false,
            daily_run: false,
            daily_run_at: 9 * 60,
        }
    }
}

impl Preferences {
    /// Anything missing or unreadable falls back to its default.
    pub fn load(db: &Db) -> Result<Self> {
        let defaults = Self::default();
        let mut preferences = Self {
            theme: read(db, "theme", defaults.theme, Value::String)?,
            start_with_windows: read(db, "startup", defaults.start_with_windows, parsed)?,
            keep_in_tray: read(db, "tray", defaults.keep_in_tray, parsed)?,
            close_to_tray: read(db, "close_to_tray", defaults.close_to_tray, parsed)?,
            notify_on_review: read(db, "notify_on_review", defaults.notify_on_review, parsed)?,
            max_transfers: read(db, "max_transfers", defaults.max_transfers, parsed)?,
            upload_limit_mb: read(db, "speed_limit", defaults.upload_limit_mb, parsed)?,
            mass_delete_limit_pct: read(
                db,
                "mass_delete_limit_pct",
                defaults.mass_delete_limit_pct,
                parsed,
            )?,
            welcomed: read(db, "welcomed", defaults.welcomed, parsed)?,
            auto_update: read(db, "auto_update", defaults.auto_update, parsed)?,
            sync_without_asking: read(
                db,
                "sync_without_asking",
                defaults.sync_without_asking,
                parsed,
            )?,
            daily_run: read(db, "daily_run", defaults.daily_run, parsed)?,
            daily_run_at: read(db, "daily_run_at", defaults.daily_run_at, parsed)?,
        };
        if !TRANSFERS.contains(&preferences.max_transfers) {
            preferences.max_transfers = defaults.max_transfers;
        }
        if !UPLOAD_LIMITS.contains(&preferences.upload_limit_mb) {
            preferences.upload_limit_mb = defaults.upload_limit_mb;
        }
        if !REMOVAL_LIMITS.contains(&preferences.mass_delete_limit_pct) {
            preferences.mass_delete_limit_pct = defaults.mass_delete_limit_pct;
        }
        if preferences.daily_run_at >= DAY {
            preferences.daily_run_at = defaults.daily_run_at;
        }
        Ok(preferences)
    }

    pub fn save(&self, db: &Db) -> Result<()> {
        if !TRANSFERS.contains(&self.max_transfers)
            || !UPLOAD_LIMITS.contains(&self.upload_limit_mb)
            || !REMOVAL_LIMITS.contains(&self.mass_delete_limit_pct)
            || self.daily_run_at >= DAY
        {
            return Err(Error::Invalid("That setting is out of range.".into()));
        }
        let theme = match self.theme {
            ThemeChoice::System => "system",
            ThemeChoice::Light => "light",
            ThemeChoice::Dark => "dark",
        };
        for (key, value) in [
            ("theme", theme.to_owned()),
            ("startup", self.start_with_windows.to_string()),
            ("tray", self.keep_in_tray.to_string()),
            ("close_to_tray", self.close_to_tray.to_string()),
            ("notify_on_review", self.notify_on_review.to_string()),
            ("max_transfers", self.max_transfers.to_string()),
            ("speed_limit", self.upload_limit_mb.to_string()),
            (
                "mass_delete_limit_pct",
                self.mass_delete_limit_pct.to_string(),
            ),
            ("welcomed", self.welcomed.to_string()),
            ("auto_update", self.auto_update.to_string()),
            ("sync_without_asking", self.sync_without_asking.to_string()),
            ("daily_run", self.daily_run.to_string()),
            ("daily_run_at", self.daily_run_at.to_string()),
        ] {
            db.set_setting(key, &value)?;
        }
        Ok(())
    }
}

/// Numbers and switches are stored as their JSON text.
fn parsed(text: String) -> Value {
    serde_json::from_str(&text).unwrap_or(Value::Null)
}

fn read<T: DeserializeOwned>(
    db: &Db,
    key: &str,
    default: T,
    value: impl FnOnce(String) -> Value,
) -> Result<T> {
    Ok(db
        .setting(key)?
        .and_then(|text| serde_json::from_value(value(text)).ok())
        .unwrap_or(default))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn db() -> (tempfile::TempDir, Db) {
        let folder = tempfile::tempdir().unwrap();
        let db = Db::open(&folder.path().join("binbo.db")).unwrap();
        (folder, db)
    }

    #[test]
    fn keeps_what_was_saved() {
        let (_folder, db) = db();
        assert_eq!(Preferences::load(&db).unwrap(), Preferences::default());

        let chosen = Preferences {
            theme: ThemeChoice::Dark,
            start_with_windows: true,
            keep_in_tray: false,
            close_to_tray: false,
            notify_on_review: true,
            max_transfers: 16,
            upload_limit_mb: 5,
            mass_delete_limit_pct: 30,
            welcomed: true,
            auto_update: true,
            sync_without_asking: true,
            daily_run: true,
            daily_run_at: 7 * 60 + 30,
        };
        chosen.save(&db).unwrap();
        assert_eq!(Preferences::load(&db).unwrap(), chosen);
    }

    #[test]
    fn refuses_and_ignores_values_out_of_range() {
        let (_folder, db) = db();
        let wild = Preferences {
            mass_delete_limit_pct: 100,
            ..Preferences::default()
        };
        assert!(wild.save(&db).is_err());

        db.set_setting("mass_delete_limit_pct", "100").unwrap();
        db.set_setting("max_transfers", "many").unwrap();
        assert_eq!(Preferences::load(&db).unwrap(), Preferences::default());
    }
}
