//! Keeps rclone current between releases of Binbo. A new version is fetched by rclone's
//! own updater, which checks its signature, and is then tried out on throwaway folders.
//! Only one that does all Binbo asks of it is ever used on a drive.

use std::{
    fs,
    path::{Path, PathBuf},
    process::Stdio,
    time::{Duration, Instant},
};

use serde_json::{json, Value};
use tauri::{async_runtime, AppHandle, Manager};
use tokio::{
    process::Command,
    sync::{watch, Notify},
    time::{sleep, timeout},
};

use crate::{
    combined::{self, Member, Uploads},
    commands::App,
    desktop,
    drive::{self, Root},
    error::{Error, Result},
    google::Credentials,
    platform, random,
    rclone::{
        binaries::{self, Binaries, Version},
        client::Client,
        engine::{Engine, Launch, Status},
    },
    sign_in::{self, Popup, View},
    sync::{
        plan::{self, Action},
        run::{Approval, Control, Progress, Run},
        Mode, Outcome, Schedule, Settings,
    },
};

/// Leaves the start of Binbo to what the user came for.
const START_DELAY: Duration = Duration::from_secs(60);
const TICK: Duration = Duration::from_secs(10 * 60);
const CHECK_EVERY: Duration = Duration::from_secs(24 * 60 * 60);
/// A bad release is usually followed by a corrected one within days.
const SETTLING_DAYS: f64 = 7.0;

const CHECK_TIMEOUT: Duration = Duration::from_secs(60);
const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(30 * 60);
const TRIAL_TIMEOUT: Duration = Duration::from_secs(3 * 60);
const TRIAL_FOLDER: &str = "trial";
const TRIAL_TEXT: &str = "The quick brown fox";

/// What Binbo sets for each service. rclone would ignore one it no longer knows.
const OPTIONS: [(&str, &[&str]); 6] = [
    ("drive", &["client_id", "client_secret", "scope", "token"]),
    ("mega", &["user", "pass", "2fa", "session_id", "master_key"]),
    ("koofr", &["provider", "user", "password"]),
    ("b2", &["account", "key", "hard_delete"]),
    ("alias", &["remote"]),
    ("union", &["upstreams", "create_policy", "search_policy"]),
];

/// Looks for a newer rclone once a day, and switches to it when nobody would notice.
pub fn run_schedule(app: AppHandle) {
    async_runtime::spawn(async move {
        sleep(START_DELAY).await;
        let mut checked: Option<Instant> = None;
        loop {
            if checked.is_none_or(|at| at.elapsed() >= CHECK_EVERY) {
                match find(&app).await {
                    Ok(found) => {
                        // A download that fails waits a day, so a bad line is not kept busy.
                        checked = Some(Instant::now());
                        if let Some(version) = found {
                            if let Err(error) = get(&app, version).await {
                                log::warn!("rclone {version}: {error}");
                            }
                        }
                    }
                    Err(error) => log::warn!("rclone update check: {error}"),
                }
            }
            switch_if_idle(&app).await;
            sleep(TICK).await;
        }
    });
}

async fn find(app: &AppHandle) -> Result<Option<Version>> {
    let state = app.state::<App>();
    let binaries = state.engine.binaries();
    let latest = latest(binaries).await?;
    let age = state.db.days_since(&latest.released)?.unwrap_or(0.0);
    let wanted = age >= SETTLING_DAYS && binaries.wants(latest.version).await?;
    Ok(wanted.then_some(latest.version))
}

async fn get(app: &AppHandle, version: Version) -> Result<()> {
    let state = app.state::<App>();
    let binaries = state.engine.binaries();
    let folder = download(binaries, version).await?;
    // The trial opens a sign-in, and there can only be one at a time.
    let sign_in = state.sign_ins.begin()?;
    let result = settle(binaries, version, &folder).await;
    drop(sign_in);
    result
}

/// The engine is only away for a moment, but that would cut off anything under way.
/// Otherwise the next start of Binbo picks the new one up.
async fn switch_if_idle(app: &AppHandle) {
    let state = app.state::<App>();
    if state.engine.binaries().has_newer().await
        && desktop::main_is_hidden(app)
        && !state.working(&app.state()).await
        && !state.mounted().await
    {
        state.engine.restart().await;
    }
}

#[derive(Debug, PartialEq)]
pub struct Latest {
    pub version: Version,
    /// Like 2026-12-09.
    pub released: String,
}

/// Asks rclone's site for the newest stable release. The installed rclone does the
/// asking, so what it prints is known.
pub async fn latest(binaries: &Binaries) -> Result<Latest> {
    let mut command = updater(binaries.installed());
    command.arg("--check");
    let text = output(command, CHECK_TIMEOUT).await?;
    parse_latest(&text)
        .ok_or_else(|| Error::Rclone("could not tell which version is newest".into()))
}

