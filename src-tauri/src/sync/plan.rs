//! What a run would change, taken from an rclone dry run.
//!
//! This runs rclone as a one-off command because the daemon cannot return the
//! full list of changes.

use std::{
    collections::{HashMap, HashSet},
    env, fs,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tokio::{
    io::{AsyncBufReadExt, BufReader},
    time::{sleep, Duration},
};

use super::{twoway, Mode, Settings, EXCLUDED};
use crate::{
    drive::Root,
    error::{Error, Result},
    platform, random,
    rclone::{client::Entry, engine::Engine},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    Add,
    Update,
    /// Moved to the Drive trash or the Recycle Bin, depending on the side.
    Trash,
    /// Edited on both sides of a two-way pair. Both versions are kept.
    Conflict,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Side {
    Pc,
    Drive,
}

impl Side {
    pub(super) fn other(self) -> Self {
        match self {
            Self::Pc => Self::Drive,
            Self::Drive => Self::Pc,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Change {
    pub path: String,
    pub action: Action,
    pub size: u64,
    /// The side a two-way change is made to. One-way changes have an obvious one.
    pub side: Option<Side>,
}

/// What only a two-way plan knows.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct TwoWay {
    /// Nothing is remembered about the two sides yet.
    pub first: bool,
    /// A side differs from what is remembered, even if nothing has to move.
    pub drifted: bool,
    /// Every file on a side changed or went, which rclone refuses unless forced.
    pub sweeping: bool,
    /// The share of remembered files that were removed.
    pub deletion_percent: u64,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize)]
pub struct Totals {
    pub files: u64,
    pub bytes: u64,
}

/// What the user has to do before a plan may run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Confirm {
    Nothing,
    /// Tick a box, because files will be removed.
    Acknowledge,
    /// Type `DELETE <n>`, because the removals are over the user's limit.
    Phrase,
}

#[derive(Debug, Clone, Default)]
pub struct Plan {
    pub changes: Vec<Change>,
    /// Files already at the destination, which the removal limit is measured against.
    /// For two-way pairs, those on the fuller side.
    pub destination_files: u64,
    /// Folders the run would remove.
    pub extra_folders: Vec<String>,
    /// Items rclone ignored because another has the same name.
    pub shared_names: u64,
    pub google_skipped: u64,
    pub limit_percent: u64,
    pub two_way: Option<TwoWay>,
}

impl Plan {
    pub fn totals(&self, action: Action) -> Totals {
        self.changes
            .iter()
            .filter(|change| change.action == action)
            .fold(Totals::default(), |sum, change| Totals {
                files: sum.files + 1,
                bytes: sum.bytes + change.size,
            })
    }

    pub fn is_empty(&self) -> bool {
        self.changes.is_empty() && self.extra_folders.is_empty()
    }

    pub fn confirmation(&self) -> Confirm {
        let removals = self.totals(Action::Trash).files;
        if removals == 0 {
            Confirm::Nothing
        } else if removals * 100 > self.limit_percent * self.destination_files {
            Confirm::Phrase
        } else {
            Confirm::Acknowledge
        }
    }

    pub fn confirm(&self, acknowledged: bool, phrase: &str) -> Result<()> {
        let removals = self.totals(Action::Trash).files;
        let wanted = format!("DELETE {removals}");
        let given = match self.confirmation() {
            Confirm::Nothing => true,
            Confirm::Acknowledge => acknowledged,
            Confirm::Phrase => phrase.trim().eq_ignore_ascii_case(&wanted),
        };
        if given {
            Ok(())
        } else {
            Err(Error::Invalid("Confirm the removals first.".into()))
        }
    }

    /// Whether a later plan stays within what was reviewed. New files are fine, but
    /// nothing else may be replaced or removed.
    pub fn covers(&self, later: &Plan) -> bool {
        fn key(change: &Change) -> (&str, Action, Option<Side>) {
            (&change.path, change.action, change.side)
        }
        let reviewed: HashSet<_> = self.changes.iter().map(key).collect();
        let first = |plan: &Plan| plan.two_way.map(|two_way| two_way.first);
        let sweeping = |plan: &Plan| plan.two_way.is_some_and(|two_way| two_way.sweeping);
        first(self) == first(later)
            && (sweeping(self) || !sweeping(later))
            && later.confirmation() <= self.confirmation()
            && later
                .changes
                .iter()
                .filter(|change| change.action != Action::Add)
                .all(|change| reviewed.contains(&key(change)))
    }
}

/// The rclone source and destination of a pair.
pub fn endpoints(drive: &Root, settings: &Settings) -> (String, String) {
    let local = settings.local_path.clone();
    let remote = drive.sync_fs(&settings.remote_path, settings.skip_gdocs);
    match settings.mode {
        Mode::OneWayUp | Mode::TwoWay => (local, remote),
        Mode::OneWayDown => (remote, local),
    }
}

/// `state` is where a two-way pair remembers its last run, if that still applies.
pub async fn build(
    engine: &Engine,
    drive: &Root,
    settings: &Settings,
    limit_percent: u64,
    state: Option<&Path>,
) -> Result<Plan> {
    check_drive_folder(engine, drive, settings).await?;
    let (source, destination) = endpoints(drive, settings);
    let mut plan = if settings.mode == Mode::TwoWay {
        twoway::plan(engine, &source, &destination, state).await?
    } else {
        dry_run(engine, &source, &destination, &[]).await?
    };
    plan.limit_percent = limit_percent;
    if settings.skip_gdocs && drive.is_google() {
        plan.google_skipped = count_google_files(engine, drive, &settings.remote_path).await?;
    }
    Ok(plan)
}

/// rclone would sync a path that names a file, or pick one of two folders with the
/// same name, so both are refused first.
async fn check_drive_folder(engine: &Engine, drive: &Root, settings: &Settings) -> Result<()> {
    let path = settings.remote_path.as_str();
    if path.is_empty() {
        return Ok(());
    }
    let (parent, name) = path.rsplit_once('/').unwrap_or(("", path));
    let entries = match engine.client()?.list(drive.fs(), parent).await {
        Ok(entries) => entries,
        // An upload creates whatever is missing.
        Err(_) if settings.mode == Mode::OneWayUp => return Ok(()),
        Err(error) => return Err(error),
    };
    let (folders, files): (Vec<_>, Vec<_>) = entries
        .iter()
        .filter(|entry| entry.name == name)
        .partition(|entry| entry.is_dir);
    let reason = match (folders.len(), files.len()) {
        (1, _) => return Ok(()),
        (0, 0) => match look_alike(&entries, name) {
            Some(other) => format!(
                "The drive has a folder called \"{other}\", which differs from \"{name}\" only by \
                 spaces at the ends. Choose it with Browse so Binbo uses that exact name."
            ),
            None if settings.mode == Mode::OneWayUp => return Ok(()),
            None => format!(
                "/{path} is not in the drive. Create it there first, or choose it again if it \
                 was moved or renamed."
            ),
        },
        (0, _) => format!("/{path} in the drive is a file. Choose a folder."),
        _ => format!(
            "Several folders in the drive are called {name}. Rename them on \
             drive.google.com first, so Binbo cannot pick the wrong one."
        ),
    };
    Err(Error::Invalid(reason))
}

/// A folder whose name matches except for spaces at the ends, which are easy to miss.
fn look_alike<'a>(entries: &'a [Entry], name: &str) -> Option<&'a str> {
    entries
        .iter()
        .find(|entry| entry.is_dir && entry.name.trim() == name.trim())
        .map(|entry| entry.name.as_str())
}

