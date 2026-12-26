//! The phone app: drive management only, with no sync, tray or mounts.

use std::{error::Error as StdError, fs, path::PathBuf, sync::Arc};

use tauri::{async_runtime, AppHandle, Emitter, Manager, State};

use crate::{
    accounts,
    db::Db,
    error::{Error, Result},
    files::{self, Files},
    google, platform, preview,
    rclone::{
        binaries::Binaries,
        config,
        engine::{Engine, Launch},
    },
    staging::{Purpose, Staging},
    transfer::{self, Part},
};

#[tauri::mobile_entry_point]
pub fn run() {
    // rustls now favours aws-lc, but ring is far easier to build for Android. Installing
    // fails only if one is already in place, which serves just as well.
    #[allow(deprecated)]
    let _ = rustls::crypto::ring::default_provider().install_default();
    tauri::Builder::default()
        .plugin(
            tauri_plugin_log::Builder::new()
                .level(log::LevelFilter::Info)
                .build(),
        )
        .plugin(platform::device_plugin())
        .setup(setup)
        .register_asynchronous_uri_scheme_protocol(preview::SCHEME, preview::handle)
        .invoke_handler(tauri::generate_handler![
            files::engine_status,
            files::restart_engine,
            files::list_accounts,
            files::account_storage,
            files::list_folder,
            files::list_everything,
            files::preview_text,
            files::create_folder,
            files::rename_item,
            files::move_item,
            files::trash_item,
            files::upload_file,
            files::download_into,
            files::transfer_progress,
            files::cancel_transfer,
            remove_account,
            scan_part,
            import_drives,
            pick_files,
            download_folder,
            save_file,
            open_file,
            discard_file,
            open_in_browser,
            keep_working,
        ])
        .run(tauri::generate_context!())
        .expect("failed to start Binbo");
}

fn setup(app: &mut tauri::App) -> std::result::Result<(), Box<dyn StdError>> {
    let data = app.path().app_local_data_dir()?;
    fs::create_dir_all(&data)?;
    let db = Db::open(&data.join("binbo.db"))?;

    let rclone = platform::native_library_dir()?.join(platform::current().rclone_file_name());
    let config_path = data.join("rclone.conf");
    let password_path = config_path.clone();
    let (engine, supervisor) = Engine::new(Launch {
        // Android only runs what came with the app, so rclone never updates itself.
        binaries: Binaries::only(rclone),
        config: config_path,
        password: Box::new(move || config::stored_password(&password_path)),
    });
    async_runtime::spawn(supervisor);
    app.manage(Staging::new(&app.path().app_cache_dir()?));
    follow_engine(app.handle().clone(), &engine);
    app.manage(Files::new(Arc::new(db), engine));
    Ok(())
}

fn follow_engine(handle: AppHandle, engine: &Engine) {
    let mut state = engine.subscribe();
    async_runtime::spawn(async move {
        while state.changed().await.is_ok() {
            let status = state.borrow_and_update().status.clone();
            if let Err(error) = handle.emit("engine://status", status) {
                log::warn!("could not report the engine status: {error}");
            }
        }
    });
}

/// Forgets a drive on this phone. Nothing in it is touched.
#[tauri::command]
async fn remove_account(files: State<'_, Files>, account_id: i64) -> Result<()> {
    let client = files.engine.client()?;
    accounts::remove(&files.db, &client, account_id).await
}

/// Scans one of the PC's QR codes. Nothing when the user backed out.
#[tauri::command]
async fn scan_part() -> Result<Option<Part>> {
    let text = platform::scan_code().await?;
    text.map(|text| transfer::part(&text)).transpose()
}

/// Opens the scanned codes with the typed one, and adds the drives in them.
#[tauri::command]
async fn import_drives(files: State<'_, Files>, parts: Vec<String>, code: String) -> Result<usize> {
    let client = files.engine.client()?;
    // Making the key is slow on purpose, so it stays off the async threads.
    let bundle = async_runtime::spawn_blocking(move || transfer::open(&parts, &code))
        .await
        .map_err(|error| Error::Invalid(error.to_string()))??;
    transfer::import(&files.db, &client, bundle).await
}

/// Copies of the files the user chose, ready to be uploaded.
#[tauri::command]
async fn pick_files(staging: State<'_, Staging>) -> Result<Vec<PathBuf>> {
    platform::pick_files(&staging.folder(Purpose::Upload)?).await
}

#[tauri::command]
fn download_folder(staging: State<'_, Staging>, purpose: Purpose) -> Result<PathBuf> {
    staging.folder(purpose)
}

#[tauri::command]
async fn save_file(staging: State<'_, Staging>, path: PathBuf) -> Result<()> {
    platform::save_to_downloads(&staging.expect_inside(&path)?).await
}

#[tauri::command]
async fn open_file(staging: State<'_, Staging>, path: PathBuf) -> Result<()> {
    platform::open_file(&staging.expect_inside(&path)?).await
}

#[tauri::command]
fn discard_file(staging: State<'_, Staging>, path: PathBuf) -> Result<()> {
    staging.discard(&path)
}

#[tauri::command]
async fn open_in_browser(file_id: String) -> Result<()> {
    platform::open_link(&google::file_page(&file_id)?).await
}

#[tauri::command]
async fn keep_working(on: bool) -> Result<()> {
    platform::keep_working(on).await
}
