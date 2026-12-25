//! Dry runs and real runs against the bundled rclone, with a local folder
//! standing in for the drive.

mod common;

use std::{
    fs,
    path::Path,
    time::{Duration, SystemTime},
};

use binbo_lib::{
    drive::Root,
    rclone::engine::Engine,
    sync::{
        plan::{self, Action, Confirm, Plan, Side},
        run::{Approval, Control, Phase, Progress, Report, Run},
        Mode, Outcome, Schedule, Settings,
    },
};
use tempfile::TempDir;
use tokio::sync::watch;

struct Fixture {
    engine: Engine,
    drive: Root,
    settings: Settings,
    local: TempDir,
    remote: TempDir,
    state: TempDir,
    _config: TempDir,
}

async fn fixture(mode: Mode) -> Fixture {
    let (engine, config) = common::ready_engine().await;
    let local = tempfile::tempdir().unwrap();
    let remote = tempfile::tempdir().unwrap();
    Fixture {
        engine,
        drive: Root::local(remote.path()),
        settings: Settings {
            account_id: 1,
            local_path: local.path().display().to_string(),
            remote_path: "Pair".into(),
            mode,
            skip_gdocs: true,
            schedule: Schedule::Manual,
        },
        local,
        remote,
        state: tempfile::tempdir().unwrap(),
        _config: config,
    }
}

impl Fixture {
    async fn plan(&self) -> Plan {
        let state = Some(self.state.path());
        plan::build(
            &self.engine,
            &self.drive,
            &self.settings,
            20,
            state,
            &|_| {},
        )
        .await
        .unwrap()
    }

    async fn run(&self, reviewed: &Plan) -> Report {
        self.run_approved(&Approval::Reviewed(reviewed.clone()))
            .await
    }

    async fn run_approved(&self, approval: &Approval) -> Report {
        let (progress, _seen) = watch::channel(Progress::default());
        let (_keep_cancel, cancel) = watch::channel(false);
        let (_keep_paused, paused) = watch::channel(false);
        self.start(approval)
            .execute(&progress, Control { cancel, paused })
            .await
    }

    fn start<'a>(&'a self, approval: &'a Approval) -> Run<'a> {
        Run {
            engine: &self.engine,
            drive: &self.drive,
            settings: &self.settings,
            approval,
            transfers: 4,
            upload_limit_mb: 0,
            state: self.state.path(),
        }
    }
}

const SCHEDULED: Approval = Approval::Unreviewed {
    limit_percent: 20,
    replace_local: false,
};

fn put(folder: &Path, name: &str, text: &str, age_days: u64) {
    let path = folder.join(name);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, text).unwrap();
    let when = SystemTime::now() - Duration::from_secs(age_days * 86_400);
    fs::File::options()
        .write(true)
        .open(&path)
        .unwrap()
        .set_modified(when)
        .unwrap();
}

fn paths(plan: &Plan, action: Action) -> Vec<&str> {
    plan.changes
        .iter()
        .filter(|change| change.action == action)
        .map(|change| change.path.as_str())
        .collect()
}

/// Nine files that match, one changed, one new and one to remove.
fn everyday_changes(source: &Path, destination: &Path) {
    for n in 0..9 {
        put(source, &format!("same {n}.txt"), "same", 3);
        put(destination, &format!("same {n}.txt"), "same", 3);
    }
    put(source, "changed.txt", "the newer text", 0);
    put(destination, "changed.txt", "old", 5);
    put(source, "sub/new.txt", "new", 0);
    put(destination, "gone.txt", "no longer wanted", 1);
}

#[tokio::test]
async fn previews_without_touching_anything_then_syncs_up() {
    let fixture = fixture(Mode::OneWayUp).await;
    let drive = fixture.remote.path().join("Pair");
    everyday_changes(fixture.local.path(), &drive);

    let plan = fixture.plan().await;
    assert_eq!(paths(&plan, Action::Add), ["sub/new.txt"]);
    assert_eq!(paths(&plan, Action::Update), ["changed.txt"]);
    assert_eq!(paths(&plan, Action::Trash), ["gone.txt"]);
    assert_eq!(
        plan.totals(Action::Update).bytes,
        "the newer text".len() as u64
    );
    assert_eq!(plan.destination_files, 11);
    assert_eq!(plan.confirmation(), Confirm::Acknowledge);
    assert!(
        drive.join("gone.txt").exists(),
        "a dry run changed something"
    );
    assert!(!drive.join("sub").exists(), "a dry run changed something");

    let report = fixture.run(&plan).await;
    assert_eq!(report.status, Outcome::Ok, "{:?}", report.error_summary);
    assert_eq!(
        (
            report.files_added,
            report.files_updated,
            report.files_trashed
        ),
        (1, 1, 1)
    );
    assert!(!drive.join("gone.txt").exists());
    assert_eq!(
        fs::read_to_string(drive.join("changed.txt")).unwrap(),
        "the newer text"
    );
    assert!(fixture.plan().await.changes.is_empty());
}

