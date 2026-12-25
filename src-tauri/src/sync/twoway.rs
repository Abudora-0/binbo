//! Two-way pairs, kept synced by `rclone bisync`. Path1 is this PC, Path2 the drive.
//!
//! bisync deletes files for good, so Binbo moves the ones to be removed here to the
//! Recycle Bin itself first, and has bisync set aside anything else it replaces or
//! removes on this PC.

use std::{
    collections::{HashMap, HashSet},
    ffi::OsStr,
    fs, io,
    path::{Path, PathBuf},
};

use serde::Deserialize;
use tokio::{
    io::{AsyncBufReadExt, BufReader},
    process::Command,
    task,
};

use super::{
    plan::{self, Action, Change, Plan, Side, TwoWay},
    run, EXCLUDED,
};
use crate::{
    error::{Error, Result},
    platform, problem,
    rclone::engine::Engine,
};

/// Conflicting edits keep both files: the newer keeps the name, the older becomes
/// `name.conflict1.ext`.
const OPTIONS: &[&str] = &[
    "--create-empty-src-dirs",
    "--resilient",
    "--recover",
    "--conflict-resolve",
    "newer",
    "--conflict-loser",
    "num",
    "--conflict-suffix",
    "conflict",
    "--suffix-keep-extension",
    "--partial-suffix",
    PARTIAL,
    "--exclude",
    PARTIAL_FILES,
    "--use-json-log",
    "--color",
    "NEVER",
];

/// Half-copied files left by a run that was stopped must never be synced.
const PARTIAL: &str = ".binbo-partial";
const PARTIAL_FILES: &str = "*.binbo-partial";

/// What bisync remembers about both sides after a successful run. Files that became
/// excluded since would read as removed, so a new exclusion list needs a new name.
fn history(state: &Path) -> PathBuf {
    state.join("history-2")
}

fn staging(state: &Path) -> PathBuf {
    state.join("staging")
}

fn files_ending(folder: &Path, ending: &str) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(folder) else {
        return Vec::new();
    };
    entries
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter(|path| {
            path.file_name()
                .and_then(OsStr::to_str)
                .is_some_and(|name| name.ends_with(ending))
        })
        .collect()
}

fn has_history(state: &Path) -> bool {
    !files_ending(&history(state), ".path1.lst").is_empty()
}

/// Drops what is remembered, so the next run compares both sides from scratch.
pub(super) fn forget(state: &Path) -> Result<()> {
    match fs::remove_dir_all(history(state)) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error.into()),
        _ => Ok(()),
    }
}

/// Binbo runs one thing at a time per pair, so a lock left behind is from a run
/// that was stopped.
fn unlock(state: &Path) -> Result<()> {
    for lock in files_ending(&history(state), ".lck") {
        fs::remove_file(lock)?;
    }
    Ok(())
}

pub(super) async fn plan(
    engine: &Engine,
    local: &str,
    remote: &str,
    state: Option<&Path>,
    looked: plan::Looked<'_>,
) -> Result<Plan> {
    match state.filter(|state| has_history(state)) {
        Some(state) => later_plan(engine, local, remote, state, looked).await,
        None => {
            let exclude = ["--exclude", PARTIAL_FILES];
            let mirror = plan::dry_run(engine, local, remote, &exclude, looked).await?;
            Ok(first_plan(mirror))
        }
    }
}

/// The first run of a pair only adds: whatever one side lacks is copied to it. A
/// mirror dry run from this PC to the drive already tells those cases apart.
fn first_plan(mirror: Plan) -> Plan {
    let changes = mirror
        .changes
        .into_iter()
        .map(|change| {
            let (action, side) = match change.action {
                Action::Add => (Action::Add, Some(Side::Drive)),
                Action::Trash => (Action::Add, Some(Side::Pc)),
                Action::Update | Action::Conflict => (Action::Conflict, None),
            };
            Change {
                action,
                side,
                ..change
            }
        })
        .collect();
    Plan {
        changes,
        extra_folders: Vec::new(),
        two_way: Some(TwoWay {
            first: true,
            ..TwoWay::default()
        }),
        ..mirror
    }
}

fn bisync(engine: &Engine, local: &str, remote: &str, state: &Path) -> Result<Command> {
    let mut command = engine.command()?;
    command
        .args(["bisync", local, remote, "--workdir"])
        .arg(history(state))
        .args(OPTIONS)
        .args(EXCLUDED.iter().flat_map(|rule| ["--exclude", *rule]));
    Ok(command)
}

