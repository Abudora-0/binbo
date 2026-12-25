use std::{
    env, fs, io, mem,
    os::windows::{ffi::OsStrExt, process::CommandExt},
    path::{Component, Path, PathBuf, Prefix},
    process::{self, Output},
    ptr,
    sync::{
        atomic::{AtomicUsize, Ordering},
        Arc, OnceLock,
    },
    thread,
    time::{Duration, Instant},
};

use keyring::Entry;
use tokio::process::{Child, Command};
use windows_sys::{
    core::{BOOL, PCWSTR},
    w,
    Win32::{
        Foundation::{CloseHandle, ERROR_FILE_NOT_FOUND, ERROR_SUCCESS, HANDLE, HWND, LPARAM},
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
            Threading::{
                OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION,
            },
        },
        UI::{
            Shell::{
                AssocQueryStringW, SHFileOperationW, ASSOCF_IS_PROTOCOL, ASSOCSTR_EXECUTABLE,
                FOF_ALLOWUNDO, FOF_NOCONFIRMATION, FOF_NOERRORUI, FOF_SILENT, FOF_WANTNUKEWARNING,
                FO_DELETE, SHFILEOPSTRUCTW,
            },
            WindowsAndMessaging::{
                EnumWindows, GetClassNameW, GetWindowTextW, GetWindowThreadProcessId,
                IsWindowVisible, MessageBoxW, PostMessageW, SetForegroundWindow, SetWindowPos,
                ShowWindow, HWND_TOP, MB_ICONERROR, MB_OK, SWP_SHOWWINDOW, SW_RESTORE, WM_CLOSE,
            },
        },
    },
};

