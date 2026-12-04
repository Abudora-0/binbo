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
        plan::{self, Action, Confirm, Plan},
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
        _config: config,
    }
}

impl Fixture {
    async fn plan(&self) -> Plan {
        plan::build(&self.engine, &self.drive, &self.settings, 20)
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

    let try_plan = || plan::build(&fixture.engine, &fixture.drive, &fixture.settings, 20);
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
