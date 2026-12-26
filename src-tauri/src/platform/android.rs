//! Android. The Keystore, the QR scanner and the phone's files and apps can only be
//! reached from Java, so a small Kotlin plugin does those parts.

use std::{
    fs,
    path::{Path, PathBuf},
    sync::OnceLock,
};

use serde::Deserialize;
use serde_json::{json, Value};
use tauri::{
    plugin::{Builder, PluginHandle, TauriPlugin},
    Wry,
};
use tokio::process::{Child, Command};

use super::Platform;
use crate::error::{Error, Result};

const PACKAGE: &str = "app.binbo.android";

static DEVICE: OnceLock<PluginHandle<Wry>> = OnceLock::new();

/// Registers the Kotlin side. The webview is given no permission to call it.
pub fn device_plugin() -> TauriPlugin<Wry> {
    Builder::new("device")
        .setup(|_, api| {
            let handle = api.register_android_plugin(PACKAGE, "DevicePlugin")?;
            let _ = DEVICE.set(handle);
            Ok(())
        })
        .build()
}

/// The folder Android unpacks the app's native libraries into, rclone among them.
/// Found through our own library, which is loaded from there.
pub fn native_library_dir() -> Result<PathBuf> {
    let maps = fs::read_to_string("/proc/self/maps")?;
    maps.lines()
        .filter_map(|line| line.find('/').map(|at| PathBuf::from(&line[at..])))
        .find(|path| path.ends_with("libbinbo_lib.so"))
        .and_then(|path| path.parent().map(PathBuf::from))
        .ok_or_else(|| Error::Invalid("Binbo cannot find its own files.".into()))
}

fn device() -> Result<&'static PluginHandle<Wry>> {
    DEVICE
        .get()
        .ok_or_else(|| Error::Secret("the Keystore is not ready".into()))
}

/// The text of a scanned QR code, or nothing when the user backed out.
pub async fn scan_code() -> Result<Option<String>> {
    let found: Answer = run("scan", json!({})).await?;
    Ok(found.value)
}

/// Copies of the files the user chose, made in `folder`.
pub async fn pick_files(folder: &Path) -> Result<Vec<PathBuf>> {
    #[derive(Deserialize)]
    struct Picked {
        paths: Vec<PathBuf>,
    }

    let picked: Picked = run("pick", json!({ "folder": folder })).await?;
    Ok(picked.paths)
}

pub async fn save_to_downloads(file: &Path) -> Result<()> {
    run("save", json!({ "path": file })).await
}

pub async fn open_file(file: &Path) -> Result<()> {
    run("open", json!({ "path": file })).await
}

pub async fn open_link(url: &str) -> Result<()> {
    run("browse", json!({ "url": url })).await
}

pub async fn keep_working(on: bool) -> Result<()> {
    run("busy", json!({ "on": on })).await
}

async fn run<T: serde::de::DeserializeOwned>(command: &str, payload: Value) -> Result<T> {
    device()?
        .run_mobile_plugin_async(command, payload)
        .await
        .map_err(|error| Error::Invalid(error.to_string()))
}

/// The plugin answers on the main thread, so this must not be called from it.
fn ask<T: serde::de::DeserializeOwned>(command: &str, payload: Value) -> Result<T> {
    device()?
        .run_mobile_plugin(command, payload)
        .map_err(|error| Error::Secret(error.to_string()))
}

#[derive(Deserialize)]
struct Answer {
    value: Option<String>,
}

pub struct Android;

impl Platform for Android {
    fn rclone_file_name(&self) -> &'static str {
        // Only files named like a library are unpacked and may be run.
        "librclone.so"
    }

    fn prepare_child(&self, _command: &mut Command) {}

    fn bind_to_lifetime(&self, _child: &Child) -> Result<()> {
        // Android ends an app's processes together with it.
        Ok(())
    }

    fn echo_env_command(&self, variable: &str) -> String {
        format!("printenv {variable}")
    }

    fn local_file_name(&self, name: &str) -> String {
        // Shared storage refuses the same characters Windows does.
        let cleaned = name.replace(|c: char| c.is_control() || "<>:\"/\\|?*".contains(c), "_");
        match cleaned.as_str() {
            "" | "." | ".." => "_".into(),
            _ => cleaned,
        }
    }

    fn read_secret(&self, key: &str) -> Result<Option<String>> {
        Ok(ask::<Answer>("read", json!({ "key": key }))?.value)
    }

    fn write_secret(&self, key: &str, value: &str) -> Result<()> {
        ask::<Value>("write", json!({ "key": key, "value": value }))?;
        Ok(())
    }
}
