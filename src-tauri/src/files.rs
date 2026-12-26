//! Managing the files on drives, the same on the PC and on the phone.

use std::{
    path::PathBuf,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
};

use tauri::State;

use crate::{
    accounts,
    combined::{self, Downloads, Listing, Member, Uploads},
    db::{Account, Db},
    drive::{self, IdChange, Item, Part, Progress, Root, Storage, TextPreview, Transfer},
    error::Result,
    rclone::{
        client::Client,
        engine::{Engine, Status},
    },
    trash::{self, Trash},
};

pub struct Files {
    pub db: Arc<Db>,
    pub engine: Engine,
    /// Uploads and downloads that may still be running.
    transfers: Mutex<Vec<u64>>,
    uploads: Uploads,
    downloads: Downloads,
}

impl Files {
    pub fn new(db: Arc<Db>, engine: Engine) -> Self {
        Self {
            db,
            engine,
            transfers: Mutex::new(Vec::new()),
            uploads: Uploads::default(),
            downloads: Downloads::default(),
        }
    }

    fn transfers(&self) -> MutexGuard<'_, Vec<u64>> {
        self.transfers
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    fn track(&self, transfer: Transfer) -> Transfer {
        self.transfers().push(transfer.job);
        transfer
    }

    /// Whether an upload or download is still under way.
    pub async fn transferring(&self) -> bool {
        let Ok(client) = self.engine.client() else {
            return false;
        };
        let jobs = self.transfers().clone();
        for job in jobs {
            // rclone forgets a job some time after it ends, which also means it is over.
            match client.job_status(job).await {
                Ok(status) if !status.finished => return true,
                _ => self.transfers().retain(|other| *other != job),
            }
        }
        false
    }

    /// The engine connection and rclone filesystems for one account.
    pub fn drive(&self, account_id: i64) -> Result<(Client, Root)> {
        let root = accounts::root(&self.db, account_id)?;
        Ok((self.engine.client()?, root))
    }

    /// The engine connection and the drives that hold an account's files.
    fn members(&self, account_id: i64) -> Result<(Client, Vec<Member>)> {
        let members = accounts::members(&self.db, account_id)?;
        Ok((self.engine.client()?, members))
    }

    /// Makes through Google the changes that rclone could not make by path.
    async fn finish(&self, changes: Vec<(i64, IdChange)>) -> Result<()> {
        self.uploads.look_again().await;
        for (account_id, IdChange { file, change }) in changes {
            let client = self.engine.client()?;
            accounts::change_file(&self.db, &client, account_id, &file, &change).await?;
        }
        Ok(())
    }

    /// Part of one file, picked by its path, or by its Google id when the name is shared.
    pub async fn read(
        &self,
        account_id: i64,
        path: &str,
        file: Option<&str>,
        start: u64,
        limit: u64,
    ) -> Result<Part> {
        match file {
            Some(file) => {
                let client = self.engine.client()?;
                accounts::read_file(&self.db, &client, account_id, file, start, limit).await
            }
            None => {
                let (client, root) = self.drive(account_id)?;
                drive::read(&client, &root, path, start, limit).await
            }
        }
    }
}

#[tauri::command]
pub fn engine_status(files: State<'_, Files>) -> Status {
    files.engine.status()
}

#[tauri::command]
pub async fn restart_engine(files: State<'_, Files>) -> Result<()> {
    files.engine.restart().await;
    Ok(())
}

#[tauri::command]
pub fn list_accounts(files: State<'_, Files>) -> Result<Vec<Account>> {
    files.db.accounts()
}

#[tauri::command]
pub async fn account_storage(files: State<'_, Files>, account_id: i64) -> Result<Storage> {
    let (client, root) = files.drive(account_id)?;
    drive::storage(&client, &root).await
}

#[tauri::command]
pub async fn list_folder(
    files: State<'_, Files>,
    account_id: i64,
    path: String,
) -> Result<Listing> {
    let (client, members) = files.members(account_id)?;
    combined::list(&client, &members, &path).await
}

