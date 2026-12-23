//! Shared setup for tests that drive a real rclone process.

use std::{path::PathBuf, time::Duration};

use binbo_lib::rclone::{
    binaries::Binaries,
    engine::{Engine, Launch, State, Status},
};
use tempfile::TempDir;
use tokio::time::timeout;

pub fn sidecar() -> PathBuf {
    let name = "rclone-x86_64-pc-windows-msvc.exe";
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("binaries")
        .join(name);
    assert!(path.exists(), "missing {name}, run `pnpm sidecar`");
    path
}

pub fn start(binary: PathBuf, config: PathBuf) -> Engine {
    start_with(Binaries::only(binary), config)
}

pub fn start_with(binaries: Binaries, config: PathBuf) -> Engine {
    let (engine, supervisor) = Engine::new(Launch {
        binaries,
        config,
        password: Box::new(|| Ok("0123456789abcdef".into())),
    });
    tokio::spawn(supervisor);
    engine
}

pub async fn wait_for(engine: &Engine, wanted: impl Fn(&Status) -> bool) -> Status {
    let mut state = engine.subscribe();
    let found = timeout(
        Duration::from_secs(30),
        state.wait_for(|s: &State| wanted(&s.status)),
    )
    .await
    .expect("engine did not reach the expected state")
    .expect("supervisor ended");
    found.status.clone()
}

pub fn ready(status: &Status) -> bool {
    matches!(status, Status::Ready { .. })
}

/// A running engine with a throwaway config, removed when the folder is dropped.
#[allow(dead_code)] // not every test binary uses it
pub async fn ready_engine() -> (Engine, TempDir) {
    let folder = tempfile::tempdir().unwrap();
    let engine = start(sidecar(), folder.path().join("rclone.conf"));
    wait_for(&engine, ready).await;
    (engine, folder)
}
