//! Windows facilities the installer needs: the per-user uninstall entry, shortcuts, known
//! folders, running copies of Nasti, the folder picker and a few system settings.

use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use windows::core::{Interface, HSTRING, PCWSTR, PWSTR};
use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM, MAX_PATH, WPARAM};
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CoTaskMemFree, IPersistFile, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED};
use windows::Win32::System::Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS};
use windows::Win32::System::Registry::{
    RegCloseKey, RegCreateKeyExW, RegDeleteTreeW, RegGetValueW, RegSetValueExW, HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE,
    KEY_WRITE, REG_DWORD, REG_OPTION_NON_VOLATILE, REG_SZ, RRF_RT_REG_DWORD, RRF_RT_REG_SZ,
};
use windows::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, TerminateProcess, WaitForSingleObject, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
    PROCESS_SYNCHRONIZE, PROCESS_TERMINATE,
};
use windows::Win32::UI::Shell::{
    FileOpenDialog, IFileOpenDialog, IShellItem, IShellLinkW, SHCreateItemFromParsingName, SHGetKnownFolderPath, ShellLink, FOLDERID_Desktop,
    FOLDERID_Programs, FOLDERID_UserProgramFiles, FOS_FORCEFILESYSTEM, FOS_PICKFOLDERS, KF_FLAG_DEFAULT, SIGDN_FILESYSPATH,
};
use windows::Win32::UI::WindowsAndMessaging::{EnumWindows, GetWindowThreadProcessId, IsWindowVisible, PostMessageW, WM_CLOSE};

pub const APP_EXE: &str = "nasti.exe";
pub const UNINSTALLER: &str = "uninstall.exe";
const UNINSTALL_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\Nasti";
const SHORTCUT: &str = "Nasti.lnk";

fn wide(text: &str) -> Vec<u16> {
    OsStr::new(text).encode_wide().chain(Some(0)).collect()
}

/// COM for this thread (shortcuts and dialogs need an apartment).
pub fn com() {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    }
}

fn read_string(root: HKEY, key: &str, name: &str) -> Option<String> {
    let (key, name) = (wide(key), wide(name));
    let mut size = 0u32;
    unsafe {
        RegGetValueW(root, PCWSTR(key.as_ptr()), PCWSTR(name.as_ptr()), RRF_RT_REG_SZ, None, None, Some(&mut size)).ok().ok()?;
        let mut buffer = vec![0u16; size as usize / 2 + 1];
        RegGetValueW(
            root,
            PCWSTR(key.as_ptr()),
            PCWSTR(name.as_ptr()),
            RRF_RT_REG_SZ,
            None,
            Some(buffer.as_mut_ptr().cast()),
            Some(&mut size),
        )
        .ok()
        .ok()?;
        let length = buffer.iter().position(|&c| c == 0).unwrap_or(buffer.len());
        Some(String::from_utf16_lossy(&buffer[..length]))
    }
}

fn read_dword(root: HKEY, key: &str, name: &str) -> Option<u32> {
    let (key, name) = (wide(key), wide(name));
    let mut value = 0u32;
    let mut size = 4u32;
    unsafe {
        RegGetValueW(
            root,
            PCWSTR(key.as_ptr()),
            PCWSTR(name.as_ptr()),
            RRF_RT_REG_DWORD,
            None,
            Some((&mut value as *mut u32).cast()),
            Some(&mut size),
        )
        .ok()
        .ok()?;
    }
    Some(value)
}

/// The Windows build number (22000 and up is Windows 11).
pub fn windows_build() -> u32 {
    read_string(HKEY_LOCAL_MACHINE, r"SOFTWARE\Microsoft\Windows NT\CurrentVersion", "CurrentBuildNumber")
        .and_then(|build| build.trim().parse().ok())
        .unwrap_or(0)
}

