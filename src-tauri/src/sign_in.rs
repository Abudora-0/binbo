//! Signing in through the browser. rclone runs the exchange as a process of its own and hands back
//! the token, which leaves Binbo to decide where the sign-in is shown.

use std::{fs, path::Path, process::Stdio, time::Duration};

use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, BufReader},
    sync::Notify,
    time::{interval, sleep, Instant},
};

use crate::{
    error::{Error, Result},
    google::Credentials,
    platform,
    provider::Provider,
    rclone::engine::Engine,
};

const LINK_PREFIX: &str = "http://127.0.0.1:53682/auth?";
const TOKEN_START: &str = "Paste the following into your remote machine --->";
const TOKEN_END: &str = "<---End paste";
const FAILURE_MARK: &str = "Fatal error: ";

const TIMEOUT: Duration = Duration::from_secs(5 * 60);
const WATCH_INTERVAL: Duration = Duration::from_millis(500);
/// rclone may still be fetching the token when the user closes the window, so
/// only a window that stays closed this long counts as giving up.
const CLOSED_GRACE: Duration = Duration::from_secs(5);
/// How long the closing page stays up to be read.
const DONE_PAUSE: Duration = Duration::from_millis(1500);

/// The page rclone ends a sign-in on, and the title it has when that went well.
const PAGE: &str = include_str!("sign_in_page.html");
const DONE_TITLE: &str = "Binbo is connected";

/// What has become of a window opened for a sign-in.
pub enum Window {
    /// Not found on screen, so nothing is known about it.
    Unseen,
    Showing(String),
    Closed,
}

/// A small browser window showing the sign-in.
pub trait Popup: Send {
    fn window(&self) -> Window;
    fn close(&self);
}

/// How one sign-in is shown, and how it is given up.
pub struct View<'a> {
    /// Where the closing page is written for rclone to read.
    pub page: &'a Path,
    /// Shows the address rclone waits on. Returns the window, if it got its own.
    pub show: &'a (dyn Fn(&str) -> Option<Box<dyn Popup>> + Send + Sync),
    pub cancel: &'a Notify,
}

/// Runs one sign-in and returns the token, in the form rclone keeps it. Google needs
/// the user's own `client`; for the other services rclone brings one.
pub async fn authorize(
    engine: &Engine,
    provider: Provider,
    client: Option<&Credentials>,
    view: &View<'_>,
) -> Result<String> {
    fs::write(view.page, PAGE)?;
    let mut command = engine.command()?;
    command
        .args(["authorize", provider.backend()])
        .args(["--auth-no-open-browser", "--template"])
        .arg(view.page)
        .stdout(Stdio::piped());
    if let Some(client) = client {
        // Through the environment so the secret stays out of process listings.
        command
            .env("RCLONE_DRIVE_CLIENT_ID", &client.id)
            .env("RCLONE_DRIVE_CLIENT_SECRET", &client.secret)
            .env("RCLONE_DRIVE_SCOPE", "drive");
    }
    // Dropping the child ends it, which also frees the port the service answers on.
    let mut child = command.spawn()?;
    platform::current().bind_to_lifetime(&child)?;
    let (Some(mut stdout), Some(stderr)) = (child.stdout.take(), child.stderr.take()) else {
        return Err(Error::Rclone("no sign-in output".into()));
    };
    // Read on its own task, so rclone can never block on a full pipe.
    let output = tokio::spawn(async move {
        let mut text = String::new();
        stdout.read_to_string(&mut text).await.map(|_| text)
    });

    let mut lines = BufReader::new(stderr).lines();
    let mut log = Vec::new();
    let mut popup = None;
    let mut closed_since = None;
    let mut watch = interval(WATCH_INTERVAL);
    let timeout = sleep(TIMEOUT);
    tokio::pin!(timeout);

    let ended = loop {
        tokio::select! {
            () = view.cancel.notified() => break Err(Error::Cancelled),
            () = &mut timeout => {
                break Err(Error::Invalid("Sign-in timed out. Please try again.".into()));
            }
            line = lines.next_line() => match line {
                Ok(Some(line)) => match parse_link(&line) {
                    Some(link) => popup = (view.show)(link),
                    None => log.push(line),
                },
                // rclone has exited.
                Ok(None) => break Ok(()),
                Err(error) => break Err(error.into()),
            },
            _ = watch.tick() => {
                if matches!(popup.as_ref().map(|popup| popup.window()), Some(Window::Closed)) {
                    let since = *closed_since.get_or_insert_with(Instant::now);
                    if since.elapsed() >= CLOSED_GRACE {
                        break Err(Error::Cancelled);
                    }
                }
            }
        }
    };

    let token = match ended {
        Ok(()) => {
            child.wait().await?;
            let output = output
                .await
                .map_err(|error| Error::Rclone(error.to_string()))??;
            parse_token(&output).ok_or_else(|| Error::Rclone(failure(&log)))
        }
        Err(error) => {
            let _ = child.kill().await;
            Err(error)
        }
    };
    if let Some(popup) = popup {
        match &token {
            Ok(_) => close_when_read(popup),
            // A refusal stays on screen, as it says what went wrong.
            Err(Error::Rclone(_)) => {}
            Err(_) => popup.close(),
        }
    }
    token
}

