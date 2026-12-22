//! Showing a drive as a letter on this PC, through rclone's mount. Each drive's
//! letter is remembered, and it is mounted again whenever the engine starts.

use std::{
    collections::{HashMap, HashSet},
    path::Path,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::{
    accounts,
    db::{Account, Db},
    drive::Root,
    error::{Error, Result},
    platform,
    rclone::{client::Client, engine::Engine},
};

/// How much disk the files being written through a mounted drive may take.
const CACHE_LIMIT: &str = "2G";
const MAX_LABEL_LENGTH: usize = 32;

pub struct Mounts {
    db: Arc<Db>,
    engine: Engine,
    /// One mount or unmount at a time, so a letter cannot be claimed twice.
    turn: tokio::sync::Mutex<()>,
    /// Why a drive could not be mounted again, by account.
    failures: Mutex<HashMap<i64, String>>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    /// The helper that mounting needs is installed.
    available: bool,
    /// Letters a drive can be mounted on.
    free_letters: Vec<char>,
    drives: Vec<Mounted>,
}

/// A drive the user has asked to have mounted.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct Mounted {
    account_id: i64,
    letter: char,
    mounted: bool,
    error: Option<String>,
}

fn key(account_id: i64) -> String {
    format!("mount.{account_id}")
}

fn remembered_letter(db: &Db, account_id: i64) -> Result<Option<char>> {
    let value = db.setting(&key(account_id))?.unwrap_or_default();
    Ok(value.chars().next())
}

fn remembered(db: &Db) -> Result<Vec<(Account, char)>> {
    let mut found = Vec::new();
    for account in db.accounts()? {
        if let Some(letter) = remembered_letter(db, account.id)? {
            found.push((account, letter));
        }
    }
    Ok(found)
}

/// Whether a path is on one of the drives Binbo mounts.
pub fn holds(db: &Db, path: &Path) -> Result<bool> {
    let platform = platform::current();
    Ok(remembered(db)?
        .iter()
        .any(|(_, letter)| platform.is_on_drive(path, *letter)))
}

impl Mounts {
    pub fn new(db: Arc<Db>, engine: Engine) -> Self {
        Self {
            db,
            engine,
            turn: tokio::sync::Mutex::default(),
            failures: Mutex::default(),
        }
    }

    pub async fn status(&self) -> Result<Status> {
        let platform = platform::current();
        let mounted = match self.engine.client() {
            Ok(client) => mount_points(&client).await?,
            // Nothing stays mounted without the engine.
            Err(_) => HashSet::new(),
        };
        let remembered = remembered(&self.db)?;
        let free_letters = platform
            .free_drive_letters()
            .into_iter()
            .filter(|letter| remembered.iter().all(|(_, taken)| taken != letter))
            .collect();
        let failures = self.failures();
        let drives = remembered
            .into_iter()
            .map(|(account, letter)| Mounted {
                account_id: account.id,
                letter,
                mounted: mounted.contains(&platform.mount_point(letter)),
                error: failures.get(&account.id).cloned(),
            })
            .collect();
        Ok(Status {
            available: platform.can_mount(),
            free_letters,
            drives,
        })
    }

    pub async fn any_mounted(&self) -> Result<bool> {
        Ok(self
            .status()
            .await?
            .drives
            .iter()
            .any(|drive| drive.mounted))
    }

    pub async fn mount(&self, account_id: i64, letter: char) -> Result<()> {
        let _turn = self.turn.lock().await;
        let platform = platform::current();
        if !platform.can_mount() {
            return Err(Error::Invalid("Install WinFsp first.".into()));
        }
        let account = accounts::find(&self.db, account_id)?;
        let client = self.engine.client()?;
        let taken = remembered(&self.db)?
            .iter()
            .any(|(other, theirs)| other.id != account_id && *theirs == letter);
        if taken || !platform.free_drive_letters().contains(&letter) {
            return Err(Error::Invalid(format!("{letter}: is already in use.")));
        }
        attach(&client, &self.db, &account, letter).await?;
        self.db.set_setting(&key(account_id), &letter.to_string())?;
        self.failures().remove(&account_id);
        Ok(())
    }

    /// Unmounts the drive, if it is mounted, and stops mounting it at startup.
    pub async fn unmount(&self, account_id: i64) -> Result<()> {
        let _turn = self.turn.lock().await;
        let Some(letter) = remembered_letter(&self.db, account_id)? else {
            return Ok(());
        };
        if let Ok(client) = self.engine.client() {
            let point = platform::current().mount_point(letter);
            if mount_points(&client).await?.contains(&point) {
                let root = accounts::root(&self.db, account_id)?;
                expect_uploaded(&client, &root).await?;
                client
                    .call::<Value>("mount/unmount", json!({ "mountPoint": point }))
                    .await?;
            }
        }
        self.db.set_setting(&key(account_id), "")?;
        self.failures().remove(&account_id);
        Ok(())
    }

