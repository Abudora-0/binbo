//! The whole surface the webview can call. rclone's credentials never reach it.

use std::{
    path::PathBuf,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
};

use serde::Serialize;
use tauri::{AppHandle, Manager, State};
use tauri_plugin_opener::OpenerExt;
use tokio::sync::Notify;

use crate::{
    accounts::{self, Access, Login},
    combined::{self, Downloads, Listing, Member, Uploads},
    db::{Account, Db},
    desktop, diagnostics,
    drive::{self, IdChange, Item, Part, Progress, Root, Storage, TextPreview, Transfer},
    error::{Error, Result},
    google,
    mounts::{self, Mounts},
    platform,
    preferences::Preferences,
    provider::Provider,
    rclone::{
        client::Client,
        engine::{Engine, Status},
    },
    sign_in::{Popup, View},
    sync::{Job, Pair, PairView, PlanView, Service, Settings},
    trash::{self, Trash},
    tray, updates,
};

pub struct App {
    pub db: Arc<Db>,
    pub engine: Engine,
    pub sync: Service,
    pub mounts: Mounts,
    /// Whether the global shortcut could be claimed.
    shortcut: bool,
    sign_in: Mutex<Option<Arc<Notify>>>,
    /// The address rclone waits on during a sign-in.
    sign_in_link: Mutex<Option<String>>,
    /// Where the page a sign-in ends on is kept for rclone.
    sign_in_page: PathBuf,
    /// Uploads and downloads that may still be running.
    transfers: Mutex<Vec<u64>>,
    uploads: Uploads,
    downloads: Downloads,
}