/// A file removed when dropped, so an abandoned plan leaves nothing behind.
struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

pub(super) async fn dry_run(
    engine: &Engine,
    source: &str,
    destination: &str,
    options: &[&str],
) -> Result<Plan> {
    let report = Scratch(env::temp_dir().join(format!("binbo-plan-{}.txt", random::hex::<8>()?)));
    let mut command = engine.command()?;
    command
        .args(["sync", source, destination, "--dry-run"])
        .args(["--use-json-log", "--log-level", "NOTICE", "--stats", "0"])
        .args(["--retries", "1", "--create-empty-src-dirs", "--fast-list"])
        .args(EXCLUDED.iter().flat_map(|rule| ["--exclude", *rule]))
        .args(options)
        .arg("--combined")
        .arg(&report.0);
    let mut child = command.spawn()?;
    platform::current().bind_to_lifetime(&child)?;

    let stderr = child
        .stderr
        .take()
        .ok_or_else(|| Error::Rclone("no log output".into()))?;
    let mut lines = BufReader::new(stderr).lines();
    let mut log = Log::default();
    while let Some(line) = lines.next_line().await? {
        log.read(&line);
    }

    if !child.wait().await?.success() {
        let reason = log.error.unwrap_or_else(|| "the dry run failed".into());
        return Err(Error::Rclone(reason));
    }
    // rclone writes no report when there is nothing at all to compare.
    let combined = fs::read_to_string(&report.0).unwrap_or_default();
    parse(&combined, log)
}