#[tokio::test]
async fn catches_an_emptied_folder_and_collisions_with_names() {
    let fixture = fixture(Mode::OneWayUp).await;
    let drive = fixture.remote.path().join("Pair");
    for name in ["a.txt", "b.txt", "odd name (1) [x].txt"] {
        put(&drive, name, "precious", 1);
    }

    let plan = fixture.plan().await;
    assert_eq!(plan.totals(Action::Trash).files, 3);
    assert_eq!(plan.confirmation(), Confirm::Phrase);
    assert!(plan.confirm(true, "").is_err());
    assert!(plan.confirm(false, "delete 3").is_ok());
}

#[tokio::test]
async fn stops_when_more_would_be_removed_than_was_reviewed() {
    let fixture = fixture(Mode::OneWayUp).await;
    let drive = fixture.remote.path().join("Pair");
    everyday_changes(fixture.local.path(), &drive);
    let reviewed = fixture.plan().await;

    fs::remove_file(fixture.local.path().join("same 0.txt")).unwrap();
    let report = fixture.run(&reviewed).await;

    assert_eq!(report.status, Outcome::Review);
    assert!(drive.join("gone.txt").exists());
    assert!(drive.join("same 0.txt").exists());
    assert!(!drive.join("sub").exists());
}

#[tokio::test]
async fn a_missing_source_fails_without_removing() {
    let fixture = fixture(Mode::OneWayDown).await;
    put(fixture.local.path(), "keep.txt", "mine", 1);

    let try_plan = || {
        plan::build(
            &fixture.engine,
            &fixture.drive,
            &fixture.settings,
            20,
            None,
            &|_| {},
        )
    };
    // The drive folder was never created.
    assert!(try_plan().await.is_err());
    // Nor may a file take its place.
    put(fixture.remote.path(), "Pair", "not a folder", 0);
    assert!(try_plan().await.is_err());
    assert!(fixture.local.path().join("keep.txt").exists());
}

#[tokio::test]
async fn cancelling_changes_nothing() {
    let fixture = fixture(Mode::OneWayUp).await;
    let drive = fixture.remote.path().join("Pair");
    everyday_changes(fixture.local.path(), &drive);
    let reviewed = fixture.plan().await;

    let (progress, _seen) = watch::channel(Progress::default());
    let (_keep_cancel, cancel) = watch::channel(true);
    let (_keep_paused, paused) = watch::channel(false);
    let report = fixture
        .start(&Approval::Reviewed(reviewed))
        .execute(&progress, Control { cancel, paused })
        .await;

    assert_eq!(report.status, Outcome::Cancelled);
    assert!(drive.join("gone.txt").exists());
}

#[tokio::test]
async fn waits_while_paused_then_carries_on() {
    let fixture = fixture(Mode::OneWayUp).await;
    let drive = fixture.remote.path().join("Pair");
    everyday_changes(fixture.local.path(), &drive);
    let approval = Approval::Reviewed(fixture.plan().await);

    let (progress, mut seen) = watch::channel(Progress::default());
    let (_keep_cancel, cancel) = watch::channel(false);
    let (pause, paused) = watch::channel(true);
    let run = fixture.start(&approval);
    let resume = async {
        seen.wait_for(|progress| progress.phase == Phase::Paused)
            .await
            .unwrap();
        assert!(
            drive.join("gone.txt").exists(),
            "a paused run changed something"
        );
        pause.send_replace(false);
    };
    let (report, ()) = tokio::join!(run.execute(&progress, Control { cancel, paused }), resume);

    assert_eq!(report.status, Outcome::Ok, "{:?}", report.error_summary);
    assert!(!drive.join("gone.txt").exists());
}

