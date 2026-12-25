//! How Binbo behaves as a desktop program: its windows, tray, notifications and
//! global shortcut, and the clock behind scheduled checks.

use std::time::Duration;

use tauri::{
    async_runtime, AppHandle, Emitter, Manager, Theme, WebviewWindow, Window, WindowEvent,
};
use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Modifiers, Shortcut};
use tauri_plugin_notification::NotificationExt;
use tauri_plugin_opener::OpenerExt;
use tokio::{
    sync::broadcast::error::RecvError,
    time::{sleep, timeout},
};

use crate::{
    commands::App,
    error::Result,
    platform::{self, Area},
    preferences::{Preferences, ThemeChoice},
    rclone::engine::Status,
    sign_in::Popup,
    sync::{Event, Pair},
    tray::{self, Badge},
};

pub const MAIN: &str = "main";
const ENGINE_EVENT: &str = "engine://status";
const SYNC_EVENT: &str = "sync://changed";
const CHECKING_EVENT: &str = "sync://checking";
const MOUNTS_EVENT: &str = "mounts://changed";
const PREFERENCES_EVENT: &str = "preferences://changed";
const NAVIGATE_EVENT: &str = "navigate";
const SCHEDULE_TICK: Duration = Duration::from_secs(60);
/// How long the daily run waits for the engine to start.
const ENGINE_WAIT: Duration = Duration::from_secs(300);

pub fn start(app: &AppHandle, background: bool, daily: bool) -> Result<()> {
    let state = app.state::<App>();
    let preferences = Preferences::load(&state.db)?;

    log_failure("tray", tray::create(app));
    apply(app, &preferences);
    if preferences.start_with_windows {
        // The program may have moved since the switch was flipped.
        log_failure("autostart", platform::current().set_autostart(true));
    }
    if preferences.daily_run {
        let at = Some(preferences.daily_run_at);
        log_failure("daily run", platform::current().set_daily_run(at));
    }
    refresh_badge(app);

    forward_engine(app.clone());
    forward_sync(app.clone());
    run_schedule(app.clone());

    if !(daily || background && preferences.keep_in_tray) {
        show_main(app);
    } else if let Some(window) = app.get_webview_window(MAIN) {
        log_failure("hiding the window", conceal(&window));
    }
    Ok(())
}

/// Syncs the pairs for the daily run. With `then_quit`, Binbo closes afterwards,
/// unless it was opened meanwhile or a pair needs the user.
pub fn daily_run(app: AppHandle, then_quit: bool) {
    async_runtime::spawn(async move {
        let mut engine = app.state::<App>().engine.subscribe();
        // Only whether it got there is kept, as the state itself is borrowed.
        let ready = matches!(
            timeout(
                ENGINE_WAIT,
                engine.wait_for(|state| matches!(state.status, Status::Ready { .. })),
            )
            .await,
            Ok(Ok(_))
        );
        let fine = ready
            && app
                .state::<App>()
                .sync
                .run_daily()
                .await
                .unwrap_or_else(|error| {
                    log::error!("daily run: {error}");
                    false
                });
        if !then_quit || !main_is_hidden(&app) {
            return;
        }
        if fine {
            app.exit(0);
        } else {
            show_section(&app, "sync");
        }
    });
}

/// Ctrl Alt B opens Binbo from anywhere. Another program may already hold it.
pub fn register_shortcut(app: &AppHandle) -> bool {
    let shortcut = Shortcut::new(Some(Modifiers::CONTROL | Modifiers::ALT), Code::KeyB);
    match app.global_shortcut().register(shortcut) {
        Ok(()) => true,
        Err(error) => {
            log::warn!("Ctrl Alt B is not available: {error}");
            false
        }
    }
}

pub fn main_is_hidden(app: &AppHandle) -> bool {
    app.get_webview_window(MAIN)
        .is_some_and(|window| !window.is_visible().unwrap_or(true))
}

pub fn show_main(app: &AppHandle) {
    tray::hide(app);
    if let Some(window) = app.get_webview_window(MAIN) {
        let _ = window.unminimize();
        let _ = reveal(&window);
        let _ = window.set_focus();
    }
}

/// Shows a Google sign-in in a small window over Binbo, or failing that in the
/// browser as usual.
pub fn show_sign_in(app: &AppHandle, link: &str) -> Option<Box<dyn Popup>> {
    let popup = main_area(app).and_then(|over| platform::current().open_popup(link, over));
    if popup.is_none() {
        // The screen also spells the address out, should this fail.
        if app.opener().open_url(link, None::<&str>).is_err() {
            log::warn!("could not open the browser for a sign-in");
        }
    }
    popup
}

/// Where the main window is on screen.
fn main_area(app: &AppHandle) -> Option<Area> {
    let window = app.get_webview_window(MAIN)?;
    let position = window.outer_position().ok()?;
    let size = window.outer_size().ok()?;
    Some(Area {
        x: position.x,
        y: position.y,
        width: size.width as i32,
        height: size.height as i32,
        scale: window.scale_factor().ok()?,
    })
}

/// Hides a window and its page. WebView2 does not notice a hidden window by
/// itself, so the page would carry on polling as if it were in view.
pub fn conceal(window: &WebviewWindow) -> tauri::Result<()> {
    window.hide()?;
    window.as_ref().hide()
}

pub fn reveal(window: &WebviewWindow) -> tauri::Result<()> {
    window.as_ref().show()?;
    window.show()
}

/// Opens the main window on one of its sections.
pub fn show_section(app: &AppHandle, section: &str) {
    show_main(app);
    log_failure("navigation", app.emit(NAVIGATE_EVENT, section));
}