#[derive(Default)]
struct Log {
    sizes: HashMap<String, u64>,
    extra_folders: Vec<String>,
    shared_names: u64,
    error: Option<String>,
}

impl Log {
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
        // The first error names the cause, later ones only summarise.
        if line.level == "error" && self.error.is_none() {
            self.error = Some(match &line.object {
                Some(object) => format!("{object}: {}", line.msg),
                None => line.msg.clone(),
            });
        }
        let (Some(skipped), Some(object)) = (line.skipped, line.object) else {
            return;
        };
        match skipped.as_str() {
            "copy" | "delete" => {
                let size = line.size.unwrap_or_default().max(0) as u64;
                self.sizes.insert(object, size);
            }
            "remove directory" => self.extra_folders.push(object),
            _ => {}
        }
    }
}

/// Reads rclone's combined report: one `<symbol> <path>` per line.
fn parse(combined: &str, log: Log) -> Result<Plan> {
    // On Windows the report and the log can differ in letter case.
    let folded: HashMap<String, u64> = log
        .sizes
        .iter()
        .map(|(path, size)| (path.to_lowercase(), *size))
        .collect();
    let mut plan = Plan {
        extra_folders: log.extra_folders,
        shared_names: log.shared_names,
        ..Plan::default()
    };
    let mut unreadable = 0;

    for line in combined.lines().filter(|line| !line.is_empty()) {
        let unexpected = || Error::Rclone("could not read the dry run".into());
        let (symbol, path) = line.split_at_checked(2).ok_or_else(unexpected)?;
        let action = match symbol {
            "+ " => Action::Add,
            "* " => Action::Update,
            "- " => Action::Trash,
            "= " => {
                plan.destination_files += 1;
                continue;
            }
            "! " => {
                unreadable += 1;
                continue;
            }
            _ => return Err(unexpected()),
        };
        if action != Action::Add {
            plan.destination_files += 1;
        }
        let size = log
            .sizes
            .get(path)
            .or_else(|| folded.get(&path.to_lowercase()));
        plan.changes.push(Change {
            path: path.to_owned(),
            action,
            size: size.copied().unwrap_or_default(),
            side: None,
        });
    }
    if unreadable > 0 {
        return Err(Error::Rclone(format!(
            "{unreadable} files could not be compared"
        )));
    }
    plan.changes.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(plan)
}