#[tokio::test]
async fn an_unattended_run_copies_but_never_removes() {
    let fixture = fixture(Mode::OneWayUp).await;
    let drive = fixture.remote.path().join("Pair");
    everyday_changes(fixture.local.path(), &drive);

    let report = fixture.run_approved(&SCHEDULED).await;
    assert_eq!(report.status, Outcome::Review);
    assert!(drive.join("gone.txt").exists());
    assert!(!drive.join("sub").exists());

    fs::remove_file(drive.join("gone.txt")).unwrap();
    let report = fixture.run_approved(&SCHEDULED).await;
    assert_eq!(report.status, Outcome::Ok, "{:?}", report.error_summary);
    assert_eq!((report.files_added, report.files_updated), (1, 1));
}

#[tokio::test]
async fn an_unattended_down_sync_never_replaces_a_local_file() {
    let fixture = fixture(Mode::OneWayDown).await;
    let drive = fixture.remote.path().join("Pair");
    put(&drive, "notes.txt", "the drive text", 0);
    put(fixture.local.path(), "notes.txt", "edited here", 3);

    let report = fixture.run_approved(&SCHEDULED).await;

    assert_eq!(report.status, Outcome::Review);
    assert_eq!(
        fs::read_to_string(fixture.local.path().join("notes.txt")).unwrap(),
        "edited here"
    );
}

/// Leaves a few small files in the real Recycle Bin, so it only runs on request:
/// `cargo test --test sync -- --ignored`
#[tokio::test]
#[ignore = "puts test files in the Recycle Bin"]
async fn syncs_down_and_recycles_what_the_drive_no_longer_has() {
    let fixture = fixture(Mode::OneWayDown).await;
    let drive = fixture.remote.path().join("Pair");
    let local = fixture.local.path();
    everyday_changes(&drive, local);
    put(local, "binbo-test folder/binbo-test file [1].txt", "bye", 1);

    let plan = fixture.plan().await;
    assert_eq!(plan.totals(Action::Trash).files, 2);
    assert!(local.join("gone.txt").exists());

    let report = fixture.run(&plan).await;
    assert_eq!(report.status, Outcome::Ok, "{:?}", report.error_summary);
    assert!(!local.join("gone.txt").exists());
    assert!(!local.join("binbo-test folder").exists());
    assert_eq!(
        fs::read_to_string(local.join("sub/new.txt")).unwrap(),
        "new"
    );
}

fn read(folder: &Path, name: &str) -> String {
    fs::read_to_string(folder.join(name)).unwrap_or_default()
}

fn sides(plan: &Plan, action: Action) -> Vec<(&str, Option<Side>)> {
    plan.changes
        .iter()
        .filter(|change| change.action == action)
        .map(|change| (change.path.as_str(), change.side))
        .collect()
}

/// A two-way pair that has had its first sync, with a few files on both sides.
async fn synced_both_ways() -> (Fixture, std::path::PathBuf) {
    let fixture = fixture(Mode::TwoWay).await;
    let drive = fixture.remote.path().join("Pair");
    for name in ["a.txt", "b.txt", "c.txt", "d.txt", "sub/e.txt", "f - g.txt"] {
        put(fixture.local.path(), name, "start", 3);
        put(&drive, name, "start", 3);
    }
    let first = fixture.plan().await;
    let report = fixture.run(&first).await;
    assert_eq!(report.status, Outcome::Ok, "{:?}", report.error_summary);
    (fixture, drive)
}

#[tokio::test]
async fn a_first_two_way_sync_only_adds_and_keeps_both_versions() {
    let fixture = fixture(Mode::TwoWay).await;
    let drive = fixture.remote.path().join("Pair");
    let local = fixture.local.path();
    put(local, "same.txt", "same", 3);
    put(&drive, "same.txt", "same", 3);
    put(local, "only here.txt", "pc", 1);
    put(&drive, "sub/only there.txt", "drive", 1);
    put(local, "differs.txt", "the older pc text", 5);
    put(&drive, "differs.txt", "drive text", 1);

    let plan = fixture.plan().await;
    assert_eq!(
        sides(&plan, Action::Add),
        [
            ("only here.txt", Some(Side::Drive)),
            ("sub/only there.txt", Some(Side::Pc))
        ]
    );
    assert_eq!(sides(&plan, Action::Conflict), [("differs.txt", None)]);
    assert_eq!(plan.confirmation(), Confirm::Nothing);
    assert!(!local.join("sub").exists(), "a dry run changed something");

    // Nobody has looked yet, so a scheduled check may not do the first sync.
    let report = fixture.run_approved(&SCHEDULED).await;
    assert_eq!(report.status, Outcome::Review);

    let report = fixture.run(&plan).await;
    assert_eq!(report.status, Outcome::Ok, "{:?}", report.error_summary);
    for side in [local, drive.as_path()] {
        assert_eq!(read(side, "only here.txt"), "pc");
        assert_eq!(read(side, "sub/only there.txt"), "drive");
        assert_eq!(read(side, "differs.txt"), "drive text");
        assert_eq!(read(side, "differs.conflict1.txt"), "the older pc text");
    }
    assert!(fixture.plan().await.changes.is_empty());
}

