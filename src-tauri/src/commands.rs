//! The whole surface the webview can call. rclone's credentials never reach it.

use std::{path::PathBuf, sync::Arc};

use serde::Serialize;
use tauri::{async_runtime, AppHandle, Manager, State};
use tauri_plugin_opener::OpenerExt;

use crate::{
    accounts::{self, Access, Login},
    db::{Account, Db},
    desktop, diagnostics,
    error::{Error, Result},
    files::Files,
    google,
    mounts::{self, Mounts},
    platform,
    preferences::Preferences,
    provider::Provider,
    rclone::engine::Engine,
    sign_in::{self, Popup, View},
    sync::{Job, Pair, PairView, PlanView, Service, Settings},
    transfer::{self, Setup},
    tray, updates,
};

pub struct App {
    pub db: Arc<Db>,
    pub engine: Engine,
    pub sync: Service,
    pub mounts: Mounts,
    /// Whether the global shortcut could be claimed.
    shortcut: bool,
    pub sign_ins: sign_in::Pending,
    /// Where the page a sign-in ends on is kept for rclone.
    sign_in_page: PathBuf,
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
            sign_ins: sign_in::Pending::default(),
            sign_in_page,
        }
    }

    /// Whether a sync, transfer or sign-in is under way, which a restart would cut off.
    pub async fn working(&self, files: &Files) -> bool {
        self.sync.running() || self.sign_ins.is_waiting() || files.transferring().await
    }

    pub async fn mounted(&self) -> bool {
        self.mounts.any_mounted().await.unwrap_or(false)
    }

    fn show_sign_in(&self, handle: &AppHandle, link: &str) -> Option<Box<dyn Popup>> {
        self.sign_ins.set_link(link);
        desktop::show_sign_in(handle, link)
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
pub async fn connect_account(
    handle: AppHandle,
    app: State<'_, App>,
    display_name: String,
    provider: String,
    login: Option<Login>,
) -> Result<Account> {
    let access = Access::new(&app.db, Provider::from_key(&provider)?, login)?;
    let sign_in = app.sign_ins.begin()?;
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
    let sign_in = app.sign_ins.begin()?;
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

/// The QR codes that hand drives to the phone, and the code that opens them.
#[tauri::command]
pub async fn phone_setup(app: State<'_, App>, account_ids: Vec<i64>) -> Result<Setup> {
    let bundle = transfer::export(&app.db, &app.engine.client()?, &account_ids).await?;
    // Making the key is slow on purpose, so it stays off the async threads.
    async_runtime::spawn_blocking(move || transfer::setup(&bundle))
        .await
        .map_err(|error| Error::Invalid(error.to_string()))?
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
    app.sign_ins.cancel();
}

#[tauri::command]
pub fn sign_in_link(app: State<'_, App>) -> Option<String> {
    app.sign_ins.link()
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

#[tauri::command]
pub fn open_setup_page(handle: AppHandle, page: String) -> Result<()> {
    open_page(&handle, sign_in::setup_page(&page)?)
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
    open_page(&handle, &google::file_page(&file_id)?)
}
