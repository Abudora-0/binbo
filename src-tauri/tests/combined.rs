//! Several drives shown as one, with local folders standing in for them.
//! Run `pnpm sidecar` first.

mod common;

use std::{fs, path::Path, sync::Arc, time::Duration};

use binbo_lib::{
    combined::{self, Downloads, Listing, Member, Uploads},
    drive::{self, Item, Root},
    rclone::client::Client,
};
use tempfile::TempDir;
use tokio::time::sleep;

fn members(folders: &[&TempDir]) -> Vec<Member> {
    folders
        .iter()
        .zip(1..)
        .map(|(folder, id)| Member {
            id,
            name: format!("Drive {id}"),
            root: Root::local(folder.path()),
        })
        .collect()
}

fn item(parent: &str, name: &str, is_dir: bool, drives: &[i64]) -> Item {
    Item {
        parent: parent.into(),
        name: name.into(),
        is_dir,
        id: None,
        drives: drives.to_vec(),
    }
}

fn write(base: &TempDir, path: &str, text: &str) {
    let target = base.path().join(path);
    fs::create_dir_all(target.parent().unwrap()).unwrap();
    fs::write(target, text).unwrap();
}

fn read(base: &Path, path: &str) -> String {
    fs::read_to_string(base.join(path)).unwrap()
}

