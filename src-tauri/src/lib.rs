mod accounts;
mod commands;
mod db;
pub mod drive;
pub mod error;
mod google;
mod platform;
mod random;
pub mod rclone;
pub mod sync;

use std::{error::Error, fs, sync::Arc};

use tauri::{async_runtime, AppHandle, Emitter, Manager, RunEvent};

use crate::{
    commands::App,
    db::Db,
    rclone::{
        config,
        engine::{Engine, Launch},
    },
    sync::Service,
};

const ENGINE_EVENT: &str = "engine://status";

pub fn run() {
    let app = tauri::Builder::default()
        // Must be registered first so a second launch exits before doing any work.
        .plugin(tauri_plugin_single_instance::init(|app, _, _| focus(app)))
        .plugin(
            tauri_plugin_log::Builder::new()
                .level(log::LevelFilter::Info)
                .build(),
        )
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .setup(setup)
        .invoke_handler(tauri::generate_handler![
            commands::engine_status,
            commands::restart_engine,
            commands::google_client,
            commands::save_google_client,
            commands::list_accounts,
            commands::connect_account,
            commands::cancel_sign_in,
            commands::sign_in_link,
            commands::rename_account,
            commands::remove_account,
            commands::account_storage,
            commands::list_folder,
            commands::create_folder,
            commands::rename_item,
            commands::move_item,
            commands::trash_item,
            commands::upload_file,
            commands::download_item,
            commands::transfer_progress,
            commands::cancel_transfer,
            commands::open_in_browser,
            commands::list_pairs,
            commands::save_pair,
            commands::remove_pair,
            commands::plan_sync,
            commands::cancel_plan,
            commands::start_sync,
            commands::cancel_sync,
            commands::pair_history,
        ])
        .build(tauri::generate_context!())
        .expect("failed to start Binbo");

    app.run(|handle, event| {
        if let RunEvent::Exit = event {
            if let Some(app) = handle.try_state::<App>() {
                async_runtime::block_on(app.engine.shutdown());
            }
        }
    });
}

fn setup(app: &mut tauri::App) -> Result<(), Box<dyn Error>> {
    let data = app.path().app_local_data_dir()?;
    fs::create_dir_all(&data)?;
    let db = Arc::new(Db::open(&data.join("binbo.db"))?);

    // The sidecar is installed next to our own executable.
    let binary = std::env::current_exe()?.with_file_name(platform::current().rclone_file_name());
    let config_path = data.join("rclone.conf");
    let password_path = config_path.clone();
    let (engine, supervisor) = Engine::new(Launch {
        binary,
        config: config_path,
        password: Box::new(move || config::stored_password(&password_path)),
    });

    async_runtime::spawn(supervisor);
    forward_status(app.handle().clone(), &engine);
    let sync = Service::new(db.clone(), engine.clone(), data)?;
    app.manage(App::new(db, engine, sync));
    Ok(())
}

fn forward_status(handle: AppHandle, engine: &Engine) {
    let mut state = engine.subscribe();
    async_runtime::spawn(async move {
        while state.changed().await.is_ok() {
            let status = state.borrow_and_update().status.clone();
            if let Err(error) = handle.emit(ENGINE_EVENT, status) {
                log::warn!("could not report engine status: {error}");
            }
        }
    });
}

fn focus(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
    }
}