/// Whether apps use the dark theme.
pub fn dark_theme() -> bool {
    read_dword(HKEY_CURRENT_USER, r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize", "AppsUseLightTheme") == Some(0)
}

/// The language Nasti last told the installer (it passes `--lang` when it updates itself);
/// Chinese otherwise, as in the app.
pub fn saved_english() -> bool {
    read_string(HKEY_CURRENT_USER, UNINSTALL_KEY, "NastiLanguage").as_deref() == Some("en")
}

/// The Nasti this user has installed, from its uninstall entry.
pub struct Installed {
    pub version: String,
    pub dir: PathBuf,
    pub desktop_shortcut: bool,
}

pub fn installed() -> Option<Installed> {
    let dir = read_string(HKEY_CURRENT_USER, UNINSTALL_KEY, "InstallLocation")?;
    let dir = PathBuf::from(dir.trim().trim_matches('"'));
    if dir.as_os_str().is_empty() {
        return None;
    }
    Some(Installed {
        version: read_string(HKEY_CURRENT_USER, UNINSTALL_KEY, "DisplayVersion").unwrap_or_default(),
        desktop_shortcut: match read_dword(HKEY_CURRENT_USER, UNINSTALL_KEY, "NastiDesktopShortcut") {
            Some(value) => value != 0,
            None => shortcut_path(Folder::Desktop).is_some_and(|path| path.exists()),
        },
        dir,
    })
}

/// Write the entry in Settings → Apps.
pub fn register(dir: &Path, version: &str, size_kb: u32, desktop_shortcut: bool, english: bool) -> Result<(), String> {
    let quoted = |name: &str| format!("\"{}\"", dir.join(name).display());
    let today = {
        use windows::Win32::System::SystemInformation::GetLocalTime;
        let now = unsafe { GetLocalTime() };
        format!("{:04}{:02}{:02}", now.wYear, now.wMonth, now.wDay)
    };
    let strings = [
        ("DisplayName", "Nasti".to_owned()),
        ("DisplayVersion", version.to_owned()),
        ("Publisher", "Nasti".to_owned()),
        ("DisplayIcon", format!("{},0", quoted(APP_EXE))),
        ("InstallLocation", dir.display().to_string()),
        ("UninstallString", quoted(UNINSTALLER)),
        ("QuietUninstallString", format!("{} /S", quoted(UNINSTALLER))),
        ("URLInfoAbout", "https://github.com/xiaotwu/Nasti".to_owned()),
        ("HelpLink", "https://github.com/xiaotwu/Nasti/issues".to_owned()),
        ("InstallDate", today),
        ("NastiLanguage", if english { "en" } else { "zh-CN" }.to_owned()),
    ];
    let dwords = [
        ("EstimatedSize", size_kb),
        ("NoModify", 1),
        ("NoRepair", 1),
        ("NastiDesktopShortcut", desktop_shortcut as u32),
    ];
    let path = wide(UNINSTALL_KEY);
    let mut key = HKEY::default();
    unsafe {
        RegCreateKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(path.as_ptr()),
            None,
            PCWSTR::null(),
            REG_OPTION_NON_VOLATILE,
            KEY_WRITE,
            None,
            &mut key,
            None,
        )
        .ok()
        .map_err(|_| "无法写入卸载信息|Could not write the uninstall entry")?;
        let mut result = Ok(());
        for (name, value) in strings {
            let (name, value) = (wide(name), wide(&value));
            let bytes = std::slice::from_raw_parts(value.as_ptr().cast::<u8>(), value.len() * 2);
            result = result.and(RegSetValueExW(key, PCWSTR(name.as_ptr()), None, REG_SZ, Some(bytes)).ok());
        }
        for (name, value) in dwords {
            let name = wide(name);
            result = result.and(RegSetValueExW(key, PCWSTR(name.as_ptr()), None, REG_DWORD, Some(&value.to_le_bytes())).ok());
        }
        let _ = RegCloseKey(key);
        result.map_err(|_| "无法写入卸载信息|Could not write the uninstall entry".to_owned())
    }
}

pub fn unregister() {
    let path = wide(UNINSTALL_KEY);
    unsafe {
        let _ = RegDeleteTreeW(HKEY_CURRENT_USER, PCWSTR(path.as_ptr()));
    }
}

#[derive(Clone, Copy)]
pub enum Folder {
    /// %LOCALAPPDATA%\Programs
    UserPrograms,
    /// Start menu → All apps
    StartMenu,
    Desktop,
}

