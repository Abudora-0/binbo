use std::{
    env, io, mem,
    os::windows::ffi::OsStrExt,
    path::{Component, Path, PathBuf, Prefix},
    ptr,
    sync::OnceLock,
};

use keyring::Entry;
use tokio::process::{Child, Command};
use windows_sys::{
    core::PCWSTR,
    w,
    Win32::{
        Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS, HANDLE},
        Storage::FileSystem::{GetDriveTypeW, GetLogicalDrives},
        System::{
            JobObjects::{
                AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation,
                SetInformationJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
                JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, JOB_OBJECT_LIMIT_SILENT_BREAKAWAY_OK,
            },
            Registry::{
                RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW, HKEY_CURRENT_USER,
                HKEY_LOCAL_MACHINE, REG_SZ, RRF_RT_REG_SZ,
            },
        },
        UI::{
            Shell::{
                SHFileOperationW, FOF_ALLOWUNDO, FOF_NOCONFIRMATION, FOF_NOERRORUI, FOF_SILENT,
                FOF_WANTNUKEWARNING, FO_DELETE, SHFILEOPSTRUCTW,
            },
            WindowsAndMessaging::{MessageBoxW, MB_ICONERROR, MB_OK},
        },
    },
};

use super::{Platform, BACKGROUND_ARGUMENT};
use crate::error::{Error, Result};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const CREDENTIAL_SERVICE: &str = "app.binbo.desktop";
const DRIVE_FIXED: u32 = 3;
const RUN_KEY: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
const RUN_VALUE: PCWSTR = w!("Binbo");
const WINFSP_KEY: PCWSTR = w!("SOFTWARE\\WOW6432Node\\WinFsp");
const WINFSP_VALUE: PCWSTR = w!("InstallDir");

pub struct Windows;