impl App {
    pub fn new(
        db: Arc<Db>,
        engine: Engine,
        sync: Service,
        mounts: Mounts,
        shortcut: bool,
        sign_in_page: PathBuf,
    ) -> Self {
        Self {
            db,
            engine,
            sync,
            mounts,
            shortcut,
            sign_in: Mutex::new(None),
            sign_in_link: Mutex::new(None),
            sign_in_page,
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

    /// Whether a sync, transfer or sign-in is under way, which a restart would cut off.
    pub async fn working(&self) -> bool {
        if self.sync.running() || self.pending_sign_in().is_some() {
            return true;
        }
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

    pub async fn mounted(&self) -> bool {
        self.mounts.any_mounted().await.unwrap_or(false)
    }

    fn pending_sign_in(&self) -> MutexGuard<'_, Option<Arc<Notify>>> {
        self.sign_in.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn waiting_link(&self) -> MutexGuard<'_, Option<String>> {
        self.sign_in_link
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    /// Only one sign-in at a time: rclone listens on a fixed port for it.
    pub fn begin_sign_in(&self) -> Result<SignIn<'_>> {
        let mut pending = self.pending_sign_in();
        if pending.is_some() {
            return Err(Error::Invalid("A sign-in is already in progress.".into()));
        }
        let cancel = Arc::new(Notify::new());
        *pending = Some(cancel.clone());
        Ok(SignIn { app: self, cancel })
    }

    fn show_sign_in(&self, handle: &AppHandle, link: &str) -> Option<Box<dyn Popup>> {
        *self.waiting_link() = Some(link.to_owned());
        desktop::show_sign_in(handle, link)
    }

    /// The engine connection and rclone filesystems for one account.
    pub fn drive(&self, account_id: i64) -> Result<(Client, Root)> {
        let root = accounts::root(&self.db, account_id)?;
        Ok((self.engine.client()?, root))
    }

    /// The engine connection and the drives that hold an account's files.
    fn members(&self, account_id: i64) -> Result<(Client, Vec<Member>)> {
        let account = accounts::find(&self.db, account_id)?;
        let members = accounts::holders(&self.db, &account)?
            .into_iter()
            .map(|holder| Member {
                root: Root::cloud(holder.provider, &holder.rclone_remote_name),
                id: holder.id,
                name: holder.display_name,
            })
            .collect();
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

    /// Refuses while a drive is syncing or mounted, since its parts are in use.
    async fn expect_unused(&self, account_id: i64) -> Result<()> {
        self.expect_not_syncing(account_id)?;
        if self.mounts.is_remembered(account_id)? {
            return Err(Error::Invalid(
                "This drive is mounted on this PC. Unmount it first.".into(),
            ));
        }
        Ok(())
    }

    fn expect_not_syncing(&self, account_id: i64) -> Result<()> {
        if self.sync.account_busy(account_id)? {
            return Err(Error::Invalid(
                "A pair on this drive is syncing. Cancel it first.".into(),
            ));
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

pub struct SignIn<'a> {
    app: &'a App,
    cancel: Arc<Notify>,
}

impl Drop for SignIn<'_> {
    fn drop(&mut self) {
        *self.app.pending_sign_in() = None;
        *self.app.waiting_link() = None;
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
pub async fn connect_account(
    handle: AppHandle,
    app: State<'_, App>,
    display_name: String,
    provider: String,
    login: Option<Login>,
) -> Result<Account> {
    let access = Access::new(&app.db, Provider::from_key(&provider)?, login)?;
    let sign_in = app.begin_sign_in()?;
    let show = |link: &str| app.show_sign_in(&handle, link);
    let view = View {
        page: &app.sign_in_page,
        show: &show,
        cancel: &sign_in.cancel,
    };
    let account = accounts::connect(&app.db, &app.engine, access, &display_name, &view).await?;
    desktop::show_main(&handle);
    Ok(account)
}

#[tauri::command]
pub async fn reconnect_account(
    handle: AppHandle,
    app: State<'_, App>,
    account_id: i64,
    login: Option<Login>,
) -> Result<()> {
    let provider = accounts::find(&app.db, account_id)?.provider;
    let access = Access::new(&app.db, provider, login)?;
    let sign_in = app.begin_sign_in()?;
    let show = |link: &str| app.show_sign_in(&handle, link);
    let view = View {
        page: &app.sign_in_page,
        show: &show,
        cancel: &sign_in.cancel,
    };
    accounts::reconnect(&app.db, &app.engine, access, account_id, &view).await?;
    desktop::show_main(&handle);
    // Nothing says this is the same account, so its pairs are looked over again.
    app.sync.require_review(account_id)?;
    app.db.set_account_email(account_id, None)?;
    let client = app.engine.client()?;
    accounts::check(&app.db, &client, account_id).await?;
    if let Err(error) = accounts::identify(&app.db, &client, account_id).await {
        log::warn!("{error}");
    }
    Ok(())
}

/// Shows several drives as one. No files are moved.
#[tauri::command]
pub fn create_combined(app: State<'_, App>, name: String, members: Vec<i64>) -> Result<Account> {
    accounts::combine(&app.db, &name, &members)
}

#[tauri::command]
pub async fn update_combined(
    app: State<'_, App>,
    account_id: i64,
    members: Vec<i64>,
) -> Result<()> {
    let account = accounts::find(&app.db, account_id)?;
    if account.provider != Provider::Combined {
        return Err(Error::Invalid("That is not a combined drive.".into()));
    }
    accounts::expect_members(&app.db, Some(account_id), &members)?;
    app.expect_unused(account_id).await?;
    app.db.set_members(account_id, &members)?;
    // Its pairs would see other files from now on.
    app.sync.require_review(account_id)
}

/// Finds out which account a drive is signed in to, for those that lack it.
#[tauri::command]
pub async fn identify_account(app: State<'_, App>, account_id: i64) -> Result<Account> {
    accounts::identify(&app.db, &app.engine.client()?, account_id)
        .await
        .inspect_err(|error| log::warn!("{error}"))
}

#[tauri::command]
pub fn cancel_sign_in(app: State<'_, App>) {
    if let Some(cancel) = app.pending_sign_in().as_ref() {
        cancel.notify_one();
    }
}

#[tauri::command]
pub fn sign_in_link(app: State<'_, App>) -> Option<String> {
    app.waiting_link().clone()
}

#[tauri::command]
pub fn rename_account(app: State<'_, App>, account_id: i64, name: String) -> Result<()> {
    accounts::rename(&app.db, account_id, &name)
}

#[tauri::command]
pub async fn remove_account(app: State<'_, App>, account_id: i64) -> Result<()> {
    accounts::expect_alone(&app.db, account_id)?;
    app.expect_not_syncing(account_id)?;
    let client = app.engine.client()?;
    app.mounts.unmount(account_id).await?;
    accounts::remove(&app.db, &client, account_id).await?;
    // Its pairs went with it.
    app.sync.changed();
    Ok(())
}

#[tauri::command]
pub async fn account_storage(app: State<'_, App>, account_id: i64) -> Result<Storage> {
    let (client, root) = app.drive(account_id)?;
    drive::storage(&client, &root).await
}

#[tauri::command]
pub async fn list_folder(app: State<'_, App>, account_id: i64, path: String) -> Result<Listing> {
    let (client, members) = app.members(account_id)?;
    combined::list(&client, &members, &path).await
}

#[tauri::command]
pub async fn list_everything(app: State<'_, App>, account_id: i64) -> Result<Listing> {
    let (client, members) = app.members(account_id)?;
    combined::everything(&client, &members).await
}

#[tauri::command]
pub async fn preview_text(
    app: State<'_, App>,
    account_id: i64,
    path: String,
    file: Option<String>,
) -> Result<TextPreview> {
    let part = app
        .read(account_id, &path, file.as_deref(), 0, drive::TEXT_PREVIEW)
        .await?;
    drive::as_text(part)
}

#[tauri::command]
pub async fn create_folder(
    app: State<'_, App>,
    account_id: i64,
    parent: String,
    name: String,
) -> Result<()> {
    let (client, members) = app.members(account_id)?;
    combined::create_folder(&client, &members, &parent, &name).await?;
    app.uploads.look_again().await;
    Ok(())
}

#[tauri::command]
pub async fn rename_item(
    app: State<'_, App>,
    account_id: i64,
    item: Item,
    new_name: String,
) -> Result<()> {
    let (client, members) = app.members(account_id)?;
    let changes = combined::rename(&client, &members, &item, &new_name).await?;
    app.finish(changes).await
}

#[tauri::command]
pub async fn move_item(
    app: State<'_, App>,
    account_id: i64,
    item: Item,
    new_parent: String,
) -> Result<()> {
    let (client, members) = app.members(account_id)?;
    let changes = combined::move_to(&client, &members, &item, &new_parent).await?;
    app.finish(changes).await
}

#[tauri::command]
pub async fn trash_item(app: State<'_, App>, account_id: i64, item: Item) -> Result<()> {
    let (client, members) = app.members(account_id)?;
    let changes = combined::trash(&client, &members, &item).await?;
    app.finish(changes).await
}

#[tauri::command]
pub async fn list_trash(app: State<'_, App>, account_id: i64) -> Result<Trash> {
    let account = accounts::find(&app.db, account_id)?;
    let holders = accounts::holders(&app.db, &account)?;
    trash::list(&app.engine.client()?, holders).await
}

/// `item` is the id it was listed with, on the one drive that holds it.
#[tauri::command]
pub async fn restore_item(app: State<'_, App>, account_id: i64, item: String) -> Result<()> {
    let account = accounts::find(&app.db, account_id)?;
    trash::restore(&app.engine.client()?, &account, &item).await?;
    app.uploads.look_again().await;
    Ok(())
}

#[tauri::command]
pub async fn upload_file(
    app: State<'_, App>,
    account_id: i64,
    parent: String,
    source: PathBuf,
) -> Result<Transfer> {
    let (client, members) = app.members(account_id)?;
    let transfer = app
        .uploads
        .start(&client, &members, &parent, &source)
        .await?;
    Ok(app.track(transfer))
}

/// Saves a file exactly where the user said.
#[tauri::command]
pub async fn download_file(
    app: State<'_, App>,
    account_id: i64,
    item: Item,
    destination: PathBuf,
) -> Result<Transfer> {
    let (client, members) = app.members(account_id)?;
    let transfer = combined::download(&client, &members, &item, &destination).await?;
    Ok(app.track(transfer))
}

/// Puts a copy in a local folder, next to what is already there.
#[tauri::command]
pub async fn download_into(
    app: State<'_, App>,
    account_id: i64,
    item: Item,
    folder: PathBuf,
) -> Result<Transfer> {
    let (client, members) = app.members(account_id)?;
    let transfer = app
        .downloads
        .start(&client, &members, &item, &folder)
        .await?;
    Ok(app.track(transfer))
}

#[tauri::command]
pub async fn transfer_progress(app: State<'_, App>, job: u64) -> Result<Progress> {
    drive::progress(&app.engine.client()?, job).await
}

#[tauri::command]
pub async fn cancel_transfer(app: State<'_, App>, job: u64) -> Result<()> {
    app.engine.client()?.stop_job(job).await
}

#[tauri::command]
pub fn list_pairs(app: State<'_, App>) -> Result<Vec<PairView>> {
    app.sync.pairs()
}

#[tauri::command]
pub fn save_pair(app: State<'_, App>, pair_id: Option<i64>, settings: Settings) -> Result<Pair> {
    app.sync.save(pair_id, &settings)
}

#[tauri::command]
pub fn remove_pair(app: State<'_, App>, pair_id: i64) -> Result<()> {
    app.sync.remove(pair_id)
}

#[tauri::command]
pub async fn plan_sync(
    app: State<'_, App>,
    pair_id: Option<i64>,
    settings: Settings,
) -> Result<PlanView> {
    app.sync.plan(pair_id, &settings).await
}

#[tauri::command]
pub fn cancel_plan(app: State<'_, App>) {
    app.sync.cancel_plan();
}

#[tauri::command]
pub async fn start_sync(
    app: State<'_, App>,
    plan_id: u64,
    acknowledged: bool,
    phrase: String,
) -> Result<Pair> {
    app.sync.start(plan_id, acknowledged, &phrase).await
}

#[tauri::command]
pub fn cancel_sync(app: State<'_, App>, pair_id: i64) {
    app.sync.cancel(pair_id);
}

#[tauri::command]
pub fn pair_history(app: State<'_, App>, pair_id: i64) -> Result<Vec<Job>> {
    app.sync.history(pair_id)
}

#[tauri::command]
pub fn preferences(app: State<'_, App>) -> Result<Preferences> {
    Preferences::load(&app.db)
}

#[tauri::command]
pub fn save_preferences(handle: AppHandle, preferences: Preferences) -> Result<()> {
    desktop::change_preferences(&handle, &preferences)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DesktopStatus {
    paused: bool,
    shortcut: bool,
}

#[tauri::command]
pub fn desktop_status(app: State<'_, App>) -> DesktopStatus {
    DesktopStatus {
        paused: app.sync.paused(),
        shortcut: app.shortcut,
    }
}

#[tauri::command]
pub fn set_paused(app: State<'_, App>, paused: bool) -> Result<()> {
    app.sync.set_paused(paused)
}

#[tauri::command]
pub async fn sync_all(app: State<'_, App>) -> Result<()> {
    app.sync.sync_all().await
}

#[tauri::command]
pub fn show_main(handle: AppHandle, section: Option<String>) {
    match section {
        Some(section) => desktop::show_section(&handle, &section),
        None => desktop::show_main(&handle),
    }
}

#[tauri::command]
pub fn quit(handle: AppHandle) {
    handle.exit(0);
}

#[tauri::command]
pub fn fit_tray(handle: AppHandle, height: f64) {
    tray::fit(&handle, height);
}

#[tauri::command]
pub fn hide_tray(handle: AppHandle) {
    tray::hide(&handle);
}

#[tauri::command]
pub async fn mount_status(app: State<'_, App>) -> Result<mounts::Status> {
    app.mounts.status().await
}

#[tauri::command]
pub async fn mount_drive(app: State<'_, App>, account_id: i64, letter: char) -> Result<()> {
    app.mounts.mount(account_id, letter).await
}

#[tauri::command]
pub async fn unmount_drive(app: State<'_, App>, account_id: i64) -> Result<()> {
    app.mounts.unmount(account_id).await
}

/// Shows a mounted drive in the file manager.
#[tauri::command]
pub fn open_drive(handle: AppHandle, app: State<'_, App>, account_id: i64) -> Result<()> {
    let point = platform::current().mount_point(app.mounts.letter(account_id)?);
    handle
        .opener()
        .open_path(
            format!("{point}{}", std::path::MAIN_SEPARATOR),
            None::<&str>,
        )
        .map_err(|error| Error::Invalid(format!("Could not open the drive: {error}")))
}

#[tauri::command]
pub fn open_mount_helper_page(handle: AppHandle) -> Result<()> {
    open_page(&handle, platform::current().mount_helper_page())
}

/// Pages of the Google Cloud console used while creating the OAuth client.
const SETUP_PAGES: &[(&str, &str)] = &[
    ("project", "https://console.cloud.google.com/projectcreate"),
    (
        "driveApi",
        "https://console.cloud.google.com/apis/library/drive.googleapis.com",
    ),
    ("consent", "https://console.cloud.google.com/auth/overview"),
    ("scopes", "https://console.cloud.google.com/auth/scopes"),
    ("audience", "https://console.cloud.google.com/auth/audience"),
    ("clients", "https://console.cloud.google.com/auth/clients"),
    (
        "koofrPassword",
        "https://app.koofr.net/app/admin/preferences/password",
    ),
    ("backblazeKeys", "https://secure.backblaze.com/app_keys.htm"),
];

/// Takes a page's name, so the webview can never choose the address.
#[tauri::command]
pub fn open_setup_page(handle: AppHandle, page: String) -> Result<()> {
    let (_, url) = SETUP_PAGES
        .iter()
        .find(|(name, _)| *name == page)
        .ok_or_else(|| Error::Invalid("There is no such setup page.".into()))?;
    open_page(&handle, url)
}

/// Binbo's own pages, by name for the same reason as the setup pages.
const PROJECT_PAGES: &[(&str, &str)] = &[("support", "https://binbo-drive.vercel.app/support")];

/// Where each service lets people sign up or change what Binbo cannot.
const SERVICE_PAGES: &[(Provider, &str)] = &[
    (Provider::Google, "https://drive.google.com"),
    (Provider::Mega, "https://mega.nz"),
    (Provider::Koofr, "https://koofr.eu"),
    (
        Provider::Backblaze,
        "https://www.backblaze.com/cloud-storage",
    ),
];

#[tauri::command]
pub fn open_service_page(handle: AppHandle, provider: String) -> Result<()> {
    let provider = Provider::from_key(&provider)?;
    let (_, url) = SERVICE_PAGES
        .iter()
        .find(|(name, _)| *name == provider)
        .ok_or_else(|| Error::Invalid("There is no such page.".into()))?;
    open_page(&handle, url)
}

/// Where each service shows its trash.
const TRASH_PAGES: &[(Provider, &str)] = &[
    (Provider::Google, "https://drive.google.com/drive/trash"),
    (Provider::Mega, "https://mega.nz/fm/rubbish"),
    (Provider::Koofr, "https://app.koofr.net"),
    (
        Provider::Backblaze,
        "https://secure.backblaze.com/b2_buckets.htm",
    ),
    (Provider::Filen, "https://app.filen.io"),
    (Provider::Pcloud, "https://my.pcloud.com"),
    (Provider::Box, "https://app.box.com/trash"),
];

#[tauri::command]
pub fn open_trash_page(handle: AppHandle, app: State<'_, App>, account_id: i64) -> Result<()> {
    let provider = accounts::find(&app.db, account_id)?.provider;
    let (_, url) = TRASH_PAGES
        .iter()
        .find(|(name, _)| *name == provider)
        .ok_or_else(|| Error::Invalid("There is no such page.".into()))?;
    open_page(&handle, url)
}

fn open_page(handle: &AppHandle, url: &str) -> Result<()> {
    handle
        .opener()
        .open_url(url, None::<&str>)
        .map_err(|error| Error::Invalid(format!("Could not open the browser: {error}")))
}

#[tauri::command]
pub fn open_project_page(handle: AppHandle, page: String) -> Result<()> {
    let (_, url) = PROJECT_PAGES
        .iter()
        .find(|(name, _)| *name == page)
        .ok_or_else(|| Error::Invalid("There is no such page.".into()))?;
    open_page(&handle, url)
}

#[tauri::command]
pub async fn check_for_update(handle: AppHandle) -> Result<Option<String>> {
    updates::check(&handle).await
}

#[tauri::command]
pub async fn offered_update(handle: AppHandle) -> Result<Option<String>> {
    updates::offer(&handle).await
}

#[tauri::command]
pub async fn install_update(handle: AppHandle) -> Result<()> {
    updates::install(&handle).await
}

#[tauri::command]
pub fn open_log_folder(handle: AppHandle) -> Result<()> {
    let folder = handle
        .path()
        .app_log_dir()
        .map_err(|error| Error::Invalid(format!("Could not find the logs: {error}")))?;
    handle
        .opener()
        .open_path(folder.display().to_string(), None::<&str>)
        .map_err(|error| Error::Invalid(format!("Could not open the log folder: {error}")))
}

#[tauri::command]
pub fn diagnostics(handle: AppHandle, app: State<'_, App>) -> Result<String> {
    diagnostics::report(&app, &handle.package_info().version.to_string())
}

#[tauri::command]
pub fn open_in_browser(handle: AppHandle, file_id: String) -> Result<()> {
    // Only a bare id goes into the address, never something that could change it.
    let valid = !file_id.is_empty()
        && file_id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
    if !valid {
        return Err(Error::Invalid("That file has no link.".into()));
    }
    open_page(
        &handle,
        &format!("https://drive.google.com/open?id={file_id}"),
    )
}