/// Google Docs, Sheets and Slides report no size. A folder that does not exist yet
/// holds none.
async fn count_google_files(engine: &Engine, drive: &Root, path: &str) -> Result<u64> {
    let client = engine.client()?;
    let job = client
        .start_job(
            "operations/list",
            json!({
                "fs": drive.fs(),
                "remote": path,
                "opt": { "recurse": true, "filesOnly": true },
                "_config": { "UseListR": true },
            }),
        )
        .await?;
    loop {
        let status: Value = client.call("job/status", json!({ "jobid": job })).await?;
        if status["finished"] == true {
            let error = status["error"].as_str().unwrap_or_default();
            if status["success"] != true && !error.contains("directory not found") {
                return Err(Error::Rclone(error.to_owned()));
            }
            let files = status["output"]["list"].as_array();
            return Ok(files.map_or(0, |files| {
                files.iter().filter(|file| file["Size"] == -1).count() as u64
            }));
        }
        sleep(Duration::from_millis(300)).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plan(removals: usize, destination_files: u64) -> Plan {
        Plan {
            changes: (0..removals)
                .map(|n| Change {
                    path: n.to_string(),
                    action: Action::Trash,
                    size: 1,
                    side: None,
                })
                .collect(),
            destination_files,
            limit_percent: 20,
            ..Plan::default()
        }
    }

    fn folder(name: &str, is_dir: bool) -> Entry {
        Entry {
            id: None,
            path: name.into(),
            name: name.into(),
            size: 0,
            mime_type: String::new(),
            mod_time: String::new(),
            is_dir,
        }
    }

    #[test]
    fn spots_a_folder_that_differs_only_by_edge_spaces() {
        let entries = [folder("University ", true), folder("Notes", false)];
        assert_eq!(look_alike(&entries, "University"), Some("University "));
        assert_eq!(look_alike(&entries, "Notes"), None);
        assert_eq!(look_alike(&entries, "Other"), None);
    }

    #[test]
    fn reads_a_dry_run() {
        let mut log = Log::default();
        for line in [
            r#"{"level":"notice","msg":"Skipped copy","skipped":"copy","size":9,"object":"new.txt"}"#,
            r#"{"level":"notice","msg":"Skipped copy","skipped":"copy","size":11,"object":"Report.txt"}"#,
            r#"{"level":"notice","msg":"Skipped delete","skipped":"delete","size":13,"object":"old/gone.txt"}"#,
            r#"{"level":"notice","msg":"Skipped","skipped":"remove directory","object":"old"}"#,
            r#"{"level":"notice","msg":"Duplicate object found in source - ignoring","object":"a"}"#,
            "not json",
        ] {
            log.read(line);
        }
        let plan = parse("+ new.txt\n* report.txt\n- old/gone.txt\n= same.txt\n", log).unwrap();
        assert_eq!(plan.totals(Action::Add), Totals { files: 1, bytes: 9 });
        assert_eq!(plan.totals(Action::Update).bytes, 11);
        assert_eq!(plan.totals(Action::Trash).bytes, 13);
        assert_eq!(plan.destination_files, 3);
        assert_eq!(plan.extra_folders, ["old"]);
        assert_eq!(plan.shared_names, 1);
    }

    #[test]
    fn keeps_trailing_spaces_in_names() {
        let plan = parse("- odd name \n", Log::default()).unwrap();
        assert_eq!(plan.changes[0].path, "odd name ");
    }

    #[test]
    fn refuses_a_report_it_does_not_understand() {
        assert!(parse("? what\n", Log::default()).is_err());
        assert!(parse("! broken.txt\n", Log::default()).is_err());
    }

    #[test]
    fn asks_for_more_as_removals_grow() {
        assert_eq!(plan(0, 10).confirmation(), Confirm::Nothing);
        assert_eq!(plan(2, 10).confirmation(), Confirm::Acknowledge);
        assert_eq!(plan(3, 10).confirmation(), Confirm::Phrase);
        assert_eq!(plan(10, 10).confirmation(), Confirm::Phrase);
    }

    #[test]
    fn checks_the_confirmation_given() {
        assert!(plan(2, 10).confirm(false, "").is_err());
        assert!(plan(2, 10).confirm(true, "").is_ok());
        assert!(plan(3, 10).confirm(true, "DELETE 2").is_err());
        assert!(plan(3, 10).confirm(false, " delete 3 ").is_ok());
    }

    #[test]
    fn a_later_plan_may_not_remove_or_replace_more() {
        let reviewed = plan(2, 20);
        assert!(reviewed.covers(&plan(1, 20)));
        assert!(!reviewed.covers(&plan(3, 20)));
        // The same removals out of far fewer files now trip the limit.
        assert!(!reviewed.covers(&plan(2, 4)));

        let mut extra = plan(2, 20);
        extra.changes.push(Change {
            path: "new".into(),
            action: Action::Add,
            size: 1,
            side: None,
        });
        assert!(reviewed.covers(&extra));
        extra.changes[2].action = Action::Update;
        assert!(!reviewed.covers(&extra));
    }
}