pub fn known_folder(folder: Folder) -> Option<PathBuf> {
    let id = match folder {
        Folder::UserPrograms => &FOLDERID_UserProgramFiles,
        Folder::StartMenu => &FOLDERID_Programs,
        Folder::Desktop => &FOLDERID_Desktop,
    };
    unsafe {
        let path: PWSTR = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None).ok()?;
        let result = path.to_string().ok().map(PathBuf::from);
        CoTaskMemFree(Some(path.0 as *const _));
        result
    }
}

pub fn default_dir() -> PathBuf {
    known_folder(Folder::UserPrograms)
        .or_else(|| std::env::var_os("LOCALAPPDATA").map(|dir| PathBuf::from(dir).join("Programs")))
        .unwrap_or_else(|| PathBuf::from(r"C:\Nasti"))
        .join("Nasti")
}

pub fn shortcut_path(folder: Folder) -> Option<PathBuf> {
    known_folder(folder).map(|dir| dir.join(SHORTCUT))
}

/// Create or refresh a shortcut to `target`.
pub fn create_shortcut(at: &Path, target: &Path) -> Result<(), String> {
    let failed = |_| "无法创建快捷方式|Could not create the shortcut".to_owned();
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).map_err(failed)?;
        let target_w = HSTRING::from(target.as_os_str());
        link.SetPath(&target_w).map_err(failed)?;
        if let Some(dir) = target.parent() {
            link.SetWorkingDirectory(&HSTRING::from(dir.as_os_str())).map_err(failed)?;
        }
        link.SetDescription(&HSTRING::from("Nasti")).map_err(failed)?;
        link.SetIconLocation(&target_w, 0).map_err(failed)?;
        let file: IPersistFile = link.cast().map_err(failed)?;
        file.Save(&HSTRING::from(at.as_os_str()), true).map_err(failed)
    }
}

/// Remove a shortcut if it still points into `dir`.
pub fn remove_shortcut(at: &Path, dir: &Path) {
    if !at.exists() {
        return;
    }
    let points_here = unsafe {
        (|| -> windows::core::Result<bool> {
            let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
            let file: IPersistFile = link.cast()?;
            file.Load(&HSTRING::from(at.as_os_str()), windows::Win32::System::Com::STGM_READ)?;
            let mut buffer = [0u16; MAX_PATH as usize];
            link.GetPath(&mut buffer, std::ptr::null_mut(), 0)?;
            let length = buffer.iter().position(|&c| c == 0).unwrap_or(buffer.len());
            Ok(inside(Path::new(&String::from_utf16_lossy(&buffer[..length])), dir))
        })()
        .unwrap_or(false)
    };
    if points_here {
        let _ = std::fs::remove_file(at);
    }
}

fn inside(path: &Path, dir: &Path) -> bool {
    let (path, dir) = (path.to_string_lossy().to_lowercase(), dir.to_string_lossy().to_lowercase());
    let dir = dir.trim_end_matches('\\');
    path.len() > dir.len() && path.starts_with(dir) && path.as_bytes()[dir.len()] == b'\\'
}

/// Running processes whose executable lies in `dir`.
pub fn running_in(dir: &Path) -> Vec<u32> {
    let mut found = Vec::new();
    let me = std::process::id();
    unsafe {
        let Ok(snapshot) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return found };
        let mut entry = PROCESSENTRY32W { dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut more = Process32FirstW(snapshot, &mut entry).is_ok();
        while more {
            let pid = entry.th32ProcessID;
            if pid != me && pid != 0 {
                if let Ok(process) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) {
                    let mut buffer = [0u16; 1024];
                    let mut size = buffer.len() as u32;
                    if QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, PWSTR(buffer.as_mut_ptr()), &mut size).is_ok()
                        && inside(Path::new(&String::from_utf16_lossy(&buffer[..size as usize])), dir)
                    {
                        found.push(pid);
                    }
                    let _ = CloseHandle(process);
                }
            }
            more = Process32NextW(snapshot, &mut entry).is_ok();
        }
        let _ = CloseHandle(snapshot);
    }
    found
}

