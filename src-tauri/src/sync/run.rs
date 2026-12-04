//! Carrying out a reviewed plan.

use std::{
    cmp::Reverse,
    fs, io,
    path::{Path, PathBuf},
    time::Duration,
};

use serde::{Deserialize, Serialize};
use serde_json::json;
use tokio::{sync::watch, task, time::sleep};

use super::{
    plan::{self, Action, Plan},
    Mode, Outcome, Settings,
};
use crate::{
    drive::Root,
    error::{Error, Result},
    platform,
    rclone::engine::{redact, Engine},
};

const POLL_INTERVAL: Duration = Duration::from_millis(500);

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Phase {
    /// Repeating the dry run, to be sure nothing moved since the review.
    #[default]
    Checking,
    Copying,
    Removing,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Progress {
    pub phase: Phase,
    pub bytes: u64,
    pub total_bytes: u64,
    pub files: u64,
    pub total_files: u64,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    pub status: Outcome,
    pub files_added: u64,
    pub files_updated: u64,
    pub files_trashed: u64,
    pub bytes: u64,
    pub error_summary: Option<String>,
}

pub struct Run<'a> {
    pub engine: &'a Engine,
    pub drive: &'a Root,
    pub settings: &'a Settings,
    pub reviewed: &'a Plan,
    pub transfers: u64,
}

enum Stop {
    Cancelled,
    Review,
    Failed(Error),
}

impl From<Error> for Stop {
    fn from(error: Error) -> Self {
        Self::Failed(error)
    }
}

impl Run<'_> {
    /// Never fails: whatever happens ends up in the report.
    pub async fn execute(
        &self,
        progress: &watch::Sender<Progress>,
        mut cancel: watch::Receiver<bool>,
    ) -> Report {
        let mut report = Report::default();
        let result = self.attempt(&mut report, progress, &mut cancel).await;
        let (status, error) = match result {
            Ok(()) => (Outcome::Ok, None),
            Err(Stop::Cancelled) => (Outcome::Cancelled, None),
            Err(Stop::Review) => (
                Outcome::Review,
                Some("The folders changed since your review. Review them again.".into()),
            ),
            Err(Stop::Failed(error)) => {
                let message = error.to_string();
                (Outcome::Failed, Some(redact(&message).to_owned()))
            }
        };
        report.status = status;
        report.error_summary = error;
        report
    }

    async fn attempt(
        &self,
        report: &mut Report,
        progress: &watch::Sender<Progress>,
        cancel: &mut watch::Receiver<bool>,
    ) -> std::result::Result<(), Stop> {
        let fresh = tokio::select! {
            biased;
            () = cancelled(cancel) => return Err(Stop::Cancelled),
            fresh = plan::build(self.engine, self.drive, self.settings, self.reviewed.limit_percent) => fresh?,
        };
        if !self.reviewed.covers(&fresh) {
            return Err(Stop::Review);
        }
        if fresh.is_empty() {
            return Ok(());
        }

        self.transfer(&fresh, report, progress, cancel).await?;
        report.files_added = fresh.totals(Action::Add).files;
        report.files_updated = fresh.totals(Action::Update).files;

        if self.settings.mode == Mode::OneWayDown {
            if *cancel.borrow() {
                return Err(Stop::Cancelled);
            }
            progress.send_modify(|progress| progress.phase = Phase::Removing);
            remove_extras(Path::new(&self.settings.local_path), &fresh).await?;
        }
        report.files_trashed = fresh.totals(Action::Trash).files;
        Ok(())
    }

    /// Up syncs mirror in one rclone call. Down syncs only copy here, because rclone
    /// would delete local files for good.
    async fn transfer(
        &self,
        plan: &Plan,
        report: &mut Report,
        progress: &watch::Sender<Progress>,
        cancel: &mut watch::Receiver<bool>,
    ) -> std::result::Result<(), Stop> {
        let (source, destination) = plan::endpoints(self.drive, self.settings);
        let mut config = json!({ "Transfers": self.transfers, "UseListR": true });
        let method = match self.settings.mode {
            Mode::OneWayUp => {
                // A second guard: rclone stops if it would remove more than was reviewed.
                config["MaxDelete"] = plan.totals(Action::Trash).files.into();
                "sync/sync"
            }
            Mode::OneWayDown => "sync/copy",
        };
        let total_files = plan.totals(Action::Add).files + plan.totals(Action::Update).files;
        progress.send_modify(|progress| {
            progress.phase = Phase::Copying;
            progress.total_files = total_files;
        });

        let client = self.engine.client()?;
        let job = client
            .start_job(
                method,
                json!({
                    "srcFs": source,
                    "dstFs": destination,
                    "createEmptySrcDirs": true,
                    "_config": config,
                }),
            )
            .await?;

        loop {
            tokio::select! {
                () = cancelled(cancel) => {
                    client.stop_job(job).await?;
                    return Err(Stop::Cancelled);
                }
                () = sleep(POLL_INTERVAL) => {}
            }
            let status = client.job_status(job).await?;
            let stats: Stats = client
                .call("core/stats", json!({ "group": format!("job/{job}") }))
                .await?;
            report.bytes = stats.bytes;
            progress.send_modify(|progress| {
                progress.bytes = stats.bytes;
                progress.total_bytes = stats.total_bytes;
                progress.files = stats.transfers;
            });
            if !status.finished {
                continue;
            }
            if status.success {
                return Ok(());
            }
            // What did happen before it stopped.
            report.files_added = stats.transfers;
            report.files_trashed = stats.deletes;
            return Err(Error::Rclone(status.error).into());
        }
    }
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Stats {
    bytes: u64,
    total_bytes: u64,
    transfers: u64,
    deletes: u64,
}