use super::{Area, Platform, BACKGROUND_ARGUMENT, DAILY_ARGUMENT};
use crate::{
    error::{Error, Result},
    sign_in::{self, Popup},
};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
/// Also named in the installer hooks, which remove it on uninstall.
const DAILY_TASK: &str = "Binbo daily sync";
const CREDENTIAL_SERVICE: &str = "app.binbo.desktop";
const DRIVE_FIXED: u32 = 3;
const RUN_KEY: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
const RUN_VALUE: PCWSTR = w!("Binbo");
const WINFSP_KEY: PCWSTR = w!("SOFTWARE\\WOW6432Node\\WinFsp");
const WINFSP_VALUE: PCWSTR = w!("InstallDir");
/// Browsers built on Chromium, which can show one page in a bare window.
const APP_WINDOW_BROWSERS: [&str; 4] = ["brave.exe", "chrome.exe", "msedge.exe", "vivaldi.exe"];
const CHROMIUM_CLASS: &str = "Chrome_WidgetWin_1";
/// In logical pixels.
const POPUP_SIZE: (i32, i32) = (500, 720);
const POPUP_SEARCH: Duration = Duration::from_secs(10);
const POPUP_POLL: Duration = Duration::from_millis(100);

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

    fn set_daily_run(&self, at: Option<u64>) -> Result<()> {
        let Some(at) = at else {
            if !schtasks(&["/Query", "/TN", DAILY_TASK])?.status.success() {
                return Ok(());
            }
            return expect_done(schtasks(&["/Delete", "/TN", DAILY_TASK, "/F"])?);
        };
        // A definition file, as the command line cannot ask for a missed run to be
        // caught up. Task Scheduler reads it as UTF-16.
        let definition = daily_task(&env::current_exe()?, at);
        let bytes: Vec<u8> = [0xFEFF_u16]
            .into_iter()
            .chain(definition.encode_utf16())
            .flat_map(u16::to_le_bytes)
            .collect();
        let file = env::temp_dir().join("binbo-daily-task.xml");
        fs::write(&file, bytes)?;
        let path = file.display().to_string();
        let created = schtasks(&["/Create", "/TN", DAILY_TASK, "/XML", &path, "/F"]);
        let _ = fs::remove_file(&file);
        expect_done(created?)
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

    fn open_popup(&self, url: &str, over: Area) -> Option<Box<dyn Popup>> {
        let browser = default_browser()?;
        let name = browser.file_name()?.to_str()?.to_owned();
        if !APP_WINDOW_BROWSERS
            .iter()
            .any(|known| name.eq_ignore_ascii_case(known))
        {
            return None;
        }
        let before = windows_of(&name);
        let (width, height) = POPUP_SIZE;
        std::process::Command::new(&browser)
            .arg(format!("--app={url}"))
            // Only heeded when this starts the browser. A running one is resized below.
            .arg(format!("--window-size={width},{height}"))
            .spawn()
            .map_err(|error| log::warn!("could not open a sign-in window: {error}"))
            .ok()?;
        let popup = BrowserWindow {
            browser: name,
            handle: Arc::default(),
        };
        popup.find(before, over);
        Some(Box::new(popup))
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

/// A window opened by `open_popup`. Zero until it has been found on screen.
struct BrowserWindow {
    browser: String,
    handle: Arc<AtomicUsize>,
}

impl BrowserWindow {
    /// Looks for the window that was not there before, then sizes and places it.
    fn find(&self, before: Vec<usize>, over: Area) {
        let (browser, handle) = (self.browser.clone(), self.handle.clone());
        thread::spawn(move || {
            let started = Instant::now();
            while started.elapsed() < POPUP_SEARCH {
                thread::sleep(POPUP_POLL);
                let new = windows_of(&browser).into_iter().find(|window| {
                    let title = title_of(*window);
                    !before.contains(window) && !title.is_empty() && !is_ordinary_window(&title)
                });
                if let Some(window) = new {
                    place(window, &over);
                    handle.store(window, Ordering::Release);
                    return;
                }
            }
        });
    }

    /// The window, if it has been found and is still the browser's.
    fn open(&self) -> Option<Option<usize>> {
        match self.handle.load(Ordering::Acquire) {
            0 => None,
            window => Some(is_browser_window(window, &self.browser).then_some(window)),
        }
    }
}

impl Popup for BrowserWindow {
    fn window(&self) -> sign_in::Window {
        match self.open() {
            None => sign_in::Window::Unseen,
            Some(None) => sign_in::Window::Closed,
            Some(Some(window)) => sign_in::Window::Showing(title_of(window)),
        }
    }

    fn close(&self) {
        if let Some(Some(window)) = self.open() {
            // SAFETY: a handle that has gone stale only makes this fail.
            unsafe { PostMessageW(window as HWND, WM_CLOSE, 0, 0) };
        }
    }
}

/// The program that opens web addresses for this user.
fn default_browser() -> Option<PathBuf> {
    let mut path = [0u16; 1024];
    let mut length = path.len() as u32;
    // SAFETY: the names are null-terminated and `length` is the size of `path`.
    let status = unsafe {
        AssocQueryStringW(
            ASSOCF_IS_PROTOCOL,
            ASSOCSTR_EXECUTABLE,
            w!("https"),
            w!("open"),
            path.as_mut_ptr(),
            &mut length,
        )
    };
    (status >= 0).then(|| PathBuf::from(from_wide(&path)))
}

/// The visible windows of a browser built on Chromium.
fn windows_of(browser: &str) -> Vec<usize> {
    unsafe extern "system" fn collect(window: HWND, list: LPARAM) -> BOOL {
        // SAFETY: `list` is the vector given to EnumWindows, alive for the whole call.
        let list = unsafe { &mut *(list as *mut Vec<usize>) };
        list.push(window as usize);
        1
    }
    let mut windows: Vec<usize> = Vec::new();
    // SAFETY: `collect` only uses the pointer while this call lasts.
    unsafe { EnumWindows(Some(collect), ptr::from_mut(&mut windows) as LPARAM) };
    windows.retain(|window| is_browser_window(*window, browser));
    windows
}

fn is_browser_window(window: usize, browser: &str) -> bool {
    let window = window as HWND;
    let mut class = [0u16; 64];
    // SAFETY: the buffer's length is passed with it, and a stale handle only fails.
    let visible = unsafe {
        GetClassNameW(window, class.as_mut_ptr(), class.len() as i32);
        IsWindowVisible(window) != 0
    };
    visible
        && from_wide(&class) == CHROMIUM_CLASS
        && program_of(window).is_some_and(|program| {
            program
                .file_name()
                .is_some_and(|name| name.eq_ignore_ascii_case(browser))
        })
}

/// The executable that owns a window.
fn program_of(window: HWND) -> Option<PathBuf> {
    let mut path = [0u16; 1024];
    let mut length = path.len() as u32;
    // SAFETY: the process handle is closed before returning, and `length` is the
    // size of `path`.
    let found = unsafe {
        let mut process_id = 0;
        GetWindowThreadProcessId(window, &mut process_id);
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, process_id);
        if process.is_null() {
            return None;
        }
        let found = QueryFullProcessImageNameW(process, 0, path.as_mut_ptr(), &mut length);
        CloseHandle(process);
        found
    };
    (found != 0).then(|| PathBuf::from(from_wide(&path)))
}

fn title_of(window: usize) -> String {
    let mut title = [0u16; 256];
    // SAFETY: the buffer's length is passed with it.
    unsafe { GetWindowTextW(window as HWND, title.as_mut_ptr(), title.len() as i32) };
    from_wide(&title)
}

/// Whether a title is that of a normal browser window, which names the browser last.
fn is_ordinary_window(title: &str) -> bool {
    title.rsplit_once(" - ").is_some_and(|(_, last)| {
        ["Brave", "Chrome", "Edge", "Vivaldi"]
            .iter()
            .any(|browser| last.ends_with(browser))
    })
}

fn place(window: usize, over: &Area) {
    let window = window as HWND;
    let width = (f64::from(POPUP_SIZE.0) * over.scale).round() as i32;
    let height = (f64::from(POPUP_SIZE.1) * over.scale).round() as i32;
    let x = over.x + (over.width - width) / 2;
    let y = over.y + ((over.height - height) / 2).max(0);
    // SAFETY: a handle that has gone stale only makes these fail.
    unsafe {
        ShowWindow(window, SW_RESTORE);
        SetWindowPos(window, HWND_TOP, x, y, width, height, SWP_SHOWWINDOW);
        SetForegroundWindow(window);
    }
}

/// Reads a null-terminated wide string out of a buffer.
fn from_wide(buffer: &[u16]) -> String {
    let end = buffer
        .iter()
        .position(|&unit| unit == 0)
        .unwrap_or(buffer.len());
    String::from_utf16_lossy(&buffer[..end])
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

fn schtasks(arguments: &[&str]) -> Result<Output> {
    Ok(process::Command::new("schtasks")
        .args(arguments)
        .creation_flags(CREATE_NO_WINDOW)
        .output()?)
}

fn expect_done(output: Output) -> Result<()> {
    if output.status.success() {
        return Ok(());
    }
    log::warn!("schtasks: {}", String::from_utf8_lossy(&output.stderr));
    Err(Error::Invalid(
        "Windows did not accept the daily run. It can be tried again from Settings.".into(),
    ))
}

/// Runs while the user is signed in, also on battery, and late if the time was missed.
fn daily_task(program: &Path, at: u64) -> String {
    let program = program
        .display()
        .to_string()
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;");
    let (hour, minute) = (at / 60, at % 60);
    format!(
        r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <RegistrationInfo><Description>Opens Binbo to sync your folders, then closes it.</Description></RegistrationInfo>
  <Triggers>
    <CalendarTrigger>
      <StartBoundary>2026-01-01T{hour:02}:{minute:02}:00</StartBoundary>
      <ScheduleByDay><DaysInterval>1</DaysInterval></ScheduleByDay>
    </CalendarTrigger>
  </Triggers>
  <Principals>
    <Principal id="Author"><LogonType>InteractiveToken</LogonType><RunLevel>LeastPrivilege</RunLevel></Principal>
  </Principals>
  <Settings>
    <MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
    <StartWhenAvailable>true</StartWhenAvailable>
    <ExecutionTimeLimit>PT0S</ExecutionTimeLimit>
  </Settings>
  <Actions Context="Author">
    <Exec><Command>{program}</Command><Arguments>{DAILY_ARGUMENT}</Arguments></Exec>
  </Actions>
</Task>
"#
    )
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
        // Breakaway keeps anything rclone starts for the user out of the job.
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
    fn tells_a_popup_from_a_normal_browser_window() {
        assert!(is_ordinary_window("New Tab - Brave"));
        assert!(is_ordinary_window("Mail - Google Chrome"));
        assert!(is_ordinary_window(
            "Docs - Personal - Microsoft\u{200b} Edge"
        ));
        assert!(!is_ordinary_window("Sign in - Google Accounts"));
        assert!(!is_ordinary_window("Binbo is connected"));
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
