//! Keeps one `rclone rcd` process alive on a random localhost port.

use std::{
    collections::VecDeque,
    env,
    future::Future,
    path::PathBuf,
    process::Stdio,
    sync::Arc,
    time::{Duration, Instant},
};

use serde::Serialize;
use tokio::{
    io::{AsyncBufReadExt, BufReader, Lines},
    process::{Child, ChildStderr, Command},
    sync::{mpsc, oneshot, watch},
    time::{sleep, timeout},
};

use super::{binaries::Binaries, client::Client, config};
use crate::{
    error::{Error, Result},
    platform,
    problem::redact,
    random,
};

const STARTUP_TIMEOUT: Duration = Duration::from_secs(15);
const QUIT_TIMEOUT: Duration = Duration::from_secs(3);
const CRASH_WINDOW: Duration = Duration::from_secs(60);
const MAX_CRASHES: usize = 5;
/// By then a downloaded rclone has had its chance.
const CRASHES_BEFORE_FALLBACK: usize = 3;

const SERVING_PREFIX: &str = "Serving remote control on ";

pub type PasswordSource = Box<dyn Fn() -> Result<String> + Send + Sync>;

pub struct Launch {
    pub binaries: Binaries,
    pub config: PathBuf,
    pub password: PasswordSource,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(
    tag = "state",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum Status {
    Starting,
    Ready {
        version: String,
        /// Why the previous process died, when this one is a replacement.
        recovered_from: Option<String>,
    },
    Restarting {
        reason: String,
    },
    Failed {
        reason: String,
    },
    Stopped,
}

#[derive(Clone)]
pub struct State {
    pub status: Status,
    client: Option<Client>,
}

enum Control {
    Restart,
    Shutdown(oneshot::Sender<()>),
}

#[derive(Clone)]
pub struct Engine {
    launch: Arc<Launch>,
    state: watch::Receiver<State>,
    control: mpsc::Sender<Control>,
}

impl Engine {
    /// Returns the handle and the supervisor, which the caller must spawn.
    pub fn new(launch: Launch) -> (Self, impl Future<Output = ()>) {
        let (state_sender, state) = watch::channel(State {
            status: Status::Starting,
            client: None,
        });
        let (control, commands) = mpsc::channel(4);
        let launch = Arc::new(launch);
        let supervisor = supervise(launch.clone(), state_sender, commands);
        let engine = Self {
            launch,
            state,
            control,
        };
        (engine, supervisor)
    }

    pub fn client(&self) -> Result<Client> {
        self.state
            .borrow()
            .client
            .clone()
            .ok_or(Error::EngineUnavailable)
    }

    /// A one-off rclone command against the same config, for output the daemon
    /// cannot report. The caller spawns it and ties it to our lifetime.
    pub fn command(&self) -> Result<Command> {
        isolated_command(&self.launch, &(self.launch.password)()?)
    }

    pub fn binaries(&self) -> &Binaries {
        &self.launch.binaries
    }

    pub fn status(&self) -> Status {
        self.state.borrow().status.clone()
    }

    pub fn subscribe(&self) -> watch::Receiver<State> {
        self.state.clone()
    }

    pub async fn restart(&self) {
        let _ = self.control.send(Control::Restart).await;
    }

    /// Stops rclone and waits for it to exit.
    pub async fn shutdown(&self) {
        let (done, finished) = oneshot::channel();
        if self.control.send(Control::Shutdown(done)).await.is_ok() {
            let _ = finished.await;
        }
    }
}

enum Next {
    Respawn,
    Crashed(String),
    Quit(Option<oneshot::Sender<()>>),
}

async fn supervise(
    launch: Arc<Launch>,
    state: watch::Sender<State>,
    mut commands: mpsc::Receiver<Control>,
) {
    let publish = |status: Status, client: Option<Client>| {
        log::info!("sync engine: {status:?}");
        state.send_replace(State { status, client });
    };
    let mut crashes: VecDeque<Instant> = VecDeque::new();
    let mut recovered_from: Option<String> = None;

    loop {
        let next = match Process::spawn(&launch).await {
            Ok(mut process) => {
                publish(
                    Status::Ready {
                        version: process.version.clone(),
                        recovered_from: recovered_from.take(),
                    },
                    Some(process.client.clone()),
                );
                tokio::select! {
                    exit = process.child.wait() => Next::Crashed(match exit {
                        Ok(status) => format!("rclone stopped unexpectedly ({status})"),
                        Err(error) => format!("lost track of rclone: {error}"),
                    }),
                    command = commands.recv() => {
                        publish(Status::Starting, None);
                        process.stop().await;
                        match command {
                            Some(Control::Restart) => Next::Respawn,
                            Some(Control::Shutdown(done)) => Next::Quit(Some(done)),
                            None => Next::Quit(None),
                        }
                    }
                }
            }
            Err(error) => Next::Crashed(error.to_string()),
        };

        let wait = match next {
            Next::Respawn => continue,
            Next::Quit(done) => {
                publish(Status::Stopped, None);
                if let Some(done) = done {
                    let _ = done.send(());
                }
                return;
            }
            Next::Crashed(reason) => {
                let now = Instant::now();
                crashes.push_back(now);
                crashes.retain(|at| now.duration_since(*at) < CRASH_WINDOW);
                if crashes.len() == CRASHES_BEFORE_FALLBACK && launch.binaries.give_up_current() {
                    crashes.clear();
                }
                if crashes.len() >= MAX_CRASHES {
                    publish(Status::Failed { reason }, None);
                    None
                } else {
                    publish(
                        Status::Restarting {
                            reason: reason.clone(),
                        },
                        None,
                    );
                    recovered_from = Some(reason);
                    Some(Duration::from_millis(500) * crashes.len() as u32)
                }
            }
        };

        // Back off before respawning, or wait for the user after repeated failures.
        let command = match wait {
            Some(delay) => tokio::select! {
                () = sleep(delay) => continue,
                command = commands.recv() => command,
            },
            None => commands.recv().await,
        };
        match command {
            Some(Control::Restart) => {
                crashes.clear();
                publish(Status::Starting, None);
            }
            Some(Control::Shutdown(done)) => {
                publish(Status::Stopped, None);
                let _ = done.send(());
                return;
            }
            None => return,
        }
    }
}

/// rclone leaves 100 ms between calls to Google, which has many small files queue up.
/// It still backs off when Google asks. Larger chunks mean fewer stops in a large file.
const GOOGLE_PACE: [&str; 3] = [
    "--drive-pacer-min-sleep=10ms",
    "--drive-pacer-burst=200",
    "--drive-chunk-size=16M",
];

/// Koofr turns away faster bursts, and rclone takes that for a failure. The numbers
/// are the ones Koofr recommends.
const REQUEST_LIMIT: [&str; 2] = ["--tpslimit=40", "--tpslimit-burst=1"];

struct Process {
    child: Child,
    client: Client,
    version: String,
}

impl Process {
    async fn spawn(launch: &Launch) -> Result<Self> {
        let binary = launch.binaries.choose().await;
        let password = (launch.password)()?;
        config::ensure_encrypted(&binary, &launch.config, &password).await?;

        let user = random::hex::<16>()?;
        let secret = random::hex::<32>()?;
        let platform = platform::current();

        let mut command = isolated_command(launch, &password)?;
        command
            .arg("rcd")
            .args(["--rc-addr", "127.0.0.1:0"])
            .args(["--rc-job-expire-duration", "24h"])
            // Lets a file be read for preview, behind the same password.
            .arg("--rc-serve")
            // Through the environment so they stay out of process listings.
            .env("RCLONE_RC_USER", &user)
            .env("RCLONE_RC_PASS", &secret);

        let mut child = command.spawn()?;
        platform.bind_to_lifetime(&child)?;
        let stderr = child
            .stderr
            .take()
            .ok_or_else(|| Error::Rclone("no log output".into()))?;
        let mut lines = BufReader::new(stderr).lines();

        let url = timeout(STARTUP_TIMEOUT, serving_url(&mut lines))
            .await
            .map_err(|_| Error::Rclone("timed out while starting".into()))??;
        tokio::spawn(drain(lines));

        let client = Client::new(url, user, secret)?;
        let version = client.version().await?;
        Ok(Self {
            child,
            client,
            version,
        })
    }

    async fn stop(&mut self) {
        let unmount = self
            .client
            .call::<serde_json::Value>("mount/unmountall", serde_json::json!({}));
        let _ = timeout(QUIT_TIMEOUT, unmount).await;
        let quit = self
            .client
            .call::<serde_json::Value>("core/quit", serde_json::json!({}));
        let _ = timeout(QUIT_TIMEOUT, quit).await;
        if timeout(QUIT_TIMEOUT, self.child.wait()).await.is_err() {
            let _ = self.child.kill().await;
        }
    }
}

fn isolated_command(launch: &Launch, password: &str) -> Result<Command> {
    let mut command = Command::new(launch.binaries.current());
    command
        .arg("--config")
        .arg(&launch.config)
        // Files on their way to a mounted drive wait here.
        .arg("--cache-dir")
        .arg(launch.config.with_file_name("cache"))
        .args(["--ask-password=false", "--drive-use-trash=true"])
        .args(GOOGLE_PACE)
        .args(REQUEST_LIMIT);
    without_rclone_settings(&mut command);
    command
        .env("RCLONE_CONFIG_PASS", password)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    platform::current().prepare_child(&mut command);
    Ok(command)
}

/// Settings from the user's own rclone setup must not leak into ours.
pub(super) fn without_rclone_settings(command: &mut Command) {
    for (name, _) in env::vars_os() {
        if name.to_string_lossy().starts_with("RCLONE_") {
            command.env_remove(name);
        }
    }
}

/// Reads startup output until rclone announces the port it picked.
async fn serving_url(lines: &mut Lines<BufReader<ChildStderr>>) -> Result<String> {
    let mut last = String::new();
    while let Some(line) = lines.next_line().await? {
        if let Some(url) = parse_serving_url(&line) {
            return Ok(url.to_owned());
        }
        last = line;
    }
    Err(Error::Rclone(format!(
        "exited during startup: {}",
        redact(&last)
    )))
}

fn parse_serving_url(line: &str) -> Option<&str> {
    let (_, url) = line.split_once(SERVING_PREFIX)?;
    let url = url.trim();
    url.starts_with("http://127.0.0.1:").then_some(url)
}

/// rclone's stderr has to be read for as long as it runs, or it blocks.
async fn drain(mut lines: Lines<BufReader<ChildStderr>>) {
    while let Ok(Some(line)) = lines.next_line().await {
        if line.contains(" ERROR ") || line.contains(" CRITICAL") {
            log::warn!("rclone: {}", redact(&line));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_port_rclone_picked() {
        let line = "2026/12/04 08:41:09 NOTICE: Serving remote control on http://127.0.0.1:59803/";
        assert_eq!(parse_serving_url(line), Some("http://127.0.0.1:59803/"));
    }

    #[test]
    fn refuses_a_non_loopback_address() {
        let line = "NOTICE: Serving remote control on http://0.0.0.0:5572/";
        assert_eq!(parse_serving_url(line), None);
    }
}
