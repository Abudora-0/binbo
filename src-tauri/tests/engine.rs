//! Drives a real rclone process. Run `pnpm sidecar` first.

use std::{path::PathBuf, time::Duration};

use binbo_lib::rclone::engine::{Engine, Launch, Status};
use serde_json::json;
use tokio::time::timeout;

fn sidecar() -> PathBuf {
    let name = "rclone-x86_64-pc-windows-msvc.exe";
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("binaries")
        .join(name);
    assert!(path.exists(), "missing {name}, run `pnpm sidecar`");
    path
}

fn start(config: PathBuf) -> Engine {
    let (engine, supervisor) = Engine::new(Launch {
        binary: sidecar(),
        config,
        password: Box::new(|| Ok("0123456789abcdef".into())),
    });
    tokio::spawn(supervisor);
    engine
}

async fn wait_for(engine: &Engine, wanted: impl Fn(&Status) -> bool) -> Status {
    let mut state = engine.subscribe();
    let found = timeout(
        Duration::from_secs(30),
        state.wait_for(|s| wanted(&s.status)),
    )
    .await
    .expect("engine did not reach the expected state")
    .expect("supervisor ended");
    found.status.clone()
}

fn ready(status: &Status) -> bool {
    matches!(status, Status::Ready { .. })
}

#[tokio::test]
async fn serves_requests_with_an_encrypted_config() {
    let folder = tempfile::tempdir().unwrap();
    std::fs::write(folder.path().join("hello.txt"), "hi").unwrap();
    let config = folder.path().join("conf").join("rclone.conf");
    let engine = start(config.clone());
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
async fn replaces_a_process_that_dies() {
    let folder = tempfile::tempdir().unwrap();
    let engine = start(folder.path().join("rclone.conf"));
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
    let (engine, supervisor) = Engine::new(Launch {
        binary: folder.path().join("does-not-exist.exe"),
        config: folder.path().join("rclone.conf"),
        password: Box::new(|| Ok("0123456789abcdef".into())),
    });
    tokio::spawn(supervisor);

    wait_for(&engine, |status| matches!(status, Status::Failed { .. })).await;
    engine.shutdown().await;
}
