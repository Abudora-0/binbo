//! File operations against a real rclone, with a local folder standing in for a drive.
//! Run `pnpm sidecar` first.

mod common;

use std::{fs, path::Path, time::Duration};

use binbo_lib::{
    combined::{Downloads, Member, Uploads},
    drive::{self, Item, Root},
    rclone::client::Client,
};
use tokio::time::sleep;

fn item(parent: &str, name: &str, is_dir: bool) -> Item {
    Item {
        parent: parent.into(),
        name: name.into(),
        is_dir,
        id: None,
        drives: Vec::new(),
    }
}

fn write(base: &Path, path: &str, text: &str) {
    let target = base.join(path);
    fs::create_dir_all(target.parent().unwrap()).unwrap();
    fs::write(target, text).unwrap();
}

fn read(base: &Path, path: &str) -> String {
    fs::read_to_string(base.join(path)).unwrap()
}

async fn finish(client: &Client, job: u64) {
    for _ in 0..200 {
        let progress = drive::progress(client, job).await.unwrap();
        if progress.finished {
            assert!(progress.success, "{}", progress.error);
            return;
        }
        sleep(Duration::from_millis(50)).await;
    }
    panic!("job {job} did not finish");
}

#[tokio::test]
async fn creates_renames_moves_and_removes() {
    let remote = tempfile::tempdir().unwrap();
    let (engine, _conf) = common::ready_engine().await;
    let client = engine.client().unwrap();
    let root = Root::local(remote.path());
    let base = remote.path();

    drive::create_folder(&client, &root, "", "Notes")
        .await
        .unwrap();
    assert!(drive::create_folder(&client, &root, "", "Notes")
        .await
        .is_err());

    write(base, "a.txt", "alpha");
    write(base, "b.txt", "beta");

    // Renaming onto an existing file must not replace it.
    let clash = drive::rename(&client, &root, &item("", "a.txt", false), "b.txt").await;
    assert!(clash.is_err());
    assert_eq!(read(base, "b.txt"), "beta");

    drive::rename(&client, &root, &item("", "a.txt", false), "c.txt")
        .await
        .unwrap();
    drive::move_to(&client, &root, &item("", "c.txt", false), "Notes")
        .await
        .unwrap();
    assert_eq!(read(base, "Notes/c.txt"), "alpha");
    assert!(!base.join("c.txt").exists());

    drive::rename(&client, &root, &item("", "Notes", true), "Archive")
        .await
        .unwrap();
    assert_eq!(read(base, "Archive/c.txt"), "alpha");
    assert!(!base.join("Notes").exists());

    assert!(
        drive::move_to(&client, &root, &item("", "Archive", true), "Archive")
            .await
            .is_err()
    );

    drive::trash(&client, &root, &item("", "Archive", true))
        .await
        .unwrap();
    drive::trash(&client, &root, &item("", "b.txt", false))
        .await
        .unwrap();
    assert_eq!(drive::list(&client, &root, "").await.unwrap().len(), 0);

    engine.shutdown().await;
}

#[tokio::test]
async fn transfers_never_replace_what_is_there() {
    let remote = tempfile::tempdir().unwrap();
    let local = tempfile::tempdir().unwrap();
    let (engine, _conf) = common::ready_engine().await;
    let client = engine.client().unwrap();
    let root = Root::local(remote.path());

    write(remote.path(), "report.txt", "old");
    write(local.path(), "report.txt", "new");

    let alone = [Member {
        id: 1,
        name: "Personal".into(),
        root: root.clone(),
    }];
    let upload = Uploads::default()
        .start(&client, &alone, "", &local.path().join("report.txt"))
        .await
        .unwrap();
    assert_eq!(upload.name, "report (2).txt");
    finish(&client, upload.job).await;
    assert_eq!(read(remote.path(), "report.txt"), "old");
    assert_eq!(read(remote.path(), "report (2).txt"), "new");

    let saved = local.path().join("saved.txt");
    let download = drive::download(&client, &root, &item("", "report.txt", false), &saved)
        .await
        .unwrap();
    finish(&client, download.job).await;
    assert_eq!(fs::read_to_string(&saved).unwrap(), "old");

    write(remote.path(), "Photos/one.txt", "1");
    write(local.path(), "Photos/mine.txt", "keep");
    let downloads = Downloads::default();
    let folder = downloads
        .start(&client, &alone, &item("", "Photos", true), local.path())
        .await
        .unwrap();
    assert_eq!(folder.name, "Photos (2)");
    finish(&client, folder.job).await;
    assert_eq!(read(local.path(), "Photos (2)/one.txt"), "1");
    assert_eq!(read(local.path(), "Photos/mine.txt"), "keep");

    // Started together, before either is on disk.
    let report = item("", "report.txt", false);
    let (one, two) = tokio::join!(
        downloads.start(&client, &alone, &report, local.path()),
        downloads.start(&client, &alone, &report, local.path()),
    );
    let (one, two) = (one.unwrap(), two.unwrap());
    let mut names = [one.name.as_str(), two.name.as_str()];
    names.sort_unstable();
    assert_eq!(names, ["report (2).txt", "report (3).txt"]);
    finish(&client, one.job).await;
    finish(&client, two.job).await;
    assert_eq!(read(local.path(), "report.txt"), "new");
    assert_eq!(read(local.path(), "report (3).txt"), "old");

    engine.shutdown().await;
}

#[tokio::test]
async fn reads_a_file_for_preview() {
    let remote = tempfile::tempdir().unwrap();
    let (engine, _conf) = common::ready_engine().await;
    let client = engine.client().unwrap();
    let root = Root::local(remote.path());
    let name = "My notes/50% & #1 [draft].txt";
    write(remote.path(), name, "0123456789");
    write(remote.path(), "empty.txt", "");

    let whole = drive::read(&client, &root, name, 0, 100).await.unwrap();
    assert_eq!(whole.bytes, b"0123456789");
    assert_eq!(whole.total, Some(10));
    let middle = drive::read(&client, &root, name, 4, 3).await.unwrap();
    assert_eq!(middle.bytes, b"456");
    assert_eq!(middle.total, Some(10));

    let part = drive::read(&client, &root, "empty.txt", 0, drive::TEXT_PREVIEW)
        .await
        .unwrap();
    let empty = drive::as_text(part).unwrap();
    assert!(empty.text.is_empty() && !empty.truncated);
    assert!(drive::read(&client, &root, "gone.txt", 0, 100)
        .await
        .is_err());
}
