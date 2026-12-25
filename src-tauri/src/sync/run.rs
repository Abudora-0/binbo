//! Carrying out a run, within what was approved for it.

use std::{
    cmp::Reverse,
    fs, io,
    path::{Path, PathBuf},
    time::Duration,
};

use serde::{Deserialize, Serialize};
use serde_json::json;
use tokio::{
    io::{AsyncBufReadExt, BufReader},
    sync::watch,
    task,
    time::sleep,
};

use super::{
    plan::{self, Action, Plan, Side},
    twoway, Mode, Outcome, Settings, EXCLUDED,
};
use crate::{
    drive::Root,
    error::{Error, Result},
    platform,
    rclone::engine::Engine,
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
    /// Waiting for the user to resume. The figures are those from when it stopped.
    Paused,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Progress {
    pub phase: Phase,
    pub bytes: u64,
    pub total_bytes: u64,
    pub files: u64,
    pub total_files: u64,
    /// While checking: files and folders looked at, out of about how many.
    pub looked: u64,
    pub expected: u64,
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

/// What lets a run change files.
#[derive(Debug, Clone)]
pub enum Approval {
    /// The user looked at this plan, so the run must stay within it.
    Reviewed(Plan),
    /// Nobody looked, so nothing may be removed.
    Unreviewed {
        limit_percent: u64,
        /// Whether files changed since the last sync may be overwritten: on this PC
        /// for a down-sync, on either side for a two-way pair.
        replace_local: bool,
    },
}

impl Approval {
    fn limit_percent(&self) -> u64 {
        match self {
            Self::Reviewed(plan) => plan.limit_percent,
            Self::Unreviewed { limit_percent, .. } => *limit_percent,
        }
    }

    /// Why a fresh dry run may not be carried out without a new review.
    fn objection(&self, mode: Mode, fresh: &Plan) -> Option<String> {
        match self {
            Self::Reviewed(plan) => (!plan.covers(fresh))
                .then(|| "The folders changed since your review. Review them again.".into()),
            Self::Unreviewed { replace_local, .. } => unattended(mode, *replace_local, fresh)
                .map(|reason| format!("Waiting for your review. {reason}")),
        }
    }
}

/// What in a plan nobody looked at needs someone to.
fn unattended(mode: Mode, replace_local: bool, plan: &Plan) -> Option<String> {
    if plan.two_way.is_some_and(|two_way| two_way.first) {
        return Some("Both folders have to be compared again.".into());
    }
    let removed = plan.totals(Action::Trash).files;
    if removed > 0 {
        return Some(format!("Files to remove: {removed}."));
    }
    let folders = plan.extra_folders.len();
    if mode == Mode::TwoWay && folders > 0 {
        return Some(format!("Folders to remove: {folders}."));
    }
    let replaced = plan.totals(Action::Update).files + plan.totals(Action::Conflict).files;
    if replace_local || replaced == 0 {
        return None;
    }
    match mode {
        Mode::OneWayUp => None,
        Mode::OneWayDown => Some(format!("Files to replace on this PC: {replaced}.")),
        Mode::TwoWay => Some(format!("Files edited since the last sync: {replaced}.")),
    }
}

/// How the owner of a run steers it.
pub struct Control {
    pub cancel: watch::Receiver<bool>,
    pub paused: watch::Receiver<bool>,
}

pub struct Run<'a> {
    pub engine: &'a Engine,
    pub drive: &'a Root,
    pub settings: &'a Settings,
    pub approval: &'a Approval,
    pub transfers: u64,
    /// Only two-way runs read this; the daemon holds the limit for the others.
    pub upload_limit_mb: u64,
    /// Where a two-way pair remembers its last run.
    pub state: &'a Path,
}

enum Stop {
    Cancelled,
    Paused,
    Review(String),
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
        mut control: Control,
    ) -> Report {
        let mut report = Report::default();
        let result = loop {
            if !wait_while_paused(progress, &mut control).await {
                break Err(Stop::Cancelled);
            }
            match self.attempt(&mut report, progress, &mut control).await {
                // Starts over from a new dry run once resumed.
                Err(Stop::Paused) => continue,
                result => break result,
            }
        };
        let (status, error) = match result {
            Ok(()) => (Outcome::Ok, None),
            Err(Stop::Cancelled | Stop::Paused) => (Outcome::Cancelled, None),
            Err(Stop::Review(reason)) => (Outcome::Review, Some(reason)),
            Err(Stop::Failed(error)) => {
                log::warn!("sync failed: {error}");
                (Outcome::Failed, Some(error.user_message()))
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
        control: &mut Control,
    ) -> std::result::Result<(), Stop> {
        let limit = self.approval.limit_percent();
        let state = Some(self.state);
        let expected = match self.approval {
            Approval::Reviewed(plan) => plan.listed,
            Approval::Unreviewed { .. } => plan::estimate(&self.settings.local_path).await,
        };
        progress.send_modify(|progress| {
            progress.looked = 0;
            progress.expected = expected;
        });
        let looked = |count| progress.send_modify(|progress| progress.looked = count);
        let fresh = tokio::select! {
            biased;
            stop = halted(control) => return Err(stop),
            fresh = plan::build(self.engine, self.drive, self.settings, limit, state, &looked) => fresh?,
        };
        if let Some(reason) = self.approval.objection(self.settings.mode, &fresh) {
            return Err(Stop::Review(reason));
        }
        let reviewed = matches!(self.approval, Approval::Reviewed(_));
        // A two-way pair may have something to remember even when nothing moves.
        let remembers = fresh
            .two_way
            .is_some_and(|two_way| two_way.first || two_way.drifted);
        // Empty folders alone are only tidied up in a run the user asked to see.
        let tidies = reviewed && !fresh.extra_folders.is_empty();
        if fresh.changes.is_empty() && !tidies && !remembers {
            return Ok(());
        }
        if self.settings.mode == Mode::TwoWay {
            return self.sync_both(&fresh, report, progress, control).await;
        }

        self.transfer(&fresh, report, progress, control).await?;

        if self.settings.mode == Mode::OneWayDown && reviewed {
            if *control.cancel.borrow() {
                return Err(Stop::Cancelled);
            }
            progress.send_modify(|progress| progress.phase = Phase::Removing);
            remove_extras(Path::new(&self.settings.local_path), &fresh).await?;
        }
        report.files_added += fresh.totals(Action::Add).files;
        report.files_updated += fresh.totals(Action::Update).files;
        report.files_trashed += fresh.totals(Action::Trash).files;
        Ok(())
    }

    async fn sync_both(
        &self,
        plan: &Plan,
        report: &mut Report,
        progress: &watch::Sender<Progress>,
        control: &mut Control,
    ) -> std::result::Result<(), Stop> {
        twoway::prepare(Path::new(&self.settings.local_path), self.state, plan).await?;
        let removed_here = plan
            .changes
            .iter()
            .filter(|change| change.action == Action::Trash && change.side == Some(Side::Pc))
            .count() as u64;
        report.files_trashed += removed_here;

        let result = self.bisync(plan, report, progress, control).await;
        // Whatever happened, what rclone set aside belongs in the Recycle Bin.
        let tidied = twoway::finish(self.state).await;
        result?;
        tidied?;

        report.files_added += plan.totals(Action::Add).files;
        report.files_updated +=
            plan.totals(Action::Update).files + plan.totals(Action::Conflict).files;
        report.files_trashed += plan.totals(Action::Trash).files - removed_here;
        Ok(())
    }

    /// bisync runs as its own process, so stopping it means ending that process.
    /// The next run carries on from where it was.
    async fn bisync(
        &self,
        plan: &Plan,
        report: &mut Report,
        progress: &watch::Sender<Progress>,
        control: &mut Control,
    ) -> std::result::Result<(), Stop> {
        let (local, remote) = plan::endpoints(self.drive, self.settings);
        let options = twoway::Options {
            transfers: self.transfers,
            upload_limit_mb: self.upload_limit_mb,
            reviewed: matches!(self.approval, Approval::Reviewed(_)),
        };
        let mut child = twoway::command(self.engine, &local, &remote, self.state, plan, options)?
            .spawn()
            .map_err(Error::from)?;
        platform::current().bind_to_lifetime(&child)?;
        let stderr = child
            .stderr
            .take()
            .ok_or_else(|| Error::Rclone("no log output".into()))?;
        let mut lines = BufReader::new(stderr).lines();

        let total_files = plan.totals(Action::Add).files
            + plan.totals(Action::Update).files
            + plan.totals(Action::Conflict).files;
        progress.send_modify(|progress| {
            progress.phase = Phase::Copying;
            progress.total_files = total_files;
        });

        let bytes_before = report.bytes;
        let mut log = twoway::RunLog::default();
        loop {
            let line = tokio::select! {
                stop = halted(control) => {
                    child.kill().await.map_err(Error::from)?;
                    twoway::sweep(local.into()).await?;
                    return Err(stop);
                }
                line = lines.next_line() => line.map_err(Error::from)?,
            };
            let Some(line) = line else {
                break;
            };
            log.read(&line);
            let stats = log.stats;
            report.bytes = bytes_before + stats.bytes;
            progress.send_modify(|progress| {
                progress.bytes = stats.bytes;
                progress.total_bytes = stats.total_bytes;
                progress.files = stats.transfers.min(total_files);
            });
        }
        if child.wait().await.map_err(Error::from)?.success() {
            Ok(())
        } else {
            Err(log.failure(self.state).into())
        }
    }

    /// Up syncs mirror in one rclone call. Down syncs only copy here, because rclone
    /// would delete local files for good.
    async fn transfer(
        &self,
        plan: &Plan,
        report: &mut Report,
        progress: &watch::Sender<Progress>,
        control: &mut Control,
    ) -> std::result::Result<(), Stop> {
        let (source, destination) = plan::endpoints(self.drive, self.settings);
        // Drive folders keep their own modified time, and setting it is one slow call per
        // folder, which added minutes to a sync that had copied its files already.
        let mut config = json!({
            "Transfers": self.transfers,
            "UseListR": true,
            "NoUpdateDirModTime": true,
        });
        let method = if self.settings.mode == Mode::OneWayUp {
            // A second guard: rclone stops if it would remove more than was reviewed.
            config["MaxDelete"] = plan.totals(Action::Trash).files.into();
            // A temporary copy could land on another of the combined drives than the
            // file it is meant to replace, which would then stay.
            config["Inplace"] = self.drive.is_combined().into();
            "sync/sync"
        } else {
            "sync/copy"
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
                    "_filter": { "ExcludeRule": EXCLUDED },
                }),
            )
            .await?;

        let bytes_before = report.bytes;
        let mut copied = 0;
        loop {
            tokio::select! {
                stop = halted(control) => {
                    client.stop_job(job).await?;
                    report.files_added += copied;
                    return Err(stop);
                }
                () = sleep(POLL_INTERVAL) => {}
            }
            let status = client.job_status(job).await?;
            let stats: Stats = client
                .call("core/stats", json!({ "group": format!("job/{job}") }))
                .await?;
            report.bytes = bytes_before + stats.bytes;
            copied = stats.transfers;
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
            report.files_added += stats.transfers;
            report.files_trashed += stats.deletes;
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

async fn raised(flag: &mut watch::Receiver<bool>) {
    // A dropped sender means the flag can never be raised.
    if flag.wait_for(|raised| *raised).await.is_err() {
        std::future::pending::<()>().await;
    }
}

/// Resolves when the run has to stop what it is doing.
async fn halted(control: &mut Control) -> Stop {
    tokio::select! {
        biased;
        () = raised(&mut control.cancel) => Stop::Cancelled,
        () = raised(&mut control.paused) => Stop::Paused,
    }
}

/// False if the run was cancelled while it waited.
async fn wait_while_paused(progress: &watch::Sender<Progress>, control: &mut Control) -> bool {
    if !*control.paused.borrow() {
        return true;
    }
    progress.send_modify(|progress| progress.phase = Phase::Paused);
    tokio::select! {
        biased;
        () = raised(&mut control.cancel) => false,
        _ = control.paused.wait_for(|paused| !*paused) => {
            progress.send_replace(Progress::default());
            true
        }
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
pub(super) fn disk_path(folder: &Path, reported: &str) -> Result<PathBuf> {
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
    fn nothing_is_removed_without_a_review() {
        let plan = |action| Plan {
            changes: vec![plan::Change {
                path: "a.txt".into(),
                action,
                size: 1,
                side: None,
            }],
            destination_files: 10,
            limit_percent: 20,
            ..Plan::default()
        };
        let scheduled = Approval::Unreviewed {
            limit_percent: 20,
            replace_local: false,
        };
        let asked_for = Approval::Unreviewed {
            limit_percent: 20,
            replace_local: true,
        };

        for approval in [&scheduled, &asked_for] {
            for mode in [Mode::OneWayUp, Mode::OneWayDown] {
                assert!(approval.objection(mode, &plan(Action::Trash)).is_some());
                assert!(approval.objection(mode, &plan(Action::Add)).is_none());
            }
        }
        let update = plan(Action::Update);
        assert!(scheduled.objection(Mode::OneWayUp, &update).is_none());
        assert!(scheduled.objection(Mode::OneWayDown, &update).is_some());
        assert!(asked_for.objection(Mode::OneWayDown, &update).is_none());

        let conflict = plan(Action::Conflict);
        assert!(scheduled.objection(Mode::TwoWay, &conflict).is_some());
        assert!(asked_for.objection(Mode::TwoWay, &conflict).is_none());
        let added = plan(Action::Add);
        assert!(scheduled.objection(Mode::TwoWay, &added).is_none());
        let first = Plan {
            two_way: Some(plan::TwoWay {
                first: true,
                ..plan::TwoWay::default()
            }),
            ..added
        };
        assert!(asked_for.objection(Mode::TwoWay, &first).is_some());
    }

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
