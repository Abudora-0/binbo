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
use tokio::{
    io::{AsyncBufReadExt, BufReader},
    task,
};

use super::{twoway, Mode, Settings, EXCLUDED};
use crate::{
    drive::{list_files, Root},
    error::{Error, Result},
    platform, problem, random,
    rclone::{client::Entry, engine::Engine},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    Add,
    Update,
    /// Moved to the trash of the drive or the Recycle Bin, depending on the side.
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
    /// Files and folders the check looked at, to judge how far the next one is.
    pub listed: u64,
}

/// Told how many files and folders a check has looked at so far.
pub type Looked<'a> = &'a (dyn Fn(u64) + Send + Sync);

/// About how many files and folders a check of a pair will look at: those in the
/// folder on this PC, and as many again in the drive.
pub async fn estimate(local_path: &str) -> u64 {
    let root = PathBuf::from(local_path);
    task::spawn_blocking(move || 2 * count_entries(&root))
        .await
        .unwrap_or(0)
}

fn count_entries(root: &Path) -> u64 {
    let mut folders = vec![root.to_owned()];
    let mut entries = 0;
    while let Some(folder) = folders.pop() {
        let Ok(here) = fs::read_dir(folder) else {
            continue;
        };
        for entry in here.flatten() {
            let skipped = EXCLUDED
                .iter()
                .any(|rule| rule.trim_end_matches("/**") == entry.file_name().to_string_lossy());
            if skipped {
                continue;
            }
            entries += 1;
            if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                folders.push(entry.path());
            }
        }
    }
    entries
}

/// The count of files and folders looked at, if a log line is a progress report.
pub(super) fn listed(line: &str) -> Option<u64> {
    #[derive(Deserialize)]
    struct Line {
        stats: Stats,
    }
    #[derive(Deserialize)]
    struct Stats {
        listed: u64,
    }
    serde_json::from_str::<Line>(line)
        .ok()
        .map(|line| line.stats.listed)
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
    looked: Looked<'_>,
) -> Result<Plan> {
    check_drive_folder(engine, drive, settings).await?;
    let (source, destination) = endpoints(drive, settings);
    let mut plan = if settings.mode == Mode::TwoWay {
        twoway::plan(engine, &source, &destination, state, looked).await?
    } else if drive.is_combined() {
        let (mut plan, (present, repeated)) = tokio::try_join!(
            dry_run(engine, &source, &destination, &[], looked),
            present_files(engine, drive, settings),
        )?;
        expect_all_seen(&plan, &present, settings.mode)?;
        // Going up, every copy is brought up to date. Only one can come down.
        if settings.mode == Mode::OneWayDown {
            plan.shared_names += repeated;
        }
        plan
    } else {
        dry_run(engine, &source, &destination, &[], looked).await?
    };
    plan.limit_percent = limit_percent;
    if settings.skip_gdocs {
        for part in drive.parts().filter(Root::has_google) {
            plan.google_skipped += count_google_files(engine, &part, &settings.remote_path).await?;
        }
    }
    Ok(plan)
}

/// The files the parts of a combined drive have in the folder, and how many of those
/// are on more than one. Each part is asked, so one that does not answer is an error.
async fn present_files(
    engine: &Engine,
    drive: &Root,
    settings: &Settings,
) -> Result<(HashSet<String>, u64)> {
    let client = engine.client()?;
    let asked: Vec<_> = drive
        .parts()
        .map(|part| {
            let fs = part.sync_fs(&settings.remote_path, settings.skip_gdocs);
            tokio::spawn(list_files(client.clone(), fs))
        })
        .collect();
    let mut present = HashSet::new();
    let mut repeated = 0;
    for answer in asked {
        let files = answer
            .await
            .map_err(|error| Error::Rclone(error.to_string()))??;
        for file in files {
            if !present.insert(file.path) {
                repeated += 1;
            }
        }
    }
    Ok((present, repeated))
}

/// rclone leaves a drive out of the comparison when it does not answer, as long as
/// another one does. Its files then look new to one side and removed on the other.
fn expect_all_seen(plan: &Plan, present: &HashSet<String>, mode: Mode) -> Result<()> {
    let telling = match mode {
        Mode::OneWayUp => Action::Add,
        Mode::OneWayDown | Mode::TwoWay => Action::Trash,
    };
    let overlooked = plan
        .changes
        .iter()
        .any(|change| change.action == telling && present.contains(&change.path));
    if overlooked {
        return Err(Error::Invalid(
            "One of the combined drives stopped answering during the comparison, so nothing \
             was changed. Try again in a moment."
                .into(),
        ));
    }
    Ok(())
}

/// rclone would sync a path that names a file, or pick one of two folders with the
/// same name, so both are refused first.
async fn check_drive_folder(engine: &Engine, drive: &Root, settings: &Settings) -> Result<()> {
    let path = settings.remote_path.as_str();
    if path.is_empty() {
        return Ok(());
    }
    let (parent, name) = path.rsplit_once('/').unwrap_or(("", path));
    let client = engine.client()?;
    let mut entries = Vec::new();
    let mut folders = 0;
    for part in drive.parts() {
        match client.list(&part.fs(), parent).await {
            Ok(here) => {
                // One on each drive is fine, as those are merged.
                let same = |entry: &&Entry| entry.is_dir && entry.name == name;
                folders = folders.max(here.iter().filter(same).count());
                entries.extend(here);
            }
            Err(error) if problem::is_missing_folder(&error) => {}
            Err(error) => return Err(error),
        }
    }
    let files = entries
        .iter()
        .filter(|entry| !entry.is_dir && entry.name == name)
        .count();
    let reason = match (folders, files) {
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
            "Several folders in the drive are called {name}. Rename them on the service's \
             website first, so Binbo cannot pick the wrong one."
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
    looked: Looked<'_>,
) -> Result<Plan> {
    let report = Scratch(env::temp_dir().join(format!("binbo-plan-{}.txt", random::hex::<8>()?)));
    let mut command = engine.command()?;
    command
        .args(["sync", source, destination, "--dry-run"])
        .args(["--use-json-log", "--log-level", "NOTICE"])
        .args(["--stats", "300ms", "--stats-log-level", "NOTICE"])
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
        match listed(&line) {
            Some(count) => {
                log.listed = count;
                looked(count);
            }
            None => log.read(&line),
        }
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
    listed: u64,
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
        listed: log.listed,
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

/// Google Docs, Sheets and Slides report no size.
async fn count_google_files(engine: &Engine, drive: &Root, path: &str) -> Result<u64> {
    let files = list_files(engine.client()?, drive.sync_fs(path, false)).await?;
    Ok(files.iter().filter(|file| file.size == -1).count() as u64)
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
    fn notices_a_drive_that_was_left_out() {
        let present = HashSet::from(["0".to_owned()]);
        let mut plan = plan(1, 10);
        assert!(expect_all_seen(&plan, &present, Mode::OneWayDown).is_err());
        assert!(expect_all_seen(&plan, &HashSet::new(), Mode::OneWayDown).is_ok());
        // An up-sync may well remove a file that is there.
        assert!(expect_all_seen(&plan, &present, Mode::OneWayUp).is_ok());
        plan.changes[0].action = Action::Add;
        assert!(expect_all_seen(&plan, &present, Mode::OneWayUp).is_err());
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