fn parse_latest(text: &str) -> Option<Latest> {
    let line = text
        .lines()
        .find_map(|line| line.trim().strip_prefix("latest:"))?;
    let (version, released) = line.split_once("(released ")?;
    Some(Latest {
        version: Version::parse(version)?,
        released: released.trim().trim_end_matches(')').to_owned(),
    })
}

/// Fetches a version into a folder of its own, and returns that folder.
pub async fn download(binaries: &Binaries, version: Version) -> Result<PathBuf> {
    let folder = binaries
        .downloads()
        .ok_or_else(|| Error::Invalid("There is nowhere to keep another rclone.".into()))?
        .join(TRIAL_FOLDER);
    clear(&folder)?;
    fs::create_dir_all(&folder)?;
    let mut command = updater(binaries.installed());
    command
        .args(["--stable", "--version", &version.to_string(), "--output"])
        .arg(candidate(&folder));
    output(command, DOWNLOAD_TIMEOUT).await?;
    Ok(folder)
}

/// Keeps the downloaded version if it passes the trial, and never tries it again if not.
pub async fn settle(binaries: &Binaries, version: Version, folder: &Path) -> Result<()> {
    let binary = candidate(folder);
    let verdict = match binaries::version_of(&binary).await {
        Ok(found) if found == version => try_out(&binary, folder).await,
        Ok(found) => Err(Error::Rclone(format!("turned out to be {found}"))),
        Err(error) => Err(error),
    };
    match &verdict {
        Ok(()) => {
            binaries.accept(version, &binary)?;
            log::info!("rclone {version} is ready to use");
        }
        Err(_) => binaries.reject(version)?,
    }
    if let Err(error) = clear(folder) {
        log::warn!("could not clear the trial folder: {error}");
    }
    verdict
}

fn candidate(folder: &Path) -> PathBuf {
    folder.join(platform::current().rclone_file_name())
}

fn clear(folder: &Path) -> Result<()> {
    match fs::remove_dir_all(folder) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(error.into()),
        _ => Ok(()),
    }
}

fn updater(binary: &Path) -> Command {
    let mut command = binaries::plain_command(binary);
    command.arg("selfupdate");
    command
}

