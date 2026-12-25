mod accounts;
pub mod combined;
mod commands;
mod db;
mod desktop;
mod diagnostics;
pub mod drive;
pub mod engine_update;
pub mod error;
pub mod google;
mod identity;
mod koofr;
mod mounts;
mod platform;
mod preferences;
mod preview;
mod problem;
pub mod provider;
mod random;
pub mod rclone;
pub mod sign_in;
pub mod sync;
mod trash;
mod tray;
mod updates;

use std::{error::Error, fs, process, sync::Arc};

use tauri::{async_runtime, Manager, RunEvent};
use tauri_plugin_global_shortcut::ShortcutState;

use crate::{
    commands::App,
    db::Db,
    mounts::Mounts,
    rclone::{
        binaries::Binaries,
        config,
        engine::{Engine, Launch},
    },
    sync::Service,
    updates::Updates,
};

pub fn run() {
    let app = tauri::Builder::default()
        // Must be registered first so a second launch exits before doing any work.
        .plugin(tauri_plugin_single_instance::init(|app, arguments, _| {
            if given(&arguments, platform::DAILY_ARGUMENT) {
                // Binbo is already open, so it only syncs.
                desktop::daily_run(app.clone(), false);
            } else if !given(&arguments, platform::BACKGROUND_ARGUMENT) {
                desktop::show_main(app);
            }
        }))
        .plugin(
            tauri_plugin_log::Builder::new()
                .level(log::LevelFilter::Info)
                .build(),
        )
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, _, event| {
                    if event.state() == ShortcutState::Pressed {
                        desktop::show_main(app);
                    }
                })
                .build(),
        )
        .register_asynchronous_uri_scheme_protocol(preview::SCHEME, preview::handle)
        .setup(start)
        .on_window_event(desktop::window_event)
        .invoke_handler(tauri::generate_handler![
            commands::engine_status,
            commands::restart_engine,
            commands::google_client,
            commands::save_google_client,
            commands::list_accounts,
            commands::connect_account,
            commands::reconnect_account,
            commands::create_combined,
            commands::update_combined,
            commands::identify_account,
            commands::cancel_sign_in,
            commands::sign_in_link,
            commands::rename_account,
            commands::remove_account,
            commands::account_storage,
            commands::list_folder,
            commands::list_everything,
            commands::preview_text,
            commands::create_folder,
            commands::rename_item,
            commands::move_item,
            commands::trash_item,
            commands::list_trash,
            commands::restore_item,
            commands::open_trash_page,
            commands::upload_file,
            commands::download_file,
            commands::download_into,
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
            commands::preferences,
            commands::save_preferences,
            commands::desktop_status,
            commands::set_paused,
            commands::sync_all,
            commands::show_main,
            commands::quit,
            commands::fit_tray,
            commands::hide_tray,
            commands::mount_status,
            commands::mount_drive,
            commands::unmount_drive,
            commands::open_drive,
            commands::open_mount_helper_page,
            commands::open_setup_page,
            commands::open_log_folder,
            commands::diagnostics,
            commands::open_project_page,
            commands::open_service_page,
            commands::check_for_update,
            commands::offered_update,
            commands::install_update,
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

/// A release build has no console, so a failure to start has to be said out loud.
fn start(app: &mut tauri::App) -> Result<(), Box<dyn Error>> {
    if let Err(error) = setup(app) {
        log::error!("could not start: {error}");
        platform::current().show_error(&format!(
            "Binbo could not start.\n\n{error}\n\nIts data and logs are in \
             %LOCALAPPDATA%\\app.binbo.desktop."
        ));
        process::exit(1);
    }
    Ok(())
}

fn setup(app: &mut tauri::App) -> Result<(), Box<dyn Error>> {
    let data = app.path().app_local_data_dir()?;
    fs::create_dir_all(&data)?;
    let db = Arc::new(Db::open(&data.join("binbo.db"))?);

    // The sidecar is installed next to our own executable.
    let installed = std::env::current_exe()?.with_file_name(platform::current().rclone_file_name());
    let config_path = data.join("rclone.conf");
    let password_path = config_path.clone();
    let (engine, supervisor) = Engine::new(Launch {
        // Newer ones go elsewhere, as the installer looks after that folder.
        binaries: Binaries::new(installed, data.join("engine")),
        config: config_path,
        password: Box::new(move || config::stored_password(&password_path)),
    });
    let sign_in_page = data.join("sign-in.html");

    async_runtime::spawn(supervisor);
    let sync = Service::new(db.clone(), engine.clone(), data)?;
    let shortcut = desktop::register_shortcut(app.handle());
    let mounts = Mounts::new(db.clone(), engine.clone());
    let hidden = updates::take_start_hidden(&db);
    app.manage(App::new(db, engine, sync, mounts, shortcut, sign_in_page));
    app.manage(Updates::default());

    let arguments: Vec<String> = std::env::args().collect();
    let daily = given(&arguments, platform::DAILY_ARGUMENT);
    let background = hidden || given(&arguments, platform::BACKGROUND_ARGUMENT);
    desktop::start(app.handle(), background, daily)?;
    if daily {
        desktop::daily_run(app.handle().clone(), true);
    }
    // A development build is not a release to be replaced. An update would also
    // restart Binbo in the middle of a daily run.
    if !cfg!(debug_assertions) && !daily {
        updates::run_schedule(app.handle().clone());
        engine_update::run_schedule(app.handle().clone());
    }
    Ok(())
}

fn given(arguments: &[String], wanted: &str) -> bool {
    arguments.iter().any(|argument| argument == wanted)
}
