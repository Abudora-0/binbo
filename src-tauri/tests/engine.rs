//! Drives a real rclone process. Run `pnpm sidecar` first.

mod common;

use std::time::Duration;

use binbo_lib::rclone::engine::Status;
use common::{ready, sidecar, wait_for};
use serde_json::json;
use tokio::time::sleep;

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
async fn a_sign_in_that_is_given_up_does_not_block_the_next() {
    let folder = tempfile::tempdir().unwrap();
    let engine = common::start(sidecar(), folder.path().join("rclone.conf"));
    wait_for(&engine, ready).await;
    let client = engine.client().unwrap();

    for remote in ["first", "second"] {
        engine.clear_sign_in_link();
        let params = json!({
            "name": remote,
            "type": "drive",
            "parameters": {
                "client_id": "test.apps.googleusercontent.com",
                "client_secret": "test",
                "scope": "drive",
                "config_auth_no_browser": "true",
            },
        });
        let job = client.start_job("config/create", params).await.unwrap();
        let link = until(|| engine.sign_in_link()).await;
        client.refuse_sign_in(&link).await.unwrap();
        for _ in 0..50 {
            if client.job_status(job).await.unwrap().finished {
                break;
            }
            sleep(Duration::from_millis(100)).await;
        }
        let status = client.job_status(job).await.unwrap();
        assert!(status.finished, "the sign-in is still waiting");
        assert!(status.error.contains("access_denied"), "{}", status.error);
    }
    engine.shutdown().await;
}

async fn until<T>(mut found: impl FnMut() -> Option<T>) -> T {
    for _ in 0..100 {
        if let Some(value) = found() {
            return value;
        }
        sleep(Duration::from_millis(100)).await;
    }
    panic!("timed out");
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
