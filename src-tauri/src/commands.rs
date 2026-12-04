//! The whole surface the webview can call. rclone's credentials never reach it.

use std::sync::{Arc, Mutex, PoisonError};

use tauri::State;
use tokio::sync::Notify;

use crate::{
    accounts,
    db::{Account, Db},
    error::{Error, Result},
    google,
    rclone::{
        client::Entry,
        engine::{Engine, Status},
    },
};

pub struct App {
    pub db: Db,
    pub engine: Engine,
    sign_in: Mutex<Option<Arc<Notify>>>,
}

impl App {
    pub fn new(db: Db, engine: Engine) -> Self {
        Self {
            db,
            engine,
            sign_in: Mutex::new(None),
        }
    }

    fn pending_sign_in(&self) -> std::sync::MutexGuard<'_, Option<Arc<Notify>>> {
        self.sign_in.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Only one sign-in at a time: rclone listens on a fixed port for it.
    fn begin_sign_in(&self) -> Result<SignIn<'_>> {
        let mut pending = self.pending_sign_in();
        if pending.is_some() {
            return Err(Error::Invalid("A sign-in is already in progress.".into()));
        }
        let cancel = Arc::new(Notify::new());
        *pending = Some(cancel.clone());
        Ok(SignIn { app: self, cancel })
    }
}

struct SignIn<'a> {
    app: &'a App,
    cancel: Arc<Notify>,
}

impl Drop for SignIn<'_> {
    fn drop(&mut self) {
        *self.app.pending_sign_in() = None;
        self.app.engine.clear_sign_in_link();
    }
}

#[tauri::command]
pub fn engine_status(app: State<'_, App>) -> Status {
    app.engine.status()
}

#[tauri::command]
pub async fn restart_engine(app: State<'_, App>) -> Result<()> {
    app.engine.restart().await;
    Ok(())
}

#[tauri::command]
pub fn google_client(app: State<'_, App>) -> Result<google::Summary> {
    google::summary(&app.db)
}

#[tauri::command]
pub fn save_google_client(
    app: State<'_, App>,
    client_id: String,
    client_secret: Option<String>,
) -> Result<()> {
    google::save(&app.db, &client_id, client_secret.as_deref())
}

#[tauri::command]
pub fn list_accounts(app: State<'_, App>) -> Result<Vec<Account>> {
    app.db.accounts()
}

#[tauri::command]
pub async fn connect_account(app: State<'_, App>, display_name: String) -> Result<Account> {
    let credentials = google::credentials(&app.db)?;
    let client = app.engine.client()?;
    let sign_in = app.begin_sign_in()?;
    accounts::connect(
        &app.db,
        &client,
        credentials,
        &display_name,
        &sign_in.cancel,
    )
    .await
}

#[tauri::command]
pub fn cancel_sign_in(app: State<'_, App>) {
    if let Some(cancel) = app.pending_sign_in().as_ref() {
        cancel.notify_one();
    }
}

#[tauri::command]
pub fn sign_in_link(app: State<'_, App>) -> Option<String> {
    app.engine.sign_in_link()
}

#[tauri::command]
pub async fn list_folder(app: State<'_, App>, account_id: i64, path: String) -> Result<Vec<Entry>> {
    let account = app
        .db
        .account(account_id)?
        .ok_or_else(|| Error::Invalid("That account no longer exists.".into()))?;
    let fs = format!("{}:", account.rclone_remote_name);
    app.engine.client()?.list(&fs, &path).await
}