impl Platform for Windows {
    fn set_autostart(&self, enabled: bool) -> Result<()> {
        let status = if enabled {
            let command = run_command(&env::current_exe()?);
            // SAFETY: the names and `command` are null-terminated, and the size is in bytes.
            unsafe {
                RegSetKeyValueW(
                    HKEY_CURRENT_USER,
                    RUN_KEY,
                    RUN_VALUE,
                    REG_SZ,
                    command.as_ptr().cast(),
                    mem::size_of_val(command.as_slice()) as u32,
                )
            }
        } else {
            // SAFETY: both names are null-terminated.
            match unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN_KEY, RUN_VALUE) } {
                ERROR_FILE_NOT_FOUND => ERROR_SUCCESS,
                status => status,
            }
        };
        if status != ERROR_SUCCESS {
            return Err(io::Error::from_raw_os_error(status as i32).into());
        }
        Ok(())
    }

    fn rclone_file_name(&self) -> &'static str {
        "rclone.exe"
    }

    fn prepare_child(&self, command: &mut Command) {
        command.creation_flags(CREATE_NO_WINDOW);
    }

    fn bind_to_lifetime(&self, child: &Child) -> Result<()> {
        let process = child
            .raw_handle()
            .ok_or_else(|| Error::Rclone("process exited during startup".into()))?;
        // SAFETY: both handles are valid for the duration of the call.
        let assigned = unsafe { AssignProcessToJobObject(job()? as HANDLE, process as HANDLE) };
        if assigned == 0 {
            return Err(io::Error::last_os_error().into());
        }
        Ok(())
    }

    fn echo_env_command(&self, variable: &str) -> String {
        format!("cmd /c echo %{variable}%")
    }

    fn local_file_name(&self, name: &str) -> String {
        let cleaned: String = name
            .chars()
            .map(|c| match c {
                '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => '_',
                c if c.is_control() => '_',
                c => c,
            })
            .collect();
        // Windows silently drops trailing dots and spaces.
        match cleaned.trim_end_matches(['.', ' ']) {
            "" => "_".into(),
            trimmed => trimmed.into(),
        }
    }

    fn rclone_disk_name(&self, segment: &str) -> String {
        let last = segment.chars().count().saturating_sub(1);
        segment
            .chars()
            .enumerate()
            .map(|(index, c)| match c {
                '<' => '\u{ff1c}',
                '>' => '\u{ff1e}',
                '"' => '\u{ff02}',
                ':' => '\u{ff1a}',
                '?' => '\u{ff1f}',
                '*' => '\u{ff0a}',
                '|' => '\u{ff5c}',
                '\\' => '\u{ff3c}',
                ' ' if index == last => '\u{2420}',
                '.' if index == last => '\u{ff0e}',
                '\u{7f}' => '\u{2421}',
                c if c < ' ' => char::from_u32(0x2400 + c as u32).unwrap_or(c),
                c => c,
            })
            .collect()
    }

    fn recycle(&self, paths: &[PathBuf]) -> Result<()> {
        if paths.is_empty() {
            return Ok(());
        }
        // The shell takes a list of full paths, each ending in a null, then one more.
        let mut list: Vec<u16> = Vec::new();
        for path in paths {
            if !path.is_absolute() {
                return Err(Error::Invalid(format!(
                    "{} is not a full path.",
                    path.display()
                )));
            }
            list.extend(path.as_os_str().encode_wide());
            list.push(0);
        }
        list.push(0);

        // SAFETY: a zeroed struct is valid, and `list` outlives the call.
        let (status, aborted) = unsafe {
            let mut operation: SHFILEOPSTRUCTW = mem::zeroed();
            operation.wFunc = FO_DELETE;
            operation.pFrom = list.as_ptr();
            operation.fFlags = (FOF_ALLOWUNDO
                | FOF_NOCONFIRMATION
                | FOF_NOERRORUI
                | FOF_SILENT
                | FOF_WANTNUKEWARNING) as u16;
            let status = SHFileOperationW(&mut operation);
            (status, operation.fAnyOperationsAborted != 0)
        };
        if status != 0 || aborted {
            return Err(Error::Invalid(
                "Windows could not move every file to the Recycle Bin.".into(),
            ));
        }
        Ok(())
    }

    fn has_recycle_bin(&self, path: &Path) -> bool {
        let Some(letter) = drive_letter(path) else {
            return false;
        };
        let root: Vec<u16> = format!("{letter}:\\\0").encode_utf16().collect();
        // SAFETY: `root` is a null-terminated string.
        unsafe { GetDriveTypeW(root.as_ptr()) == DRIVE_FIXED }
    }

    fn system_folders(&self) -> Vec<PathBuf> {
        [
            "SystemRoot",
            "ProgramFiles",
            "ProgramFiles(x86)",
            "ProgramData",
        ]
        .iter()
        .filter_map(env::var_os)
        .map(PathBuf::from)
        .collect()
    }

    fn can_mount(&self) -> bool {
        let mut size = 0;
        // SAFETY: the names are null-terminated, and without a buffer only the size is read.
        let status = unsafe {
            RegGetValueW(
                HKEY_LOCAL_MACHINE,
                WINFSP_KEY,
                WINFSP_VALUE,
                RRF_RT_REG_SZ,
                ptr::null_mut(),
                ptr::null_mut(),
                &mut size,
            )
        };
        status == ERROR_SUCCESS
    }

    fn mount_helper_page(&self) -> &'static str {
        "https://winfsp.dev/rel/"
    }

    fn free_drive_letters(&self) -> Vec<char> {
        // SAFETY: takes no arguments. Bit 0 stands for A, and so on.
        let used = unsafe { GetLogicalDrives() };
        // A to C are kept for floppies and Windows.
        ('D'..='Z')
            .filter(|letter| used & (1 << (u32::from(*letter) - u32::from('A'))) == 0)
            .collect()
    }

    fn mount_point(&self, letter: char) -> String {
        format!("{letter}:")
    }

    fn is_on_drive(&self, path: &Path, letter: char) -> bool {
        drive_letter(path).is_some_and(|found| found.eq_ignore_ascii_case(&letter))
    }

    fn show_error(&self, message: &str) {
        let wide = |text: &str| -> Vec<u16> { text.encode_utf16().chain([0]).collect() };
        let (message, title) = (wide(message), wide("Binbo"));
        // SAFETY: both strings are null-terminated and outlive the call.
        unsafe {
            MessageBoxW(
                ptr::null_mut(),
                message.as_ptr(),
                title.as_ptr(),
                MB_OK | MB_ICONERROR,
            );
        }
    }

    fn read_secret(&self, key: &str) -> Result<Option<String>> {
        match entry(key)?.get_password() {
            Ok(value) => Ok(Some(value)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(error) => Err(Error::Secret(error.to_string())),
        }
    }

    fn write_secret(&self, key: &str, value: &str) -> Result<()> {
        entry(key)?
            .set_password(value)
            .map_err(|error| Error::Secret(error.to_string()))
    }
}