    /// Mounts every remembered drive that is not mounted.
    pub async fn restore(&self) -> Result<()> {
        let _turn = self.turn.lock().await;
        if !platform::current().can_mount() {
            return Ok(());
        }
        let client = self.engine.client()?;
        let mounted = mount_points(&client).await?;
        for (account, letter) in remembered(&self.db)? {
            let platform = platform::current();
            if mounted.contains(&platform.mount_point(letter)) {
                continue;
            }
            let result = if platform.free_drive_letters().contains(&letter) {
                attach(&client, &self.db, &account, letter).await
            } else {
                Err(Error::Invalid(format!(
                    "{letter}: is in use by something else."
                )))
            };
            match result {
                Ok(()) => {
                    self.failures().remove(&account.id);
                }
                Err(error) => {
                    log::warn!("could not mount drive {}: {error}", account.id);
                    self.failures().insert(account.id, error.to_string());
                }
            }
        }
        Ok(())
    }

    /// Whether the user asked to have the drive mounted.
    pub fn is_remembered(&self, account_id: i64) -> Result<bool> {
        Ok(remembered_letter(&self.db, account_id)?.is_some())
    }

    /// The letter of a drive, if the user mounted it.
    pub fn letter(&self, account_id: i64) -> Result<char> {
        remembered_letter(&self.db, account_id)?
            .ok_or_else(|| Error::Invalid("That drive is not mounted.".into()))
    }

    fn failures(&self) -> MutexGuard<'_, HashMap<i64, String>> {
        self.failures.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// The drive as rclone mounts it. Google Docs have no file to show, and what is
/// deleted goes to the trash of the drive.
fn mounted_fs(root: &Root) -> String {
    root.sync_fs("", true)
}

async fn attach(client: &Client, db: &Db, account: &Account, letter: char) -> Result<()> {
    let root = accounts::root(db, account.id)?;
    if !root.supports_mounting() {
        return Err(Error::Invalid(
            "A combined drive made of pCloud drives alone cannot be mounted.".into(),
        ));
    }
    let platform = platform::current();
    let label: String = platform
        .local_file_name(&account.display_name)
        .chars()
        .take(MAX_LABEL_LENGTH)
        .collect();
    client
        .call::<Value>(
            "mount/mount",
            json!({
                "fs": mounted_fs(&root),
                "mountPoint": platform.mount_point(letter),
                // Programs expect to write anywhere in a file, which needs a local copy.
                "vfsOpt": { "CacheMode": "writes", "CacheMaxSize": CACHE_LIMIT },
                "mountOpt": { "VolumeName": label },
            }),
        )
        .await?;
    Ok(())
}

async fn mount_points(client: &Client) -> Result<HashSet<String>> {
    #[derive(Deserialize)]
    #[serde(rename_all = "PascalCase")]
    struct Point {
        mount_point: String,
    }
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Reply {
        mount_points: Option<Vec<Point>>,
    }
    let reply: Reply = client.call("mount/listmounts", json!({})).await?;
    Ok(reply
        .mount_points
        .unwrap_or_default()
        .into_iter()
        .map(|point| point.mount_point)
        .collect())
}

/// Files saved to a mounted drive are uploaded a little later.
async fn expect_uploaded(client: &Client, root: &Root) -> Result<()> {
    let stats: Value = client
        .call("vfs/stats", json!({ "fs": mounted_fs(root) }))
        .await?;
    let cache = &stats["diskCache"];
    let waiting = ["uploadsInProgress", "uploadsQueued"]
        .iter()
        .filter_map(|count| cache[*count].as_u64())
        .sum::<u64>();
    if waiting > 0 {
        return Err(Error::Invalid(format!(
            "Files are still uploading to this drive: {waiting}. Try again in a moment."
        )));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remembers_letters_and_guards_their_drives() {
        let folder = tempfile::tempdir().unwrap();
        let db = Db::open(&folder.path().join("binbo.db")).unwrap();
        let account = db
            .insert_account("Personal", "gd_a", crate::provider::Provider::Google)
            .unwrap();
        assert!(remembered(&db).unwrap().is_empty());

        db.set_setting(&key(account.id), "Q").unwrap();
        assert_eq!(remembered_letter(&db, account.id).unwrap(), Some('Q'));
        assert!(holds(&db, Path::new(r"q:\work")).unwrap());
        assert!(!holds(&db, Path::new(r"D:\work")).unwrap());

        db.set_setting(&key(account.id), "").unwrap();
        assert!(remembered(&db).unwrap().is_empty());
    }
}
