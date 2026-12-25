//! The phone app: drive management only, with no sync, tray or mounts.

use std::{error::Error, fs};

use tauri::{async_runtime, AppHandle, Emitter, Manager, State};

use crate::{
    accounts,
    combined::{self, Listing},
    db::{Account, Db},
    drive::{self, Storage},
    error::Result,
    platform,
    rclone::{
        binaries::Binaries,
        config,
        engine::{Engine, Launch, Status},
    },
};

struct Phone {
    db: Db,
    engine: Engine,
}

#[tauri::mobile_entry_point]
pub fn run() {
    tauri::Builder::default()
        .plugin(
            tauri_plugin_log::Builder::new()
                .level(log::LevelFilter::Info)
                .build(),
        )
        .plugin(platform::secrets_plugin())
        .setup(setup)
        .invoke_handler(tauri::generate_handler![
            engine_status,
            restart_engine,
            list_accounts,
            account_storage,
            list_folder,
        ])
        .run(tauri::generate_context!())
        .expect("failed to start Binbo");
}

fn setup(app: &mut tauri::App) -> std::result::Result<(), Box<dyn Error>> {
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
    follow_engine(app.handle().clone(), &engine);
    app.manage(Phone { db, engine });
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

#[tauri::command]
fn engine_status(phone: State<'_, Phone>) -> Status {
    phone.engine.status()
}

#[tauri::command]
async fn restart_engine(phone: State<'_, Phone>) -> Result<()> {
    phone.engine.restart().await;
    Ok(())
}

#[tauri::command]
fn list_accounts(phone: State<'_, Phone>) -> Result<Vec<Account>> {
    phone.db.accounts()
}

#[tauri::command]
async fn account_storage(phone: State<'_, Phone>, account_id: i64) -> Result<Storage> {
    let root = accounts::root(&phone.db, account_id)?;
    drive::storage(&phone.engine.client()?, &root).await
}

#[tauri::command]
async fn list_folder(phone: State<'_, Phone>, account_id: i64, path: String) -> Result<Listing> {
    let members = accounts::members(&phone.db, account_id)?;
    combined::list(&phone.engine.client()?, &members, &path).await
}