fn drive_letter(path: &Path) -> Option<char> {
    let Some(Component::Prefix(prefix)) = path.components().next() else {
        return None;
    };
    match prefix.kind() {
        Prefix::Disk(letter) | Prefix::VerbatimDisk(letter) => Some(char::from(letter)),
        _ => None,
    }
}

/// The program quoted for the Run key, as a null-terminated wide string.
fn run_command(program: &Path) -> Vec<u16> {
    let mut command: Vec<u16> = "\"".encode_utf16().collect();
    command.extend(program.as_os_str().encode_wide());
    command.extend(format!("\" {BACKGROUND_ARGUMENT}\0").encode_utf16());
    command
}

fn entry(key: &str) -> Result<Entry> {
    Entry::new(CREDENTIAL_SERVICE, key).map_err(|error| Error::Secret(error.to_string()))
}

/// One job object for the whole app. Windows closes the handle when we exit,
/// which kills every process in the job.
fn job() -> Result<usize> {
    static JOB: OnceLock<usize> = OnceLock::new();
    if let Some(job) = JOB.get() {
        return Ok(*job);
    }

    // SAFETY: plain Win32 calls with a correctly sized, zero-initialised struct.
    let handle = unsafe {
        let handle = CreateJobObjectW(ptr::null(), ptr::null());
        if handle.is_null() {
            return Err(io::Error::last_os_error().into());
        }
        let mut limits: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = mem::zeroed();
        // Breakaway keeps a browser opened by rclone during sign-in out of the job.
        limits.BasicLimitInformation.LimitFlags =
            JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE | JOB_OBJECT_LIMIT_SILENT_BREAKAWAY_OK;
        let configured = SetInformationJobObject(
            handle,
            JobObjectExtendedLimitInformation,
            ptr::from_ref(&limits).cast(),
            mem::size_of_val(&limits) as u32,
        );
        if configured == 0 {
            return Err(io::Error::last_os_error().into());
        }
        handle
    };
    Ok(*JOB.get_or_init(|| handle as usize))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quotes_the_program_started_at_sign_in() {
        let command = run_command(Path::new(r"C:\Program Files\Binbo\binbo.exe"));
        assert_eq!(
            String::from_utf16(&command).unwrap(),
            "\"C:\\Program Files\\Binbo\\binbo.exe\" --background\0"
        );
    }

    #[test]
    fn offers_only_letters_nothing_uses() {
        let free = Windows.free_drive_letters();
        let system = env::var("SystemDrive").unwrap();
        assert!(!free.contains(&system.chars().next().unwrap()));
        assert!(Windows.is_on_drive(Path::new(r"g:\a"), 'G'));
        assert!(!Windows.is_on_drive(Path::new(r"\\server\share"), 'G'));
    }

    #[test]
    fn maps_rclone_names_to_the_names_on_disk() {
        assert_eq!(
            Windows.rclone_disk_name("a:b?*.txt "),
            "a\u{ff1a}b\u{ff1f}\u{ff0a}.txt\u{2420}"
        );
        assert_eq!(Windows.rclone_disk_name("v1."), "v1\u{ff0e}");
        assert_eq!(Windows.rclone_disk_name("plain name.txt"), "plain name.txt");
    }
}