#[tokio::test]
async fn scheduled_two_way_runs_carry_new_files_across() {
    let (fixture, drive) = synced_both_ways().await;
    let local = fixture.local.path();
    put(local, "from pc.txt", "pc", 0);
    put(&drive, "from drive.txt", "drive", 0);

    let report = fixture.run_approved(&SCHEDULED).await;

    assert_eq!(report.status, Outcome::Ok, "{:?}", report.error_summary);
    assert_eq!(report.files_added, 2);
    assert_eq!(read(&drive, "from pc.txt"), "pc");
    assert_eq!(read(local, "from drive.txt"), "drive");
    assert!(fixture.plan().await.changes.is_empty());
}

#[tokio::test]
async fn two_way_removals_wait_for_a_review() {
    let (fixture, drive) = synced_both_ways().await;
    fs::remove_file(fixture.local.path().join("f - g.txt")).unwrap();

    let report = fixture.run_approved(&SCHEDULED).await;
    assert_eq!(report.status, Outcome::Review);
    assert!(drive.join("f - g.txt").exists());

    let plan = fixture.plan().await;
    assert_eq!(
        sides(&plan, Action::Trash),
        [("f - g.txt", Some(Side::Drive))]
    );
    assert_eq!(plan.confirmation(), Confirm::Acknowledge);
    let report = fixture.run(&plan).await;
    assert_eq!(report.status, Outcome::Ok, "{:?}", report.error_summary);
    assert_eq!(report.files_trashed, 1);
    assert!(!drive.join("f - g.txt").exists());
    assert!(fixture.plan().await.changes.is_empty());
}

#[tokio::test]
async fn two_way_edits_on_both_sides_keep_both() {
    let (fixture, drive) = synced_both_ways().await;
    let local = fixture.local.path();
    put(local, "a.txt", "edited on the pc", 1);
    put(&drive, "a.txt", "edited on drive", 0);

    let report = fixture.run_approved(&SCHEDULED).await;
    assert_eq!(report.status, Outcome::Review);
    assert_eq!(read(local, "a.txt"), "edited on the pc");

    let plan = fixture.plan().await;
    assert_eq!(sides(&plan, Action::Conflict), [("a.txt", None)]);
    let report = fixture.run(&plan).await;
    assert_eq!(report.status, Outcome::Ok, "{:?}", report.error_summary);
    for side in [local, drive.as_path()] {
        assert_eq!(read(side, "a.txt"), "edited on drive");
        assert_eq!(read(side, "a.conflict1.txt"), "edited on the pc");
    }
}

#[tokio::test]
async fn two_way_can_empty_the_drive_folder_once_confirmed() {
    let (fixture, drive) = synced_both_ways().await;
    for name in ["a.txt", "b.txt", "c.txt", "d.txt", "sub/e.txt", "f - g.txt"] {
        fs::remove_file(fixture.local.path().join(name)).unwrap();
    }
    put(fixture.local.path(), "new.txt", "fresh", 0);

    let plan = fixture.plan().await;
    assert_eq!(plan.totals(Action::Trash).files, 6);
    assert_eq!(plan.confirmation(), Confirm::Phrase);
    let report = fixture.run(&plan).await;
    assert_eq!(report.status, Outcome::Ok, "{:?}", report.error_summary);
    assert!(!drive.join("a.txt").exists());
    assert_eq!(read(&drive, "new.txt"), "fresh");
}