async fn later_plan(
    engine: &Engine,
    local: &str,
    remote: &str,
    state: &Path,
    looked: plan::Looked<'_>,
) -> Result<Plan> {
    unlock(state)?;
    let before = Listings::read(&history(state))?;
    let mut command = bisync(engine, local, remote, state)?;
    command
        // The limits are Binbo's to enforce, and it needs to see the whole plan.
        .args([
            "--dry-run",
            "--force",
            "--log-level",
            "INFO",
            "--stats",
            "300ms",
            "--stats-log-level",
            "NOTICE",
        ]);
    let mut child = command.spawn()?;
    platform::current().bind_to_lifetime(&child)?;
    let stderr = child
        .stderr
        .take()
        .ok_or_else(|| Error::Rclone("no log output".into()))?;
    let mut lines = BufReader::new(stderr).lines();
    let mut report = DryRun::default();
    while let Some(line) = lines.next_line().await? {
        match plan::listed(&line) {
            Some(count) => {
                report.listed = count;
                looked(count);
            }
            None => report.read(&line),
        }
    }
    if !child.wait().await?.success() {
        let reason = report.error.unwrap_or_else(|| "the dry run failed".into());
        return Err(Error::Rclone(reason));
    }
    report.into_plan(&before)
}

/// The files and folders bisync saw on each side after the last run.
#[derive(Default)]
struct Listings {
    files: HashSet<String>,
    file_count: [u64; 2],
    entry_count: [u64; 2],
}

impl Listings {
    fn read(history: &Path) -> Result<Self> {
        let mut listings = Self::default();
        for (side, ending) in [".path1.lst", ".path2.lst"].into_iter().enumerate() {
            for path in files_ending(history, ending) {
                listings.add(side, &fs::read_to_string(path)?);
            }
        }
        Ok(listings)
    }

