//! Keeps Binbo current: looks for a newer release when it starts and once a day, then
//! installs it by itself or asks first. Releases are signed, and the signature is
//! checked before anything runs.

use std::{
    sync::{Mutex, PoisonError},
    time::{Duration, Instant},
};

use tauri::{async_runtime, AppHandle, Emitter, Manager};
use tauri_plugin_notification::NotificationExt;
use tauri_plugin_updater::{Update, UpdaterExt};
use tokio::time::sleep;

use crate::{
    commands::App,
    db::Db,
    desktop,
    error::{Error, Result},
    preferences::Preferences,
};

const OFFER_EVENT: &str = "update://offer";
const TICK: Duration = Duration::from_secs(10 * 60);
const CHECK_EVERY: Duration = Duration::from_secs(24 * 60 * 60);
/// Set before an install, so a Binbo that was out of sight in the tray comes back there.
const HIDDEN_SETTING: &str = "start_hidden";
/// The last version handed to the installer. One that did not take is never retried
/// without being asked, or Binbo could restart over and over.
const TRIED_SETTING: &str = "tried_update";

#[derive(Default)]
pub struct Updates {
    found: Mutex<Option<Update>>,
    /// Held while an install is under way.
    installing: tokio::sync::Mutex<()>,
}

impl Updates {
    fn found(&self) -> Option<Update> {
        self.found
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// Returns whether this is a version not seen before.
    fn keep(&self, update: Option<Update>) -> bool {
        let mut found = self.found.lock().unwrap_or_else(PoisonError::into_inner);
        let new = update.as_ref().map(|update| &update.version);
        let fresh = new.is_some() && new != found.as_ref().map(|update| &update.version);
        *found = update;
        fresh
    }
}

#[derive(Debug, PartialEq, Eq)]
enum Step {
    Install,
    Ask,
    /// It will install by itself once Binbo is idle and out of sight.
    Wait,
}

#[derive(Default)]
struct Situation {
    automatic: bool,
    tried: bool,
    mounted: bool,
    working: bool,
    /// Just started, or hidden in the tray.
    unobtrusive: bool,
}

fn next_step(situation: &Situation) -> Step {
    // Restarting would pull a mounted drive out from under other programs.
    if !situation.automatic || situation.tried || situation.mounted {
        Step::Ask
    } else if situation.working || !situation.unobtrusive {
        Step::Wait
    } else {
        Step::Install
    }
}

/// Asks for the newest release and returns its version if it is newer than this one.
pub async fn check(app: &AppHandle) -> Result<Option<String>> {
    let failed = |error: tauri_plugin_updater::Error| {
        Error::Invalid(format!(
            "Could not check for updates. Check your connection. ({error})"
        ))
    };
    let update = app
        .updater()
        .map_err(failed)?
        .check()
        .await
        .map_err(failed)?;
    let version = update.as_ref().map(|update| update.version.clone());
    let fresh = app.state::<Updates>().keep(update);
    if fresh {
        announce(app).await?;
    }
    Ok(version)
}

/// The version to put in front of the user. None when there is nothing newer, or
/// when it is going to install itself.
pub async fn offer(app: &AppHandle) -> Result<Option<String>> {
    let Some(update) = app.state::<Updates>().found() else {
        return Ok(None);
    };
    let step = next_step(&situation(app, &update, false).await?);
    Ok((step == Step::Ask).then_some(update.version))
}

async fn announce(app: &AppHandle) -> Result<()> {
    let Some(version) = offer(app).await? else {
        return Ok(());
    };
    if let Err(error) = app.emit(OFFER_EVENT, &version) {
        log::warn!("update offer: {error}");
    }
    if desktop::main_is_hidden(app) {
        let shown = app
            .notification()
            .builder()
            .title(format!("Binbo {version} is out"))
            .body("Open Binbo to update.")
            .show();
        if let Err(error) = shown {
            log::warn!("notification: {error}");
        }
    }
    Ok(())
}

async fn situation(app: &AppHandle, update: &Update, starting: bool) -> Result<Situation> {
    let state = app.state::<App>();
    Ok(Situation {
        automatic: Preferences::load(&state.db)?.auto_update,
        tried: state.db.setting(TRIED_SETTING)?.as_ref() == Some(&update.version),
        mounted: state.mounted().await,
        working: state.working(&app.state()).await,
        unobtrusive: starting || desktop::main_is_hidden(app),
    })
}

/// Downloads the newer release and restarts into it.
pub async fn install(app: &AppHandle) -> Result<()> {
    let updates = app.state::<Updates>();
    let Ok(_installing) = updates.installing.try_lock() else {
        return Ok(());
    };
    let Some(update) = updates.found() else {
        return Err(Error::Invalid("There is no update to install.".into()));
    };
    let state = app.state::<App>();
    expect_idle(app).await?;
    let installer = update
        .download(|_, _| {}, || {})
        .await
        .map_err(|error| Error::Invalid(format!("Could not download the update: {error}")))?;
    // Something may have started while it was downloading.
    expect_idle(app).await?;

    state.db.set_setting(TRIED_SETTING, &update.version)?;
    let hidden = desktop::main_is_hidden(app);
    state.db.set_setting(HIDDEN_SETTING, &hidden.to_string())?;
    // The installer replaces rclone too, so it has to have exited.
    state.engine.shutdown().await;
    // On Windows this ends the program when it works.
    if let Err(error) = update.install(installer) {
        log::error!("could not install the update: {error}");
        // A shut down engine does not come back, so start over.
        app.restart();
    }
    Ok(())
}

async fn expect_idle(app: &AppHandle) -> Result<()> {
    if app.state::<App>().working(&app.state()).await {
        return Err(Error::Invalid(
            "A sync, transfer or sign-in is running. Update when it has finished.".into(),
        ));
    }
    Ok(())
}

/// Whether the last run asked to come back hidden. Only answers yes once.
pub fn take_start_hidden(db: &Db) -> bool {
    let hidden = matches!(db.setting(HIDDEN_SETTING), Ok(Some(value)) if value == "true");
    if hidden {
        if let Err(error) = db.set_setting(HIDDEN_SETTING, "false") {
            log::warn!("could not clear {HIDDEN_SETTING}: {error}");
        }
    }
    hidden
}

/// Checks at startup and daily, and installs when that is wanted and nothing is in the way.
pub fn run_schedule(app: AppHandle) {
    async_runtime::spawn(async move {
        let mut checked: Option<Instant> = None;
        let mut starting = true;
        loop {
            // A failed check, say with no network yet, is tried again next tick.
            if checked.is_none_or(|at| at.elapsed() >= CHECK_EVERY) {
                match check(&app).await {
                    Ok(_) => checked = Some(Instant::now()),
                    Err(error) => log::warn!("update check: {error}"),
                }
            }
            if let Err(error) = install_if_due(&app, starting).await {
                log::warn!("automatic update: {error}");
            }
            starting = false;
            sleep(TICK).await;
        }
    });
}

async fn install_if_due(app: &AppHandle, starting: bool) -> Result<()> {
    let Some(update) = app.state::<Updates>().found() else {
        return Ok(());
    };
    if next_step(&situation(app, &update, starting).await?) == Step::Install {
        install(app).await?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ready() -> Situation {
        Situation {
            automatic: true,
            unobtrusive: true,
            ..Situation::default()
        }
    }

    #[test]
    fn installs_by_itself_only_when_nothing_is_in_the_way() {
        assert_eq!(next_step(&ready()), Step::Install);
        let working = Situation {
            working: true,
            ..ready()
        };
        assert_eq!(next_step(&working), Step::Wait);
        let in_use = Situation {
            unobtrusive: false,
            ..ready()
        };
        assert_eq!(next_step(&in_use), Step::Wait);
    }

    #[test]
    fn asks_when_not_automatic_or_not_safe_to_be() {
        let manual = Situation {
            automatic: false,
            ..ready()
        };
        assert_eq!(next_step(&manual), Step::Ask);
        let mounted = Situation {
            mounted: true,
            ..ready()
        };
        assert_eq!(next_step(&mounted), Step::Ask);
        let failed_before = Situation {
            tried: true,
            ..ready()
        };
        assert_eq!(next_step(&failed_before), Step::Ask);
    }
}
