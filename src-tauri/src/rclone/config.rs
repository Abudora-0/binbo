//! The rclone config file holds OAuth tokens, so it is always encrypted.
//! Its password lives in the OS credential store.

use std::{fs, path::Path, process::Stdio};

use tokio::process::Command;

use crate::{
    error::{Error, Result},
    platform, random,
};

const SECRET_KEY: &str = "rclone-config-password";
const PASSWORD_VARIABLE: &str = "BINBO_CONFIG_PASS";
const ENCRYPTED_MARKER: &str = "RCLONE_ENCRYPT_V0:";

/// Reads the config password, creating one on first run.
pub fn stored_password(config: &Path) -> Result<String> {
    let platform = platform::current();
    if let Some(password) = platform.read_secret(SECRET_KEY)? {
        return Ok(password);
    }
    if is_encrypted(config)? {
        return Err(Error::Secret(format!(
            "the password for {} is missing. Move that file away to start over.",
            config.display()
        )));
    }
    let password = random::hex::<32>()?;
    platform.write_secret(SECRET_KEY, &password)?;
    Ok(password)
}

pub async fn ensure_encrypted(binary: &Path, config: &Path, password: &str) -> Result<()> {
    if is_encrypted(config)? {
        return Ok(());
    }
    if let Some(parent) = config.parent() {
        fs::create_dir_all(parent)?;
    }
    if !config.exists() {
        fs::write(config, "")?;
    }

    let platform = platform::current();
    let mut command = Command::new(binary);
    command
        .arg("--config")
        .arg(config)
        .arg("--password-command")
        .arg(platform.echo_env_command(PASSWORD_VARIABLE))
        .args(["config", "encryption", "set"])
        .env(PASSWORD_VARIABLE, password)
        .env_remove("RCLONE_CONFIG_PASS")
        .stdin(Stdio::null())
        .kill_on_drop(true);
    platform.prepare_child(&mut command);

    let output = command.output().await?;
    if !output.status.success() || !is_encrypted(config)? {
        return Err(Error::Rclone("could not encrypt the config file".into()));
    }
    Ok(())
}

fn is_encrypted(config: &Path) -> Result<bool> {
    match fs::read_to_string(config) {
        Ok(text) => Ok(text.lines().any(|line| line.trim() == ENCRYPTED_MARKER)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error.into()),
    }
}
