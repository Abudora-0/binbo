//! Drives a real rclone process. Run `pnpm sidecar` first.

mod common;

use binbo_lib::rclone::engine::Status;
use common::{ready, sidecar, wait_for};
use serde_json::json;

#[tokio::test]
async fn serves_requests_with_an_encrypted_config() {
    let folder = tempfile::tempdir().unwrap();
    std::fs::write(folder.path().join("hello.txt"), "hi").unwrap();
    let config = folder.path().join("conf").join("rclone.conf");
    let engine = common::start(sidecar(), config.clone());
    wait_for(&engine, ready).await;

    let client = engine.client().unwrap();
    client
        .call::<serde_json::Value>(
            "config/create",
            json!({ "name": "probe", "type": "local", "parameters": {} }),
        )
        .await
        .unwrap();
    let fs = format!("probe:{}", folder.path().display());
    let names: Vec<String> = client
        .list(&fs, "")
        .await
        .unwrap()
        .into_iter()
        .map(|entry| entry.name)
        .collect();
    assert!(names.contains(&"hello.txt".to_string()), "{names:?}");

    let saved = std::fs::read_to_string(&config).unwrap();
    assert!(saved.contains("RCLONE_ENCRYPT_V0:"));
    assert!(
        !saved.contains("[probe]"),
        "config was written in clear text"
    );

    engine.shutdown().await;
    assert!(engine.client().is_err());
    assert!(client.version().await.is_err(), "rclone is still running");
}

#[tokio::test]
async fn limits_uploads_only() {
    let folder = tempfile::tempdir().unwrap();
    let engine = common::start(sidecar(), folder.path().join("rclone.conf"));
    wait_for(&engine, ready).await;
    let client = engine.client().unwrap();
    let limits = || client.call::<serde_json::Value>("core/bwlimit", json!({}));

    client.limit_uploads(5).await.unwrap();
    let limited = limits().await.unwrap();
    assert_eq!(limited["bytesPerSecondTx"], 5 * 1024 * 1024, "{limited}");
    assert_eq!(limited["bytesPerSecondRx"], -1, "{limited}");

    client.limit_uploads(0).await.unwrap();
    let open = limits().await.unwrap();
    assert_eq!(open["bytesPerSecond"], -1, "{open}");
    engine.shutdown().await;
}

#[tokio::test]
async fn replaces_a_process_that_dies() {
    let folder = tempfile::tempdir().unwrap();
    let engine = common::start(sidecar(), folder.path().join("rclone.conf"));
    wait_for(&engine, ready).await;

    // Quitting behind the supervisor's back looks like a crash to it.
    let client = engine.client().unwrap();
    let _ = client
        .call::<serde_json::Value>("core/quit", json!({}))
        .await;

    let status = wait_for(&engine, |status| {
        matches!(
            status,
            Status::Ready {
                recovered_from: Some(_),
                ..
            }
        )
    })
    .await;
    assert!(ready(&status));
    engine.client().unwrap().version().await.unwrap();
    engine.shutdown().await;
}

#[tokio::test]
async fn gives_up_after_repeated_failures() {
    let folder = tempfile::tempdir().unwrap();
    let engine = common::start(
        folder.path().join("does-not-exist.exe"),
        folder.path().join("rclone.conf"),
    );

    wait_for(&engine, |status| matches!(status, Status::Failed { .. })).await;
    engine.shutdown().await;
}