pub fn window_event(window: &Window, event: &WindowEvent) {
    let app = window.app_handle();
    match (window.label(), event) {
        (MAIN, WindowEvent::CloseRequested { api, .. }) => {
            api.prevent_close();
            if hides_on_close(app) {
                if let Some(window) = app.get_webview_window(MAIN) {
                    log_failure("hiding the window", conceal(&window));
                }
            } else {
                app.exit(0);
            }
        }
        (tray::LABEL, WindowEvent::CloseRequested { api, .. }) => {
            api.prevent_close();
            tray::hide(app);
        }
        (tray::LABEL, WindowEvent::Focused(false)) => tray::hide(app),
        _ => {}
    }
}

/// Saves new preferences and puts them into effect.
pub fn change_preferences(app: &AppHandle, new: &Preferences) -> Result<()> {
    let state = app.state::<App>();
    let old = Preferences::load(&state.db)?;
    new.save(&state.db)?;
    if new.start_with_windows != old.start_with_windows {
        if let Err(error) = platform::current().set_autostart(new.start_with_windows) {
            old.save(&state.db)?;
            return Err(error);
        }
    }
    if (new.daily_run, new.daily_run_at) != (old.daily_run, old.daily_run_at) {
        let at = new.daily_run.then_some(new.daily_run_at);
        if let Err(error) = platform::current().set_daily_run(at) {
            old.save(&state.db)?;
            return Err(error);
        }
    }
    apply(app, new);
    log_failure("preferences", app.emit(PREFERENCES_EVENT, new));
    Ok(())
}

fn apply(app: &AppHandle, preferences: &Preferences) {
    app.set_theme(match preferences.theme {
        ThemeChoice::System => None,
        ThemeChoice::Light => Some(Theme::Light),
        ThemeChoice::Dark => Some(Theme::Dark),
    });
    log_failure("tray", tray::set_visible(app, preferences.keep_in_tray));
    limit_uploads(app.clone(), preferences.upload_limit_mb);
}

fn limit_uploads(app: AppHandle, megabytes: u64) {
    async_runtime::spawn(async move {
        // Without an engine there is nothing to limit; it is applied when one is ready.
        if let Ok(client) = app.state::<App>().engine.client() {
            log_failure("upload limit", client.limit_uploads(megabytes).await);
        }
    });
}

fn hides_on_close(app: &AppHandle) -> bool {
    Preferences::load(&app.state::<App>().db)
        .map(|preferences| preferences.keep_in_tray && preferences.close_to_tray)
        .unwrap_or(false)
}

fn refresh_badge(app: &AppHandle) {
    let state = app.state::<App>();
    let failed = matches!(state.engine.status(), Status::Failed { .. });
    match state.sync.pairs() {
        Ok(pairs) => {
            let badge = Badge::of(state.sync.paused(), failed, &pairs);
            log_failure("tray badge", tray::show_badge(app, badge, &pairs));
        }
        Err(error) => log::warn!("tray badge: {error}"),
    }
}

fn forward_engine(app: AppHandle) {
    let mut state = app.state::<App>().engine.subscribe();
    async_runtime::spawn(async move {
        loop {
            let status = state.borrow_and_update().status.clone();
            if matches!(status, Status::Ready { .. }) {
                match Preferences::load(&app.state::<App>().db) {
                    Ok(preferences) => limit_uploads(app.clone(), preferences.upload_limit_mb),
                    Err(error) => log::warn!("upload limit: {error}"),
                }
                restore_mounts(app.clone());
            }
            refresh_badge(&app);
            log_failure("engine status", app.emit(ENGINE_EVENT, status));
            if state.changed().await.is_err() {
                break;
            }
        }
    });
}

/// Drives are unmounted when the engine stops, so each new one mounts them again.
fn restore_mounts(app: AppHandle) {
    async_runtime::spawn(async move {
        log_failure("mounting", app.state::<App>().mounts.restore().await);
        log_failure("mount status", app.emit(MOUNTS_EVENT, ()));
    });
}

fn forward_sync(app: AppHandle) {
    let mut events = app.state::<App>().sync.subscribe();
    async_runtime::spawn(async move {
        loop {
            match events.recv().await {
                Ok(Event::NeedsReview(pair)) => notify_review(&app, &pair),
                Ok(Event::Checking { looked, expected }) => {
                    let check = serde_json::json!({ "looked": looked, "expected": expected });
                    log_failure("check progress", app.emit(CHECKING_EVENT, check));
                }
                Ok(Event::Changed) | Err(RecvError::Lagged(_)) => {
                    refresh_badge(&app);
                    log_failure("sync status", app.emit(SYNC_EVENT, ()));
                }
                Err(RecvError::Closed) => break,
            }
        }
    });
}

fn notify_review(app: &AppHandle, pair: &Pair) {
    let wanted = Preferences::load(&app.state::<App>().db)
        .is_ok_and(|preferences| preferences.notify_on_review);
    if wanted {
        let shown = app
            .notification()
            .builder()
            .title("A sync needs your review")
            .body(format!("{} is waiting in Binbo.", pair.settings.local_path))
            .show();
        log_failure("notification", shown);
    }
}

fn run_schedule(app: AppHandle) {
    let sync = app.state::<App>().sync.clone();
    async_runtime::spawn(async move {
        loop {
            sleep(SCHEDULE_TICK).await;
            sync.run_due().await;
        }
    });
}

fn log_failure<E: std::fmt::Display>(what: &str, result: std::result::Result<(), E>) {
    if let Err(error) = result {
        log::warn!("{what}: {error}");
    }
}
