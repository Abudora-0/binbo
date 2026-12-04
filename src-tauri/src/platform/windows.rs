use std::{io, mem, ptr, sync::OnceLock};

use keyring::Entry;
use tokio::process::{Child, Command};
use windows_sys::Win32::{
    Foundation::HANDLE,
    System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation,
        SetInformationJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
        JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, JOB_OBJECT_LIMIT_SILENT_BREAKAWAY_OK,
    },
};

use super::Platform;
use crate::error::{Error, Result};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const CREDENTIAL_SERVICE: &str = "app.binbo.desktop";

pub struct Windows;

impl Platform for Windows {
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