/// Wait up to `wait` for the processes running from `dir` to end by themselves, then ask their
/// windows to close, and finally end them.
pub fn stop_running(dir: &Path, wait: Duration) -> Result<(), String> {
    let deadline = Instant::now() + wait;
    while !running_in(dir).is_empty() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(200));
    }
    let pids = running_in(dir);
    if pids.is_empty() {
        return Ok(());
    }
    for &pid in &pids {
        close_windows(pid);
    }
    let deadline = Instant::now() + Duration::from_secs(6);
    while !running_in(dir).is_empty() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(200));
    }
    for pid in running_in(dir) {
        unsafe {
            if let Ok(process) = OpenProcess(PROCESS_TERMINATE | PROCESS_SYNCHRONIZE, false, pid) {
                let _ = TerminateProcess(process, 1);
                WaitForSingleObject(process, 3000);
                let _ = CloseHandle(process);
            }
        }
    }
    if running_in(dir).is_empty() {
        Ok(())
    } else {
        Err("Nasti 仍在运行，请关闭后重试|Nasti is still running. Close it and try again".into())
    }
}

fn close_windows(pid: u32) {
    unsafe extern "system" fn each(hwnd: HWND, target: LPARAM) -> windows::core::BOOL {
        let mut pid = 0u32;
        unsafe {
            GetWindowThreadProcessId(hwnd, Some(&mut pid));
            if pid == target.0 as u32 && IsWindowVisible(hwnd).as_bool() {
                let _ = PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0));
            }
        }
        true.into()
    }
    unsafe {
        let _ = EnumWindows(Some(each), LPARAM(pid as isize));
    }
}

/// Ask for a folder; `None` when cancelled.
pub fn pick_folder(owner: HWND, start: &Path) -> Option<PathBuf> {
    unsafe {
        let dialog: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()?;
        let options = dialog.GetOptions().ok()?;
        dialog.SetOptions(options | FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM).ok()?;
        let mut existing = start;
        while !existing.exists() {
            existing = existing.parent()?;
        }
        if let Ok(item) = SHCreateItemFromParsingName::<_, _, IShellItem>(&HSTRING::from(existing.as_os_str()), None) {
            let _ = dialog.SetFolder(&item);
        }
        dialog.Show(Some(owner)).ok()?;
        let path = dialog.GetResult().ok()?.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
        let result = path.to_string().ok().map(PathBuf::from);
        CoTaskMemFree(Some(path.0 as *const _));
        result
    }
}

/// Free bytes on the volume holding `path` (or its nearest existing parent).
pub fn free_space(path: &Path) -> Option<u64> {
    use windows::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
    let mut existing = path;
    while !existing.exists() {
        existing = existing.parent()?;
    }
    let mut free = 0u64;
    unsafe { GetDiskFreeSpaceExW(&HSTRING::from(existing.as_os_str()), Some(&mut free), None, None).ok()? };
    Some(free)
}

/// Round the window corners (Windows 11).
pub fn round_corners(hwnd: HWND) {
    use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND, DWM_WINDOW_CORNER_PREFERENCE};
    unsafe {
        let preference = DWMWCP_ROUND;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            (&preference as *const DWM_WINDOW_CORNER_PREFERENCE).cast(),
            std::mem::size_of_val(&preference) as u32,
        );
    }
}

/// Delete `files` once this process has ended (a running executable cannot delete itself).
pub fn delete_after_exit(files: &[&Path]) {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let mut script = String::from("ping 127.0.0.1 -n 3 > nul");
    for file in files {
        let target = file.display();
        if file.is_dir() {
            script.push_str(&format!(" & rmdir /s /q \"{target}\""));
        } else {
            script.push_str(&format!(" & del /f /q \"{target}\""));
        }
    }
    let system = std::env::var_os("SystemRoot").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(r"C:\Windows"));
    let _ = std::process::Command::new(system.join(r"System32\cmd.exe"))
        .raw_arg(format!("/d /c \"{script}\""))
        .creation_flags(CREATE_NO_WINDOW)
        .spawn();
}