/// Closes the window once the closing page has been up for a moment.
fn close_when_read(popup: Box<dyn Popup>) {
    tokio::spawn(async move {
        sleep(DONE_PAUSE).await;
        if matches!(popup.window(), Window::Showing(title) if title.starts_with(DONE_TITLE)) {
            popup.close();
        }
    });
}

fn parse_link(line: &str) -> Option<&str> {
    let start = line.find(LINK_PREFIX)?;
    line[start..].split_whitespace().next()
}

fn parse_token(output: &str) -> Option<String> {
    let (_, rest) = output.split_once(TOKEN_START)?;
    let (token, _) = rest.split_once(TOKEN_END)?;
    let token = token.trim();
    token.starts_with('{').then(|| token.to_owned())
}

/// rclone's account of why it gave up, which can run over several lines.
fn failure(log: &[String]) -> String {
    let reason = log
        .iter()
        .position(|line| line.contains(FAILURE_MARK))
        .map(|at| log[at..].join(" "));
    match reason
        .as_deref()
        .and_then(|text| text.split_once(FAILURE_MARK))
    {
        Some((_, reason)) => reason.trim().to_owned(),
        None => "the sign-in ended without a token".to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_sign_in_link() {
        let line = "NOTICE: Please go to the following link: http://127.0.0.1:53682/auth?state=abc";
        assert_eq!(
            parse_link(line),
            Some("http://127.0.0.1:53682/auth?state=abc")
        );
        assert_eq!(parse_link("NOTICE: Waiting for code..."), None);
    }

    #[test]
    fn reads_the_token_between_the_markers() {
        let output = "Paste the following into your remote machine --->\r\n\
                      {\"access_token\":\"a\"}\r\n<---End paste\r\n";
        assert_eq!(
            parse_token(output).as_deref(),
            Some("{\"access_token\":\"a\"}")
        );
        assert_eq!(parse_token(""), None);
    }

    #[test]
    fn keeps_the_whole_reason_for_a_failure() {
        let log = [
            "NOTICE: Waiting for code...",
            "NOTICE: Fatal error: config failed to refresh token: Error: Auth Error",
            "Description: No code returned by remote server: access_denied",
        ]
        .map(str::to_owned);
        let reason = failure(&log);
        assert!(reason.starts_with("config failed"), "{reason}");
        assert!(reason.contains("access_denied"), "{reason}");
        assert_eq!(failure(&log[..1]), "the sign-in ended without a token");
    }

    #[test]
    fn the_page_has_the_title_that_is_waited_for() {
        assert!(PAGE.contains(DONE_TITLE));
    }
}
