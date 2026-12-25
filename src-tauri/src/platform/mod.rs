//! Everything that differs between operating systems lives here.

use std::path::{Path, PathBuf};

use tokio::process::{Child, Command};

use crate::{error::Result, sign_in::Popup};

#[cfg(windows)]
mod windows;

/// Given to the copy started at sign-in, which stays in the tray.
pub const BACKGROUND_ARGUMENT: &str = "--background";

/// Given to the copy Windows opens once a day to sync.
pub const DAILY_ARGUMENT: &str = "--daily";

/// A rectangle on screen in physical pixels, and how many of those make a logical one.
pub struct Area {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    pub scale: f64,
}

pub trait Platform: Send + Sync {
    /// Adds or removes this program from what starts when the user signs in.
    fn set_autostart(&self, enabled: bool) -> Result<()>;

    /// Has Binbo opened every day this many minutes after midnight, or no longer.
    fn set_daily_run(&self, at: Option<u64>) -> Result<()>;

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

    /// The name on disk of a path segment as rclone reports it. rclone swaps
    /// characters this file system cannot store for look-alikes.
    fn rclone_disk_name(&self, segment: &str) -> String;

    /// Moves files or folders to the recycle bin. Never deletes permanently
    /// without the system asking the user first.
    fn recycle(&self, paths: &[PathBuf]) -> Result<()>;

    fn has_recycle_bin(&self, path: &Path) -> bool;

    /// Folders that belong to the operating system or installed programs.
    fn system_folders(&self) -> Vec<PathBuf>;

    /// Whether the helper that mounting a drive needs is installed.
    fn can_mount(&self) -> bool;

    /// Where to get that helper.
    fn mount_helper_page(&self) -> &'static str;

    /// Letters nothing on this PC is using.
    fn free_drive_letters(&self) -> Vec<char>;

    /// Where rclone mounts a drive given a letter.
    fn mount_point(&self, letter: char) -> String;

    fn is_on_drive(&self, path: &Path, letter: char) -> bool;

    /// Shows a web address in a small, bare window of the user's own browser,
    /// centred on `over`. `None` if their browser has no such window.
    fn open_popup(&self, url: &str, over: Area) -> Option<Box<dyn Popup>>;

    /// A message box, for a failure that leaves no window to show it in.
    fn show_error(&self, message: &str);

    fn read_secret(&self, key: &str) -> Result<Option<String>>;
    fn write_secret(&self, key: &str, value: &str) -> Result<()>;
}

#[cfg(windows)]
pub fn current() -> &'static dyn Platform {
    &windows::Windows
}

#[cfg(not(windows))]
compile_error!("Binbo only supports Windows so far; add a Platform implementation.");