fn shown(listing: &Listing) -> Vec<(&str, &[i64])> {
    let mut shown: Vec<_> = listing
        .entries
        .iter()
        .map(|row| (row.entry.name.as_str(), row.drives.as_slice()))
        .collect();
    shown.sort_unstable();
    shown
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
async fn browses_several_drives_as_one() {
    let (a, b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let (engine, _conf) = common::ready_engine().await;
    let client = engine.client().unwrap();
    let both = members(&[&a, &b]);
    write(&a, "Photos/one.jpg", "1");
    write(&b, "Photos/two.jpg", "2");
    write(&b, "Music/song.mp3", "3");
    write(&a, "notes.txt", "a");
    write(&b, "notes.txt", "b");

    let top = combined::list(&client, &both, "").await.unwrap();
    assert!(top.missing.is_empty());
    assert_eq!(
        shown(&top),
        [
            ("Music", &[2][..]),
            ("Photos", &[1, 2]),
            ("notes.txt", &[1]),
            ("notes.txt", &[2]),
        ]
    );
    let photos = combined::list(&client, &both, "Photos").await.unwrap();
    assert_eq!(shown(&photos), [("one.jpg", &[1][..]), ("two.jpg", &[2])]);
    // One drive lacking a folder is not a failure, but all of them lacking it is.
    let music = combined::list(&client, &both, "Music").await.unwrap();
    assert_eq!(shown(&music), [("song.mp3", &[2][..])]);
    assert!(combined::list(&client, &both, "Gone").await.is_err());

    engine.shutdown().await;
}

#[tokio::test]
async fn a_silent_drive_is_named_and_blocks_changes() {
    let a = tempfile::tempdir().unwrap();
    let (engine, _conf) = common::ready_engine().await;
    let client = engine.client().unwrap();
    write(&a, "Photos/one.jpg", "1");
    let mut both = members(&[&a]);
    both.push(Member {
        id: 2,
        name: "Broken".into(),
        root: Root::local(Path::new("no_such_remote:")),
    });

    let top = combined::list(&client, &both, "").await.unwrap();
    assert_eq!(shown(&top), [("Photos", &[1][..])]);
    assert_eq!(top.missing[0].account_id, 2);

    let photos = item("", "Photos", true, &[1]);
    let refused = combined::trash(&client, &both, &photos).await.unwrap_err();
    assert!(refused.to_string().contains("Broken"), "{refused}");
    assert_eq!(read(a.path(), "Photos/one.jpg"), "1");

    engine.shutdown().await;
}

#[tokio::test]
async fn changes_reach_every_drive_that_holds_the_item() {
    let (a, b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let (engine, _conf) = common::ready_engine().await;
    let client = engine.client().unwrap();
    let both = members(&[&a, &b]);
    write(&a, "Photos/one.jpg", "1");
    write(&b, "Photos/two.jpg", "2");
    write(&b, "Album/cover.jpg", "3");
    write(&a, "notes.txt", "a");
    write(&b, "notes.txt", "b");

    let photos = item("", "Photos", true, &[1, 2]);
    // A name is taken no matter which drive has it.
    assert!(combined::rename(&client, &both, &photos, "Album")
        .await
        .is_err());
    // The user was shown only half of the folder.
    let half = item("", "Photos", true, &[1]);
    assert!(combined::trash(&client, &both, &half).await.is_err());

    combined::rename(&client, &both, &photos, "Pictures")
        .await
        .unwrap();
    assert_eq!(read(a.path(), "Pictures/one.jpg"), "1");
    assert_eq!(read(b.path(), "Pictures/two.jpg"), "2");

    // Album exists on the second drive only, so the first gets one of its own.
    let pictures = item("", "Pictures", true, &[1, 2]);
    assert!(
        combined::move_to(&client, &both, &pictures, "Pictures/inner")
            .await
            .is_err()
    );
    assert!(!a.path().join("Pictures/inner").exists());
    combined::move_to(&client, &both, &pictures, "Album")
        .await
        .unwrap();
    assert_eq!(read(a.path(), "Album/Pictures/one.jpg"), "1");
    assert_eq!(read(b.path(), "Album/Pictures/two.jpg"), "2");

    // Only the file that was picked goes, not its namesake.
    combined::trash(&client, &both, &item("", "notes.txt", false, &[2]))
        .await
        .unwrap();
    assert!(a.path().join("notes.txt").exists());
    assert!(!b.path().join("notes.txt").exists());

    let local = tempfile::tempdir().unwrap();
    let album = item("", "Album", true, &[1, 2]);
    let downloads = Downloads::default();
    let transfer = downloads
        .start(&client, &both, &album, local.path())
        .await
        .unwrap();
    finish(&client, transfer.job).await;
    assert_eq!(read(local.path(), "Album/Pictures/one.jpg"), "1");
    assert_eq!(read(local.path(), "Album/Pictures/two.jpg"), "2");
    assert_eq!(read(local.path(), "Album/cover.jpg"), "3");

    // A copy could hold only one of these, so neither is left out unsaid.
    write(&a, "Album/cover.jpg", "another");
    let refused = downloads
        .start(&client, &both, &album, local.path())
        .await
        .unwrap_err();
    assert!(refused.to_string().contains("cover.jpg"), "{refused}");
    // One at a time they both come down, under names of their own.
    for (drive, name) in [(1, "cover.jpg"), (2, "cover (2).jpg")] {
        let cover = item("Album", "cover.jpg", false, &[drive]);
        let transfer = downloads
            .start(&client, &both, &cover, local.path())
            .await
            .unwrap();
        assert_eq!(transfer.name, name);
        finish(&client, transfer.job).await;
    }
    assert_eq!(read(local.path(), "cover.jpg"), "another");
    assert_eq!(read(local.path(), "cover (2).jpg"), "3");

    engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn uploads_at_the_same_time_never_share_a_name() {
    let (a, b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let (engine, _conf) = common::ready_engine().await;
    let client = engine.client().unwrap();
    let both = members(&[&a, &b]);
    let sources: Vec<TempDir> = (0..6).map(|_| tempfile::tempdir().unwrap()).collect();
    let uploads = Arc::new(Uploads::default());

    let started: Vec<_> = sources
        .iter()
        .enumerate()
        .map(|(n, folder)| {
            // The disks of this PC take both for one name.
            let name = if n % 2 == 0 { "a.txt" } else { "A.txt" };
            write(folder, name, &n.to_string());
            let (uploads, client, both) = (uploads.clone(), client.clone(), both.clone());
            let source = folder.path().join(name);
            tokio::spawn(async move { uploads.start(&client, &both, "", &source).await.unwrap() })
        })
        .collect();
    let mut names = Vec::new();
    for upload in started {
        let upload = upload.await.unwrap();
        finish(&client, upload.job).await;
        names.push(upload.name.to_lowercase());
    }
    names.sort_unstable();
    names.dedup();
    assert_eq!(names.len(), 6);
    let listing = combined::list(&client, &both, "").await.unwrap();
    assert_eq!(listing.entries.len(), 6);

    // A name that was given up is free again once the folder is looked at anew.
    let first = [&a, &b]
        .iter()
        .map(|folder| folder.path().join("a.txt"))
        .find(|path| path.exists())
        .unwrap();
    fs::remove_file(first).unwrap();
    uploads.look_again().await;
    let again = uploads
        .start(&client, &both, "", &sources[0].path().join("a.txt"))
        .await
        .unwrap();
    assert_eq!(again.name, "a.txt");
    finish(&client, again.job).await;

    engine.shutdown().await;
}

#[tokio::test]
async fn a_file_is_read_from_whichever_drive_has_it() {
    let (a, b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let (engine, _conf) = common::ready_engine().await;
    let client = engine.client().unwrap();
    write(&b, "Docs/note.txt", "hello");
    let root = Root::combined([Root::local(a.path()), Root::local(b.path())]);
    let part = drive::read(&client, &root, "Docs/note.txt", 0, 100)
        .await
        .unwrap();
    assert_eq!(part.bytes, b"hello");
    assert!(drive::read(&client, &root, "gone.txt", 0, 100)
        .await
        .is_err());
    engine.shutdown().await;
}

#[tokio::test]
async fn uploads_land_on_one_drive_under_a_free_name() {
    let (a, b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let (engine, _conf) = common::ready_engine().await;
    let client = engine.client().unwrap();
    let both = members(&[&a, &b]);
    write(&b, "Docs/report.txt", "old");
    let local = tempfile::tempdir().unwrap();
    write(&local, "report.txt", "new");

    let upload = Uploads::default()
        .start(&client, &both, "Docs", &local.path().join("report.txt"))
        .await
        .unwrap();
    assert_eq!(upload.name, "report (2).txt");
    finish(&client, upload.job).await;
    let copies = [&a, &b]
        .iter()
        .filter(|folder| folder.path().join("Docs/report (2).txt").exists())
        .count();
    assert_eq!(copies, 1);
    assert_eq!(read(b.path(), "Docs/report.txt"), "old");

    combined::create_folder(&client, &both, "Docs", "New")
        .await
        .unwrap();
    assert!(combined::create_folder(&client, &both, "Docs", "New")
        .await
        .is_err());

    engine.shutdown().await;
}