async fn cancelled(cancel: &mut watch::Receiver<bool>) {
    // A dropped sender means nobody can cancel any more.
    if cancel.wait_for(|cancel| *cancel).await.is_err() {
        std::future::pending::<()>().await;
    }
}

/// Moves what the source no longer has to the Recycle Bin.
async fn remove_extras(folder: &Path, plan: &Plan) -> Result<()> {
    let files = plan
        .changes
        .iter()
        .filter(|change| change.action == Action::Trash)
        .map(|change| disk_path(folder, &change.path))
        .collect::<Result<Vec<_>>>()?;
    let mut folders = plan
        .extra_folders
        .iter()
        .map(|path| disk_path(folder, path))
        .collect::<Result<Vec<_>>>()?;
    // Deepest first, so that emptied parents can follow.
    folders.sort_by_key(|path| Reverse(path.components().count()));

    task::spawn_blocking(move || {
        let platform = platform::current();
        let (present, missing): (Vec<_>, Vec<_>) =
            files.into_iter().partition(|path| path.is_file());
        platform.recycle(&present)?;
        for path in folders {
            if is_empty_folder(&path)? {
                platform.recycle(&[path])?;
            }
        }
        match missing.first() {
            None => Ok(()),
            Some(first) => Err(Error::Invalid(format!(
                "{} files to remove were not found, starting with {}. Review the pair again.",
                missing.len(),
                first.display()
            ))),
        }
    })
    .await
    .map_err(|error| Error::Invalid(format!("Removing files stopped: {error}")))?
}

/// Where a path from an rclone report lives on this PC, never outside `folder`.
fn disk_path(folder: &Path, reported: &str) -> Result<PathBuf> {
    let platform = platform::current();
    let mut path = folder.to_path_buf();
    for segment in reported.split('/') {
        if matches!(segment, "" | "." | "..") {
            return Err(Error::Invalid(format!("Unexpected path: {reported}")));
        }
        path.push(platform.rclone_disk_name(segment));
    }
    Ok(path)
}

fn is_empty_folder(path: &Path) -> io::Result<bool> {
    match fs::read_dir(path) {
        Ok(mut entries) => Ok(entries.next().is_none()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn never_leaves_the_pair_folder() {
        let folder = Path::new(r"D:\pair");
        assert_eq!(
            disk_path(folder, "sub/a.txt").unwrap(),
            folder.join("sub").join("a.txt")
        );
        for bad in ["../a", "sub/../../a", "/a", "a//b"] {
            assert!(disk_path(folder, bad).is_err(), "{bad}");
        }
        // A backslash is part of a Drive name, not a separator.
        assert_eq!(disk_path(folder, r"..\a").unwrap().parent(), Some(folder));
    }
}
