//! Choosing between the bundled rclone and a downloaded one. Run `pnpm sidecar` first.

mod common;

use std::{fs, path::Path};

use binbo_lib::{
    engine_update::{download, latest, settle, try_out},
    rclone::{
        binaries::{version_of, Binaries, Version},
        engine::Status,
    },
};
use common::{ready, sidecar, start_with, wait_for};

fn downloaded(folder: &Path, version: &str) -> std::path::PathBuf {
    folder.join(format!("rclone-{version}{}", std::env::consts::EXE_SUFFIX))
}

#[tokio::test]
async fn the_bundled_rclone_passes_the_trial() {
    let folder = tempfile::tempdir().unwrap();
    try_out(&sidecar(), folder.path()).await.unwrap();
}

#[tokio::test]
async fn a_broken_download_is_never_used() {
    let folder = tempfile::tempdir().unwrap();
    let binaries = Binaries::new(sidecar(), folder.path().into());
    let version = Version::parse("1.999.0").unwrap();
    assert!(binaries.wants(version).await.unwrap());

    let trial = folder.path().join("trial");
    fs::create_dir(&trial).unwrap();
    fs::write(trial.join("rclone.exe"), "not a program").unwrap();
    assert!(settle(&binaries, version, &trial).await.is_err());

    assert!(!trial.exists());
    assert!(!binaries.has_newer().await);
    assert!(!binaries.wants(version).await.unwrap());
}

#[tokio::test]
async fn runs_the_newest_and_clears_the_others_away() {
    let folder = tempfile::tempdir().unwrap();
    let (old, new) = (
        downloaded(folder.path(), "1.0.0"),
        downloaded(folder.path(), "1.999.0"),
    );
    fs::write(&old, "").unwrap();
    let binaries = Binaries::new(sidecar(), folder.path().into());
    // Older than the one that came with Binbo.
    assert_eq!(binaries.choose().await, sidecar());
    assert!(!old.exists());

    fs::copy(sidecar(), &new).unwrap();
    assert!(binaries.has_newer().await);
    let config = tempfile::tempdir().unwrap();
    let engine = start_with(binaries, config.path().join("rclone.conf"));
    wait_for(&engine, ready).await;
    assert_eq!(engine.binaries().current(), new);
    assert!(!engine.binaries().has_newer().await);
    engine.shutdown().await;
}

#[tokio::test]
async fn goes_back_to_the_bundled_one_when_a_download_will_not_start() {
    let folder = tempfile::tempdir().unwrap();
    let broken = downloaded(folder.path(), "1.999.0");
    fs::write(&broken, "not a program").unwrap();
    let config = tempfile::tempdir().unwrap();
    let engine = start_with(
        Binaries::new(sidecar(), folder.path().into()),
        config.path().join("rclone.conf"),
    );

    let status = wait_for(&engine, |status| {
        matches!(status, Status::Ready { .. } | Status::Failed { .. })
    })
    .await;
    assert!(ready(&status), "{status:?}");
    assert_eq!(engine.binaries().current(), sidecar());
    assert!(!broken.exists());
    engine.shutdown().await;
}

/// Downloads a real release, so it is only run by hand.
#[tokio::test]
#[ignore = "needs the network"]
async fn fetches_a_signed_release_and_tries_it() {
    let folder = tempfile::tempdir().unwrap();
    let binaries = Binaries::new(sidecar(), folder.path().into());
    let newest = latest(&binaries).await.unwrap();
    assert!(newest.version >= version_of(&sidecar()).await.unwrap());

    // Any other release will do, as there may be nothing newer.
    let version = Version::parse("1.76.0").unwrap();
    let trial = download(&binaries, version).await.unwrap();
    assert_eq!(
        version_of(&trial.join("rclone.exe")).await.unwrap(),
        version
    );
    settle(&binaries, version, &trial).await.unwrap();
    assert!(downloaded(folder.path(), "1.76.0").exists());
}