    /// Lines look like `-  size hash id time "path"`, with `d` for folders.
    fn add(&mut self, side: usize, text: &str) {
        for line in text.lines() {
            let is_file = line.starts_with('-');
            if !is_file && !line.starts_with('d') {
                continue;
            }
            self.entry_count[side] += 1;
            if !is_file {
                continue;
            }
            self.file_count[side] += 1;
            let quoted = line.find('"').map(|start| &line[start..]);
            if let Some(path) = quoted.and_then(|text| serde_json::from_str::<String>(text).ok()) {
                self.files.insert(path);
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Delta {
    New,
    Changed,
    Deleted,
}

/// What a bisync dry run says in its log.
#[derive(Default)]
struct DryRun {
    listed: u64,
    pc: HashMap<String, Delta>,
    drive: HashMap<String, Delta>,
    conflicts: HashSet<String>,
    /// The side the operations being listed apply to.
    target: Option<Side>,
    /// Side changed, whether it removes, path and size.
    operations: Vec<(Side, bool, String, u64)>,
    removed_folders: Vec<String>,
    shared_names: u64,
    error: Option<String>,
}

impl DryRun {
    fn read(&mut self, line: &str) {
        #[derive(Deserialize)]
        struct Line {
            #[serde(default)]
            level: String,
            #[serde(default)]
            msg: String,
            skipped: Option<String>,
            size: Option<i64>,
            object: Option<String>,
        }
        let Ok(line) = serde_json::from_str::<Line>(line) else {
            return;
        };
        if line.msg.starts_with("Duplicate ") {
            self.shared_names += 1;
        }
        if line.level == "error" && self.error.is_none() {
            self.error = Some(line.msg.clone());
        }
        // Not conflicts after all: the same change on both sides, or a folder.
        let harmless = [
            "Files are equal! Skipping: ",
            "This is a directory, not a file. Skipping equality check and will not rename: ",
        ];
        if let Some(path) = harmless
            .iter()
            .find_map(|prefix| line.msg.strip_prefix(prefix))
        {
            self.conflicts.remove(path);
            return;
        }
        if let Some(note) = line.msg.strip_prefix("- ") {
            self.read_note(note);
            return;
        }
        let (Some(skipped), Some(object)) = (line.skipped, line.object) else {
            return;
        };
        let Some(target) = self.target else {
            return;
        };
        let size = line.size.unwrap_or_default().max(0) as u64;
        match skipped.as_str() {
            "copy" => self.operations.push((target, false, object, size)),
            "delete" => self.operations.push((target, true, object, size)),
            "remove directory" if !self.removed_folders.contains(&object) => {
                self.removed_folders.push(object)
            }
            _ => {}
        }
    }

    /// Notes look like `Path1    File is new      - some/path`.
    fn read_note(&mut self, note: &str) {
        let Some((who, rest)) = note.split_once(' ') else {
            return;
        };
        let rest = rest.trim_start();
        // Only the path follows the first separator, and it may contain more.
        let Some((what, path)) = rest.split_once(" - ") else {
            return;
        };
        let what = what.trim_end();
        if who == "WARNING" {
            if what == "New or changed in both paths" {
                self.conflicts.insert(path.to_owned());
            }
            return;
        }
        if what == "Do queued copies to" {
            self.target = match path.trim() {
                "Path1" => Some(Side::Pc),
                "Path2" => Some(Side::Drive),
                _ => None,
            };
            return;
        }
        let delta = if what == "File is new" {
            Delta::New
        } else if what == "File was deleted" {
            Delta::Deleted
        } else if what.starts_with("File changed") {
            Delta::Changed
        } else {
            return;
        };
        let side = match who {
            "Path1" => &mut self.pc,
            "Path2" => &mut self.drive,
            _ => return,
        };
        side.insert(path.to_owned(), delta);
    }

    fn into_plan(self, before: &Listings) -> Result<Plan> {
        let delta = |side: Side, path: &str| match side {
            Side::Pc => self.pc.get(path).copied(),
            Side::Drive => self.drive.get(path).copied(),
        };
        let mut changes = Vec::new();
        for (target, removes, path, size) in &self.operations {
            if self.conflicts.contains(path) {
                continue;
            }
            let action = if *removes {
                Action::Trash
            } else if delta(target.other(), path) == Some(Delta::Changed)
                && delta(*target, path) != Some(Delta::Deleted)
            {
                Action::Update
            } else {
                Action::Add
            };
            changes.push(Change {
                path: path.clone(),
                action,
                size: *size,
                side: Some(*target),
            });
        }
        for path in &self.conflicts {
            let size = self
                .operations
                .iter()
                .find(|(_, _, other, _)| other == path)
                .map_or(0, |operation| operation.3);
            changes.push(Change {
                path: path.clone(),
                action: Action::Conflict,
                size,
                side: None,
            });
        }
        changes.sort_by(|a, b| a.path.cmp(&b.path));

        // A removal the log announced but did not list would otherwise run unseen.
        let removals: HashSet<&str> = changes
            .iter()
            .filter(|change| change.action == Action::Trash)
            .map(|change| change.path.as_str())
            .collect();
        let unlisted = [(&self.pc, &self.drive), (&self.drive, &self.pc)]
            .into_iter()
            .flat_map(|(side, other)| {
                side.iter()
                    .filter(|(path, delta)| **delta == Delta::Deleted && !other.contains_key(*path))
            })
            .any(|(path, _)| before.files.contains(path) && !removals.contains(path.as_str()));
        if unlisted {
            return Err(Error::Rclone("could not read the dry run".into()));
        }

        // The same share rclone measures against its own removal limit, rounded up
        // and taken against the smaller side.
        let deleted = self
            .pc
            .values()
            .chain(self.drive.values())
            .filter(|delta| **delta == Delta::Deleted)
            .count() as u64;
        let entries = before.entry_count.into_iter().min().unwrap_or_default();
        let deletion_percent = (deleted * 100).div_ceil(entries.max(1)).min(100);
        let sweeping = [&self.pc, &self.drive]
            .into_iter()
            .zip(before.file_count)
            .any(|(side, files)| {
                let touched = side
                    .iter()
                    .filter(|(path, delta)| **delta != Delta::New && before.files.contains(*path))
                    .count() as u64;
                files > 0 && touched >= files
            });
        let drifted = !self.pc.is_empty() || !self.drive.is_empty();

        Ok(Plan {
            changes,
            listed: self.listed,
            destination_files: before.file_count.into_iter().max().unwrap_or_default(),
            extra_folders: self.removed_folders,
            shared_names: self.shared_names,
            two_way: Some(TwoWay {
                first: false,
                drifted,
                sweeping,
                deletion_percent,
            }),
            ..Plan::default()
        })
    }
}

/// Gets this PC ready for the run that `plan` describes.
pub(super) async fn prepare(local: &Path, state: &Path, plan: &Plan) -> Result<()> {
    unlock(state)?;
    fs::create_dir_all(history(state))?;
    fs::create_dir_all(staging(state))?;
    // Anything left over from a run that never finished.
    finish(state).await?;
    let first = plan.two_way.is_some_and(|two_way| two_way.first);
    let paths = plan
        .changes
        .iter()
        .filter(|change| {
            if first {
                change.action == Action::Conflict
            } else {
                change.action == Action::Trash && change.side == Some(Side::Pc)
            }
        })
        .map(|change| run::disk_path(local, &change.path))
        .collect::<Result<Vec<_>>>()?;

    blocking(move || {
        if first {
            // Renamed before the first run, so that both versions reach both sides.
            paths.iter().try_for_each(|path| set_aside(path))
        } else {
            let present: Vec<_> = paths.into_iter().filter(|path| path.is_file()).collect();
            platform::current().recycle(&present)
        }
    })
    .await
}

fn set_aside(path: &Path) -> Result<()> {
    if !path.is_file() {
        return Ok(());
    }
    let stem = path.file_stem().unwrap_or_default().to_string_lossy();
    let extension = path
        .extension()
        .map(|extension| format!(".{}", extension.to_string_lossy()))
        .unwrap_or_default();
    let free = (1..)
        .map(|n| path.with_file_name(format!("{stem}.conflict{n}{extension}")))
        .find(|candidate| !candidate.exists())
        .ok_or_else(|| Error::Invalid("No free name for a conflict copy.".into()))?;
    fs::rename(path, free)?;
    Ok(())
}

pub(super) struct Options {
    pub transfers: u64,
    pub upload_limit_mb: u64,
    pub reviewed: bool,
}

pub(super) fn command(
    engine: &Engine,
    local: &str,
    remote: &str,
    state: &Path,
    plan: &Plan,
    options: Options,
) -> Result<Command> {
    let two_way = plan.two_way.unwrap_or_default();
    let mut command = bisync(engine, local, remote, state)?;
    command
        .arg("--backup-dir1")
        .arg(staging(state))
        .args(["--log-level", "NOTICE"])
        .args(["--stats", "500ms", "--stats-log-level", "NOTICE"])
        .arg("--transfers")
        .arg(options.transfers.to_string())
        .arg("--no-update-dir-modtime");
    if options.upload_limit_mb > 0 {
        command.arg(format!("--bwlimit={}M:off", options.upload_limit_mb));
    }
    if two_way.first {
        command.args(["--resync", "--resync-mode", "newer"]);
    } else if two_way.sweeping && options.reviewed {
        command.arg("--force");
    } else {
        // A second guard: rclone stops if it would remove more than the plan did.
        command.arg(format!("--max-delete={}", two_way.deletion_percent));
    }
    Ok(command)
}

#[derive(Debug, Clone, Copy, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub(super) struct Stats {
    pub bytes: u64,
    pub total_bytes: u64,
    pub transfers: u64,
}

/// What a real run says in its log.
#[derive(Default)]
pub(super) struct RunLog {
    pub stats: Stats,
    error: Option<String>,
    lost: bool,
}

impl RunLog {
    pub(super) fn read(&mut self, line: &str) {
        #[derive(Deserialize)]
        struct Line {
            #[serde(default)]
            level: String,
            #[serde(default)]
            msg: String,
            object: Option<String>,
            stats: Option<Stats>,
        }
        let Ok(line) = serde_json::from_str::<Line>(line) else {
            return;
        };
        if let Some(stats) = line.stats {
            self.stats = stats;
            return;
        }
        self.lost |= line.msg.to_ascii_lowercase().contains("must run --resync");
        if line.level == "error" && self.error.is_none() {
            self.error = Some(match &line.object {
                Some(object) => format!("{object}: {}", line.msg),
                None => line.msg,
            });
        }
    }

    /// Why the run failed. Sometimes rclone cannot carry on from what it remembers,
    /// and then both sides have to be compared again, with a new review.
    pub(super) fn failure(self, state: &Path) -> Error {
        let reason = self.error.unwrap_or_else(|| "the sync failed".into());
        if !self.lost {
            return Error::Rclone(reason);
        }
        match forget(state) {
            Ok(()) => Error::Invalid(format!(
                "Binbo has to compare both folders again. Preview the changes to continue. \
                 Cause: {}",
                problem::describe(&reason)
            )),
            Err(error) => error,
        }
    }
}

/// Removes the half-copied files a stopped run leaves behind.
pub(super) async fn sweep(local: PathBuf) -> Result<()> {
    fn visit(folder: &Path) -> io::Result<()> {
        for entry in fs::read_dir(folder)? {
            let entry = entry?;
            if entry.file_type()?.is_dir() {
                visit(&entry.path())?;
            } else if entry.file_name().to_string_lossy().ends_with(PARTIAL) {
                fs::remove_file(entry.path())?;
            }
        }
        Ok(())
    }
    blocking(move || Ok(visit(&local)?)).await
}

/// Sends whatever bisync set aside to the Recycle Bin.
pub(super) async fn finish(state: &Path) -> Result<()> {
    let staging = staging(state);
    blocking(move || {
        let entries = match fs::read_dir(&staging) {
            Ok(entries) => entries,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
            Err(error) => return Err(error.into()),
        };
        let left = entries
            .map(|entry| entry.map(|entry| entry.path()))
            .collect::<io::Result<Vec<_>>>()?;
        platform::current().recycle(&left)
    })
    .await
}

async fn blocking(work: impl FnOnce() -> Result<()> + Send + 'static) -> Result<()> {
    task::spawn_blocking(work)
        .await
        .map_err(|error| Error::Invalid(format!("Preparing files stopped: {error}")))?
}

#[cfg(test)]
mod tests {
    use super::*;

    fn note(side: &str, what: &str, path: &str) -> String {
        serde_json::json!({ "level": "notice", "msg": format!("- {side}             {what}          - {path}") })
            .to_string()
    }

    fn skipped(what: &str, path: &str) -> String {
        serde_json::json!({ "level": "notice", "msg": "Skipped", "skipped": what, "size": 7, "object": path })
            .to_string()
    }

    fn listings(files: &[&str]) -> Listings {
        let text: String = files
            .iter()
            .map(|path| format!("-  2 - - 2026-12-04T11:19:21.970109100+0000 \"{path}\"\n"))
            .collect();
        let mut listings = Listings::default();
        listings.add(0, &text);
        listings.add(1, &text);
        listings
    }

    #[test]
    fn reads_changes_on_both_sides() {
        let mut report = DryRun::default();
        for line in [
            note(
                "Path1",
                "File changed: size (larger), time (newer)",
                "both.txt",
            ),
            note("Path1", "File was deleted", "gone - here.txt"),
            note("Path1", "File is new", "new.txt"),
            note(
                "Path2",
                "File changed: size (larger), time (newer)",
                "both.txt",
            ),
            note("Path2", "File changed: time (newer)", "edited.txt"),
            note("Path2", "File was deleted", "gone-there.txt"),
            note("WARNING", "New or changed in both paths", "both.txt"),
            note("WARNING", "New or changed in both paths", "twin.txt"),
            r#"{"level":"info","msg":"Files are equal! Skipping: twin.txt"}"#.into(),
            note("WARNING", "New or changed in both paths", "folder"),
            r#"{"level":"info","msg":"This is a directory, not a file. Skipping equality check and will not rename: folder"}"#.into(),
            note("Path2", "Do queued copies to", "Path1"),
            skipped("copy", "both.txt"),
            skipped("copy", "edited.txt"),
            skipped("delete", "gone-there.txt"),
            note("Path1", "Do queued copies to", "Path2"),
            skipped("copy", "new.txt"),
            skipped("delete", "gone - here.txt"),
        ] {
            report.read(&line);
        }
        let before = listings(&[
            "both.txt",
            "edited.txt",
            "gone - here.txt",
            "gone-there.txt",
        ]);
        let plan = report.into_plan(&before).unwrap();
        let found: Vec<_> = plan
            .changes
            .iter()
            .map(|c| (c.path.as_str(), c.action, c.side))
            .collect();
        assert_eq!(
            found,
            [
                ("both.txt", Action::Conflict, None),
                ("edited.txt", Action::Update, Some(Side::Pc)),
                ("gone - here.txt", Action::Trash, Some(Side::Drive)),
                ("gone-there.txt", Action::Trash, Some(Side::Pc)),
                ("new.txt", Action::Add, Some(Side::Drive)),
            ]
        );
        assert_eq!(plan.destination_files, 4);
        let two_way = plan.two_way.unwrap();
        assert_eq!(two_way.deletion_percent, 50);
        assert!(two_way.drifted && !two_way.sweeping);
    }

    #[test]
    fn refuses_a_removal_it_cannot_place() {
        let mut report = DryRun::default();
        report.read(&note("Path1", "File was deleted", "a.txt"));
        assert!(report.into_plan(&listings(&["a.txt"])).is_err());
    }

    #[test]
    fn keeps_both_versions_when_setting_one_aside() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("notes.txt");
        fs::write(folder.path().join("notes.conflict1.txt"), "older").unwrap();
        fs::write(&file, "mine").unwrap();
        set_aside(&file).unwrap();
        let moved = folder.path().join("notes.conflict2.txt");
        assert_eq!(fs::read_to_string(moved).unwrap(), "mine");
        assert!(!file.exists());
    }
}