#[tokio::test]
async fn an_interrupted_two_way_sync_carries_on_cleanly() {
    const MANY: usize = 3000;
    let (fixture, drive) = synced_both_ways().await;
    let local = fixture.local.path();
    for n in 0..MANY {
        put(&drive, &format!("many/{n}.txt"), "some text", 0);
    }
    let arrived = || fs::read_dir(local.join("many")).map_or(0, |files| files.count());

    let approval = Approval::Reviewed(fixture.plan().await);
    let (progress, mut seen) = watch::channel(Progress::default());
    let (stop, cancel) = watch::channel(false);
    let (_keep_paused, paused) = watch::channel(false);
    let run = fixture.start(&approval);
    let interrupt = async {
        seen.wait_for(|progress| progress.files > 0).await.unwrap();
        stop.send_replace(true);
    };
    let (report, ()) = tokio::join!(
        run.execute(&progress, Control { cancel, paused }),
        interrupt
    );

    assert_eq!(report.status, Outcome::Cancelled);
    let copied = arrived();
    assert!(copied < MANY, "the run finished before it could be stopped");
    let partial = fs::read_dir(local.join("many")).is_ok_and(|mut files| {
        files.any(|file| {
            let name = file.unwrap().file_name();
            name.to_string_lossy().ends_with(".binbo-partial")
        })
    });
    assert!(!partial, "half-copied files were left behind");

    let plan = fixture.plan().await;
    assert_eq!(plan.totals(Action::Trash).files, 0);
    assert_eq!(sides(&plan, Action::Conflict), []);
    assert_eq!(plan.totals(Action::Update).files, 0);
    let report = fixture.run(&plan).await;
    assert_eq!(report.status, Outcome::Ok, "{:?}", report.error_summary);
    assert_eq!(arrived(), MANY);
    assert!(fixture.plan().await.changes.is_empty());
}

/// Leaves a few small files in the real Recycle Bin, so it only runs on request.
#[tokio::test]
#[ignore = "puts test files in the Recycle Bin"]
async fn two_way_recycles_what_it_removes_or_replaces_on_this_pc() {
    let (fixture, drive) = synced_both_ways().await;
    let local = fixture.local.path();
    fs::remove_file(drive.join("b.txt")).unwrap();
    put(&drive, "c.txt", "edited on drive", 0);

    let plan = fixture.plan().await;
    assert_eq!(sides(&plan, Action::Trash), [("b.txt", Some(Side::Pc))]);
    assert_eq!(sides(&plan, Action::Update), [("c.txt", Some(Side::Pc))]);
    let report = fixture.run(&plan).await;

    assert_eq!(report.status, Outcome::Ok, "{:?}", report.error_summary);
    assert_eq!((report.files_updated, report.files_trashed), (1, 1));
    assert!(!local.join("b.txt").exists());
    assert_eq!(read(local, "c.txt"), "edited on drive");
    let staging = fixture.state.path().join("staging");
    assert_eq!(fs::read_dir(staging).unwrap().count(), 0);
    assert!(fixture.plan().await.changes.is_empty());
}

const EXCLUDED_FILES: [&str; 5] = [
    "node_modules/pkg/index.js",
    "app/node_modules/pkg/index.js",
    "app/.venv/pyvenv.cfg",
    "app/venv/pyvenv.cfg",
    "app/src/__pycache__/main.pyc",
];

/// Puts a file of its own, holding `tag`, in every kind of excluded folder.
fn put_excluded(folder: &Path, tag: &str) {
    for name in EXCLUDED_FILES {
        put(folder, name, tag, 1);
    }
}

fn assert_kept(folder: &Path, tag: &str) {
    for name in EXCLUDED_FILES {
        assert_eq!(read(folder, name), tag, "{name}");
    }
}

fn all_paths(plan: &Plan) -> Vec<&str> {
    plan.changes
        .iter()
        .map(|change| change.path.as_str())
        .collect()
}

