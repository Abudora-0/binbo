//! Everything that differs between operating systems lives here.
//! Autostart, mounting and tray behaviour join this trait in later milestones.

use tokio::process::{Child, Command};

use crate::error::Result;

#[cfg(windows)]
mod windows;

pub trait Platform: Send + Sync {
    /// File name of the bundled rclone binary next to our executable.
    fn rclone_file_name(&self) -> &'static str;

    /// Adjusts a command before spawning, for example to hide console windows.
    fn prepare_child(&self, command: &mut Command);

    /// Makes sure the child cannot outlive this process, even if we crash.
    fn bind_to_lifetime(&self, child: &Child) -> Result<()>;

    /// An rclone `--password-command` that prints the named environment variable,
    /// so the password never appears on a command line.
    fn echo_env_command(&self, variable: &str) -> String;

    /// Makes a name from elsewhere safe to create on this file system.
    fn local_file_name(&self, name: &str) -> String;

    fn read_secret(&self, key: &str) -> Result<Option<String>>;
    fn write_secret(&self, key: &str, value: &str) -> Result<()>;
}

#[cfg(windows)]
pub fn current() -> &'static dyn Platform {
    &windows::Windows
}

#[cfg(not(windows))]
compile_error!("Binbo only supports Windows so far; add a Platform implementation.");
