//! Drives a real rclone process. Run `pnpm sidecar` first.

mod common;

use std::{path::Path, time::Duration};

use binbo_lib::{
    error::Error,
    google::Credentials,
    provider::Provider,
    rclone::engine::{Engine, Status},
    sign_in::{authorize, Popup, View},
};
use common::{ready, sidecar, wait_for};
use serde_json::json;
use tokio::{sync::Notify, time::timeout};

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

/// Both halves wait on the same fixed port, so they share one test.
#[tokio::test]
async fn a_sign_in_that_is_refused_or_given_up_leaves_the_next_free() {
    let folder = tempfile::tempdir().unwrap();
    let engine = common::start(sidecar(), folder.path().join("rclone.conf"));
    wait_for(&engine, ready).await;
    let page = folder.path().join("sign-in.html");
    let cancel = Notify::new();

    let refuse = |link: &str| -> Option<Box<dyn Popup>> {
        let answer = link.replacen("/auth?", "/?error=access_denied&", 1);
        tokio::spawn(async move { reqwest::get(answer).await });
        None
    };
    let error = sign_in(&engine, &page, &refuse, &cancel).await;
    assert!(
        matches!(&error, Error::Rclone(reason) if reason.contains("access_denied")),
        "{error}"
    );

    let give_up = |_: &str| -> Option<Box<dyn Popup>> {
        cancel.notify_one();
        None
    };
    for _ in 0..2 {
        let error = sign_in(&engine, &page, &give_up, &cancel).await;
        assert!(matches!(error, Error::Cancelled), "{error}");
    }
    engine.shutdown().await;
}

/// A sign-in that returns must have failed, as nobody here can finish one.
async fn sign_in(
    engine: &Engine,
    page: &Path,
    show: &(dyn Fn(&str) -> Option<Box<dyn Popup>> + Send + Sync),
    cancel: &Notify,
) -> Error {
    let view = View { page, show, cancel };
    let client = Credentials {
        id: "test.apps.googleusercontent.com".into(),
        secret: "test".into(),
    };
    let attempt = authorize(engine, Provider::Google, Some(&client), &view);
    timeout(Duration::from_secs(20), attempt)
        .await
        .expect("the sign-in is still waiting")
        .expect_err("nobody signed in")
}

#[tokio::test]
async fn saves_a_token_without_starting_a_sign_in() {
    let folder = tempfile::tempdir().unwrap();
    let engine = common::start(sidecar(), folder.path().join("rclone.conf"));
    wait_for(&engine, ready).await;
    let client = engine.client().unwrap();

    for (method, access) in [("config/create", "first"), ("config/update", "second")] {
        let token = json!({
            "access_token": access,
            "token_type": "Bearer",
            "refresh_token": "refresh",
            "expiry": "2099-01-01T00:00:00Z",
        });
        let params = json!({
            "name": "drive",
            "type": "drive",
            "parameters": {
                "client_id": "test.apps.googleusercontent.com",
                "client_secret": "test",
                "scope": "drive",
                "token": token.to_string(),
                "config_refresh_token": "false",
            },
        });
        timeout(
            Duration::from_secs(20),
            client.call::<serde_json::Value>(method, params),
        )
        .await
        .expect("rclone is waiting for a sign-in")
        .unwrap();
        let saved: serde_json::Value = client
            .call("config/get", json!({ "name": "drive" }))
            .await
            .unwrap();
        assert!(saved["token"].as_str().unwrap().contains(access), "{saved}");
    }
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