#[tokio::test]
async fn an_up_sync_leaves_excluded_folders_alone() {
    let fixture = fixture(Mode::OneWayUp).await;
    let local = fixture.local.path();
    let drive = fixture.remote.path().join("Pair");
    put_excluded(local, "pc");
    put_excluded(&drive, "drive, longer");
    put(local, "app/.git/HEAD", "ref", 1);
    put(local, "app/main.py", "code", 1);
    put(local, "only-pc/node_modules/a.js", "pc", 1);
    put(&drive, "only-drive/node_modules/b.js", "drive", 1);

    let plan = fixture.plan().await;
    assert_eq!(all_paths(&plan), ["app/.git/HEAD", "app/main.py"]);
    assert_eq!(plan.confirmation(), Confirm::Nothing);

    let report = fixture.run(&plan).await;
    assert_eq!(report.status, Outcome::Ok, "{:?}", report.error_summary);
    assert_eq!((report.files_added, report.files_trashed), (2, 0));
    assert_eq!(read(&drive, "app/.git/HEAD"), "ref");
    assert_kept(local, "pc");
    assert_kept(&drive, "drive, longer");
    assert_eq!(read(&drive, "only-drive/node_modules/b.js"), "drive");
    assert!(!drive.join("only-pc/node_modules").exists());
}

#[tokio::test]
async fn a_down_sync_leaves_excluded_folders_alone() {
    let fixture = fixture(Mode::OneWayDown).await;
    let local = fixture.local.path();
    let drive = fixture.remote.path().join("Pair");
    put_excluded(local, "pc");
    put_excluded(&drive, "drive, longer");
    put(&drive, "app/main.py", "code", 1);
    put(local, "only-pc/node_modules/a.js", "pc", 1);
    put(&drive, "only-drive/node_modules/b.js", "drive", 1);

    let plan = fixture.plan().await;
    assert_eq!(all_paths(&plan), ["app/main.py"]);
    assert_eq!(plan.confirmation(), Confirm::Nothing);

    let report = fixture.run(&plan).await;
    assert_eq!(report.status, Outcome::Ok, "{:?}", report.error_summary);
    assert_eq!((report.files_added, report.files_trashed), (1, 0));
    assert_eq!(read(local, "app/main.py"), "code");
    assert_kept(local, "pc");
    assert_kept(&drive, "drive, longer");
    assert_eq!(read(local, "only-pc/node_modules/a.js"), "pc");
    assert!(!local.join("only-drive/node_modules").exists());
}

#[tokio::test]
async fn a_two_way_sync_leaves_excluded_folders_alone() {
    let fixture = fixture(Mode::TwoWay).await;
    let local = fixture.local.path();
    let drive = fixture.remote.path().join("Pair");
    put_excluded(local, "pc");
    put_excluded(&drive, "drive, longer");
    put(local, "app/.git/HEAD", "ref", 1);
    put(local, "app/main.py", "code", 1);
    put(local, "old/notes.txt", "notes", 1);
    put(local, "old/node_modules/a.js", "pc", 1);
    put(local, "empty/node_modules/b.js", "pc", 1);

    let first = fixture.plan().await;
    assert_eq!(
        all_paths(&first),
        ["app/.git/HEAD", "app/main.py", "old/notes.txt"]
    );
    let report = fixture.run(&first).await;
    assert_eq!(report.status, Outcome::Ok, "{:?}", report.error_summary);
    assert_kept(local, "pc");
    assert_kept(&drive, "drive, longer");

    // Changes inside an excluded folder are not changes to the pair.
    put(local, "app/venv/added.txt", "pc", 0);
    fs::remove_file(drive.join("app/venv/pyvenv.cfg")).unwrap();
    assert!(fixture.plan().await.changes.is_empty());
    put(&drive, "app/venv/pyvenv.cfg", "drive, longer", 1);

    // Removing a folder on either side spares what is excluded inside it.
    put(&drive, "old/node_modules/c.js", "drive", 1);
    fs::remove_dir_all(local.join("old")).unwrap();
    fs::remove_dir_all(drive.join("empty")).unwrap();
    let plan = fixture.plan().await;
    assert_eq!(
        sides(&plan, Action::Trash),
        [("old/notes.txt", Some(Side::Drive))]
    );
    let report = fixture.run(&plan).await;
    assert_eq!(report.status, Outcome::Ok, "{:?}", report.error_summary);
    assert!(!drive.join("old/notes.txt").exists());
    assert_eq!(read(&drive, "old/node_modules/c.js"), "drive");
    assert_eq!(read(local, "empty/node_modules/b.js"), "pc");

    // The kept folders come back empty, and nothing else follows.
    for _ in 0..2 {
        let plan = fixture.plan().await;
        assert!(plan.changes.is_empty(), "{:?}", plan.changes);
        let report = fixture.run(&plan).await;
        assert_eq!(report.status, Outcome::Ok, "{:?}", report.error_summary);
    }
    assert_eq!(read(&drive, "old/node_modules/c.js"), "drive");
    assert_eq!(read(local, "empty/node_modules/b.js"), "pc");
    assert_kept(local, "pc");
    assert_kept(&drive, "drive, longer");
}