#[tauri::command]
pub async fn list_everything(files: State<'_, Files>, account_id: i64) -> Result<Listing> {
    let (client, members) = files.members(account_id)?;
    combined::everything(&client, &members).await
}

#[tauri::command]
pub async fn preview_text(
    files: State<'_, Files>,
    account_id: i64,
    path: String,
    file: Option<String>,
) -> Result<TextPreview> {
    let part = files
        .read(account_id, &path, file.as_deref(), 0, drive::TEXT_PREVIEW)
        .await?;
    drive::as_text(part)
}

#[tauri::command]
pub async fn create_folder(
    files: State<'_, Files>,
    account_id: i64,
    parent: String,
    name: String,
) -> Result<()> {
    let (client, members) = files.members(account_id)?;
    combined::create_folder(&client, &members, &parent, &name).await?;
    files.uploads.look_again().await;
    Ok(())
}

#[tauri::command]
pub async fn rename_item(
    files: State<'_, Files>,
    account_id: i64,
    item: Item,
    new_name: String,
) -> Result<()> {
    let (client, members) = files.members(account_id)?;
    let changes = combined::rename(&client, &members, &item, &new_name).await?;
    files.finish(changes).await
}

#[tauri::command]
pub async fn move_item(
    files: State<'_, Files>,
    account_id: i64,
    item: Item,
    new_parent: String,
) -> Result<()> {
    let (client, members) = files.members(account_id)?;
    let changes = combined::move_to(&client, &members, &item, &new_parent).await?;
    files.finish(changes).await
}

#[tauri::command]
pub async fn trash_item(files: State<'_, Files>, account_id: i64, item: Item) -> Result<()> {
    let (client, members) = files.members(account_id)?;
    let changes = combined::trash(&client, &members, &item).await?;
    files.finish(changes).await
}

#[tauri::command]
pub async fn list_trash(files: State<'_, Files>, account_id: i64) -> Result<Trash> {
    let account = accounts::find(&files.db, account_id)?;
    let holders = accounts::holders(&files.db, &account)?;
    trash::list(&files.engine.client()?, holders).await
}

/// `item` is the id it was listed with, on the one drive that holds it.
#[tauri::command]
pub async fn restore_item(files: State<'_, Files>, account_id: i64, item: String) -> Result<()> {
    let account = accounts::find(&files.db, account_id)?;
    trash::restore(&files.engine.client()?, &account, &item).await?;
    files.uploads.look_again().await;
    Ok(())
}

#[tauri::command]
pub async fn upload_file(
    files: State<'_, Files>,
    account_id: i64,
    parent: String,
    source: PathBuf,
) -> Result<Transfer> {
    let (client, members) = files.members(account_id)?;
    let transfer = files
        .uploads
        .start(&client, &members, &parent, &source)
        .await?;
    Ok(files.track(transfer))
}

/// Saves a file exactly where the user said.
#[tauri::command]
pub async fn download_file(
    files: State<'_, Files>,
    account_id: i64,
    item: Item,
    destination: PathBuf,
) -> Result<Transfer> {
    let (client, members) = files.members(account_id)?;
    let transfer = combined::download(&client, &members, &item, &destination).await?;
    Ok(files.track(transfer))
}

/// Puts a copy in a local folder, next to what is already there.
#[tauri::command]
pub async fn download_into(
    files: State<'_, Files>,
    account_id: i64,
    item: Item,
    folder: PathBuf,
) -> Result<Transfer> {
    let (client, members) = files.members(account_id)?;
    let transfer = files
        .downloads
        .start(&client, &members, &item, &folder)
        .await?;
    Ok(files.track(transfer))
}

#[tauri::command]
pub async fn transfer_progress(files: State<'_, Files>, job: u64) -> Result<Progress> {
    drive::progress(&files.engine.client()?, job).await
}

#[tauri::command]
pub async fn cancel_transfer(files: State<'_, Files>, job: u64) -> Result<()> {
    files.engine.client()?.stop_job(job).await
}