async fn output(mut command: Command, limit: Duration) -> Result<String> {
    command.stdout(Stdio::piped()).stderr(Stdio::piped());
    let child = command.spawn()?;
    platform::current().bind_to_lifetime(&child)?;
    let output = timeout(limit, child.wait_with_output())
        .await
        .map_err(|_| Error::Rclone("the update took too long".into()))??;
    if !output.status.success() {
        let log = String::from_utf8_lossy(&output.stderr);
        let last = log.lines().last().unwrap_or("the update failed");
        return Err(Error::Rclone(last.to_owned()));
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

/// Puts an rclone through what Binbo does, with folders in `folder` for drives.
pub async fn try_out(binary: &Path, folder: &Path) -> Result<()> {
    let password = random::hex::<16>()?;
    let (engine, supervisor) = Engine::new(Launch {
        binaries: Binaries::only(binary.to_owned()),
        config: folder.join("rclone.conf"),
        password: Box::new(move || Ok(password.clone())),
    });
    let supervisor = async_runtime::spawn(supervisor);
    let verdict = timeout(TRIAL_TIMEOUT, exercise(&engine, folder))
        .await
        .unwrap_or_else(|_| Err(Error::Rclone("the trial took too long".into())));
    engine.shutdown().await;
    let _ = supervisor.await;
    verdict
}

async fn exercise(engine: &Engine, folder: &Path) -> Result<()> {
    expect_ready(engine).await?;
    let client = engine.client()?;
    expect_services(&client).await?;
    try_files(&client, folder).await?;
    try_sync(engine, folder, Mode::OneWayUp).await?;
    try_sync(engine, folder, Mode::TwoWay).await?;
    try_sign_in(engine, folder).await
}

fn expect(met: bool, what: &str) -> Result<()> {
    if met {
        Ok(())
    } else {
        Err(Error::Rclone(format!("failed the trial: {what}")))
    }
}

async fn expect_ready(engine: &Engine) -> Result<()> {
    let mut state = engine.subscribe();
    let settled = state
        .wait_for(|state| matches!(state.status, Status::Ready { .. } | Status::Failed { .. }))
        .await
        .map_err(|_| Error::EngineUnavailable)?;
    expect(matches!(settled.status, Status::Ready { .. }), "starting")
}

async fn expect_services(client: &Client) -> Result<()> {
    let reply: Value = client.call("config/providers", json!({})).await?;
    let named = |list: &Value, name: &str| {
        list.as_array()
            .and_then(|list| list.iter().find(|item| item["Name"] == name).cloned())
    };
    for (service, options) in OPTIONS {
        let found = named(&reply["providers"], service);
        let complete = found.is_some_and(|found| {
            options
                .iter()
                .all(|option| named(&found["Options"], option).is_some())
        });
        expect(complete, &format!("settings for {service}"))?;
    }
    let reply: Value = client.call("mount/types", json!({})).await?;
    let mounts = reply["mountTypes"].as_array();
    expect(mounts.is_some_and(|types| !types.is_empty()), "mounting")
}

/// Works on two folders shown as one drive, the way the drives screen does.
async fn try_files(client: &Client, folder: &Path) -> Result<()> {
    let source = folder.join("note.txt");
    fs::write(&source, TRIAL_TEXT)?;
    let mut members = Vec::new();
    for id in 1..=2 {
        let path = folder.join(format!("files {id}"));
        fs::create_dir_all(&path)?;
        members.push(Member {
            id,
            name: format!("Trial {id}"),
            root: Root::local(&path),
        });
    }
    let root = Root::combined(members.iter().map(|member| member.root.clone()));

    combined::create_folder(client, &members, "", "Letters").await?;
    let upload = Uploads::default()
        .start(client, &members, "Letters", &source)
        .await?;
    let progress = loop {
        let progress = drive::progress(client, upload.job).await?;
        if progress.finished {
            break progress;
        }
        sleep(Duration::from_millis(100)).await;
    };
    expect(progress.success, "uploading")?;

    let listing = combined::list(client, &members, "Letters").await?;
    expect(
        listing.missing.is_empty()
            && listing.entries.len() == 1
            && listing.entries[0].entry.name == upload.name,
        "listing a folder",
    )?;
    let path = format!("Letters/{}", upload.name);
    let part = drive::read(client, &root, &path, 0, 1024).await?;
    expect(part.bytes == TRIAL_TEXT.as_bytes(), "reading a file")?;
    drive::storage(client, &root).await.map(|_| ())
}

/// Plans and runs a sync, then expects nothing to be left to do.
async fn try_sync(engine: &Engine, folder: &Path, mode: Mode) -> Result<()> {
    let folder = folder.join(match mode {
        Mode::TwoWay => "two way",
        _ => "one way",
    });
    let (local, remote, state) = (
        folder.join("pc"),
        folder.join("drive"),
        folder.join("state"),
    );
    for path in [local.join("sub"), remote.join("Pair"), state.clone()] {
        fs::create_dir_all(path)?;
    }
    fs::write(local.join("sub").join("from pc.txt"), TRIAL_TEXT)?;
    let mut expected = 1;
    if mode == Mode::TwoWay {
        fs::write(remote.join("Pair").join("from drive.txt"), TRIAL_TEXT)?;
        expected = 2;
    }

    let drive = Root::local(&remote);
    let settings = Settings {
        account_id: 1,
        local_path: local.display().to_string(),
        remote_path: "Pair".into(),
        mode,
        skip_gdocs: true,
        schedule: Schedule::Manual,
    };
    let plan = plan::build(engine, &drive, &settings, 100, Some(&state), &|_| {}).await?;
    expect(
        plan.totals(Action::Add).files == expected && plan.changes.len() as u64 == expected,
        "planning a sync",
    )?;

    let approval = Approval::Reviewed(plan);
    let (progress, _seen) = watch::channel(Progress::default());
    let (_keep_cancel, cancel) = watch::channel(false);
    let (_keep_paused, paused) = watch::channel(false);
    let report = Run {
        engine,
        drive: &drive,
        settings: &settings,
        approval: &approval,
        transfers: 4,
        upload_limit_mb: 0,
        state: &state,
    }
    .execute(&progress, Control { cancel, paused })
    .await;
    let arrived = fs::read(remote.join("Pair").join("sub").join("from pc.txt"));
    expect(
        report.status == Outcome::Ok
            && report.files_added == expected
            && arrived.is_ok_and(|bytes| bytes == TRIAL_TEXT.as_bytes()),
        "syncing",
    )?;
    let after = plan::build(engine, &drive, &settings, 100, Some(&state), &|_| {}).await?;
    expect(after.is_empty(), "finding a synced folder in order")
}

/// Goes as far as the address to sign in at, then gives up.
async fn try_sign_in(engine: &Engine, folder: &Path) -> Result<()> {
    let cancel = Notify::new();
    let page = folder.join("sign-in.html");
    let show = |_: &str| -> Option<Box<dyn Popup>> {
        cancel.notify_one();
        None
    };
    let view = View {
        page: &page,
        show: &show,
        cancel: &cancel,
    };
    let client = Credentials {
        id: "trial.apps.googleusercontent.com".into(),
        secret: "trial".into(),
    };
    let result = sign_in::authorize(engine, &client, &view).await;
    expect(matches!(result, Err(Error::Cancelled)), "signing in")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_what_the_updater_prints() {
        let text = "yours:  1.76.1       \n\
                    latest: 1.77.0                                   (released 2027-02-18)\n\
                    beta:   1.78.0-beta.1.abc                        (released 2027-03-01)\n\
                    \x20 upgrade: https://beta.rclone.org/v1.78.0-beta.1.abc\n";
        let latest = parse_latest(text).unwrap();
        assert_eq!(latest.version, Version::parse("1.77.0").unwrap());
        assert_eq!(latest.released, "2027-02-18");
        assert_eq!(parse_latest("yours: 1.76.1"), None);
    }
}