#[tokio::test]
async fn two_way_history_from_before_the_exclusions_is_not_trusted() {
    let (fixture, _drive) = synced_both_ways().await;
    let state = fixture.state.path();
    fs::rename(state.join("history-2"), state.join("history")).unwrap();

    let plan = fixture.plan().await;
    assert!(plan.two_way.unwrap().first);
    let report = fixture.run_approved(&SCHEDULED).await;
    assert_eq!(report.status, Outcome::Review);
}

/// Two folders standing in for a combined drive. Returns the second one.
async fn combined(mode: Mode) -> (Fixture, TempDir) {
    let mut fixture = fixture(mode).await;
    let second = tempfile::tempdir().unwrap();
    fixture.drive = Root::combined([
        Root::local(fixture.remote.path()),
        Root::local(second.path()),
    ]);
    (fixture, second)
}

#[tokio::test]
async fn syncs_up_to_a_combined_drive_without_leaving_old_copies() {
    let (fixture, second) = combined(Mode::OneWayUp).await;
    let first = fixture.remote.path().join("Pair");
    let second = second.path().join("Pair");
    everyday_changes(fixture.local.path(), &first);
    put(fixture.local.path(), "there.txt", "a newer text", 0);
    put(&second, "there.txt", "old", 5);
    put(&second, "gone too.txt", "no longer wanted", 1);

    let reviewed = fixture.plan().await;
    assert_eq!(paths(&reviewed, Action::Add), ["sub/new.txt"]);
    assert_eq!(
        paths(&reviewed, Action::Update),
        ["changed.txt", "there.txt"]
    );
    assert_eq!(
        paths(&reviewed, Action::Trash),
        ["gone too.txt", "gone.txt"]
    );
    let report = fixture.run(&reviewed).await;
    assert_eq!(report.status, Outcome::Ok, "{:?}", report.error_summary);

    // Each file was updated where it is, and is still in one place only.
    assert_eq!(read(&first, "changed.txt"), "the newer text");
    assert_eq!(read(&second, "there.txt"), "a newer text");
    assert!(!second.join("changed.txt").exists() && !first.join("there.txt").exists());
    assert!(!first.join("gone.txt").exists() && !second.join("gone too.txt").exists());
    assert!(first.join("sub/new.txt").exists() != second.join("sub/new.txt").exists());
    assert!(fixture.plan().await.is_empty());
}

#[tokio::test]
async fn syncs_a_combined_drive_down_into_one_folder() {
    let (fixture, second) = combined(Mode::OneWayDown).await;
    put(&fixture.remote.path().join("Pair"), "a.txt", "one", 1);
    put(&second.path().join("Pair"), "sub/b.txt", "two", 1);

    let reviewed = fixture.plan().await;
    let report = fixture.run(&reviewed).await;
    assert_eq!(report.status, Outcome::Ok, "{:?}", report.error_summary);
    assert_eq!(read(fixture.local.path(), "a.txt"), "one");
    assert_eq!(read(fixture.local.path(), "sub/b.txt"), "two");

    // Only one of two files with the same path can come down, which the review says.
    assert_eq!(reviewed.shared_names, 0);
    put(&second.path().join("Pair"), "a.txt", "one", 1);
    assert_eq!(fixture.plan().await.shared_names, 1);
}

#[tokio::test]
async fn a_silent_part_of_a_combined_drive_stops_the_sync() {
    for mode in [Mode::OneWayUp, Mode::OneWayDown] {
        let mut fixture = fixture(mode).await;
        put(&fixture.remote.path().join("Pair"), "a.txt", "one", 1);
        put(
            fixture.local.path(),
            "elsewhere.txt",
            "on the other drive",
            1,
        );
        fixture.drive = Root::combined([
            Root::local(fixture.remote.path()),
            Root::local(Path::new("no_such_remote:")),
        ]);
        let plan = plan::build(
            &fixture.engine,
            &fixture.drive,
            &fixture.settings,
            20,
            None,
            &|_| {},
        )
        .await;
        assert!(plan.is_err());
        assert!(fixture.local.path().join("elsewhere.txt").exists());
    }
}
