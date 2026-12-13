//! Installing, updating and removing Nasti for the current user.

use crate::payload;
use crate::system::{self, Folder, APP_EXE, UNINSTALLER};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

pub struct Options {
    pub dir: PathBuf,
    pub desktop_shortcut: bool,
    /// Started by Nasti's own updater: wait for it to quit instead of asking.
    pub update: bool,
    pub english: bool,
}

/// What the progress bar shows.
#[derive(Clone, Copy)]
pub enum Step {
    Closing,
    Copying,
    Finishing,
}

impl Step {
    pub fn key(self) -> &'static str {
        match self {
            Step::Closing => "closing",
            Step::Copying => "copying",
            Step::Finishing => "finishing",
        }
    }
}

pub fn install(options: &Options, report: &mut dyn FnMut(f64, Step)) -> Result<(), String> {
    system::com();
    let dir = &options.dir;
    let previous = system::installed();
    report(0.0, Step::Closing);
    // Nasti's updater quits right after starting this installer; otherwise the window has
    // already asked to close it.
    let wait = if options.update { Duration::from_secs(20) } else { Duration::from_secs(2) };
    system::stop_running(dir, wait)?;
    if let Some(previous) = previous.as_ref().filter(|previous| !same_dir(&previous.dir, dir)) {
        system::stop_running(&previous.dir, Duration::from_secs(2))?;
    }

    report(0.02, Step::Copying);
    fs::create_dir_all(dir).map_err(|error| format!("无法创建安装目录：{error}|Could not create the install folder: {error}"))?;
    remove_leftovers(dir);
    let total = payload::summary().bytes.max(1) as f64;
    let mut set_aside = payload::extract(dir, |written| report(0.02 + 0.88 * written as f64 / total, Step::Copying))?;

    report(0.92, Step::Finishing);
    let me = std::env::current_exe().map_err(|error| error.to_string())?;
    let uninstaller = dir.join(UNINSTALLER);
    if !same_dir(&me, &uninstaller) {
        let fresh = payload::with_suffix(&uninstaller, payload::NEW_SUFFIX);
        fs::copy(&me, &fresh).map_err(|error| format!("无法写入卸载程序：{error}|Could not write the uninstaller: {error}"))?;
        if let Some(old) = payload::replace(&fresh, &uninstaller).map_err(|error| error.to_string())? {
            set_aside.push(old);
        }
    }
    let size_kb = ((payload::summary().bytes + fs::metadata(&me).map(|m| m.len()).unwrap_or(0)) / 1024) as u32;
    system::register(dir, env!("NASTI_APP_VERSION"), size_kb, options.desktop_shortcut, options.english)?;

    let app = dir.join(APP_EXE);
    if let Some(start_menu) = system::shortcut_path(Folder::StartMenu) {
        system::create_shortcut(&start_menu, &app)?;
    }
    if let Some(desktop) = system::shortcut_path(Folder::Desktop) {
        if options.desktop_shortcut {
            system::create_shortcut(&desktop, &app)?;
        } else if let Some(previous) = &previous {
            system::remove_shortcut(&desktop, &previous.dir);
        }
    }
    // Moved to another folder: the old copy goes.
    if let Some(previous) = previous.filter(|previous| !same_dir(&previous.dir, dir)) {
        remove_files(&previous.dir);
    }
    for old in set_aside {
        let _ = fs::remove_file(old);
    }
    report(1.0, Step::Finishing);
    Ok(())
}

pub fn uninstall(dir: &Path, report: &mut dyn FnMut(f64)) -> Result<(), String> {
    system::com();
    report(0.0);
    system::stop_running(dir, Duration::from_secs(2))?;
    report(0.3);
    for folder in [Folder::StartMenu, Folder::Desktop] {
        if let Some(shortcut) = system::shortcut_path(folder) {
            system::remove_shortcut(&shortcut, dir);
        }
    }
    report(0.5);
    remove_files(dir);
    if system::installed().is_none_or(|installed| same_dir(&installed.dir, dir)) {
        system::unregister();
    }
    report(1.0);
    Ok(())
}

/// Remove what the installer put in `dir`, then the folders it leaves empty. Anything else
/// (and so the folder holding it) stays.
fn remove_files(dir: &Path) {
    remove_leftovers(dir);
    let mut names = payload::names().unwrap_or_default();
    names.push(UNINSTALLER.to_owned());
    for name in &names {
        let path = dir.join(name.replace('/', "\\"));
        let _ = fs::remove_file(&path);
        let mut parent = path.parent();
        while let Some(folder) = parent.filter(|folder| folder.starts_with(dir) && *folder != dir) {
            if fs::remove_dir(folder).is_err() {
                break;
            }
            parent = folder.parent();
        }
    }
    let _ = fs::remove_dir(dir);
}

/// Files an interrupted install or a locked replacement left behind.
fn remove_leftovers(dir: &Path) {
    let Ok(entries) = fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            remove_leftovers(&path);
            continue;
        }
        let name = entry.file_name().to_string_lossy().to_lowercase();
        if name.ends_with(payload::NEW_SUFFIX) || name.contains(payload::OLD_SUFFIX) {
            let _ = fs::remove_file(&path);
        }
    }
}

pub fn same_dir(a: &Path, b: &Path) -> bool {
    let normal = |path: &Path| path.to_string_lossy().trim_end_matches('\\').to_lowercase();
    normal(a) == normal(b)
}

/// Start the installed Nasti.
pub fn launch(dir: &Path, args: &[String]) -> Result<(), String> {
    std::process::Command::new(dir.join(APP_EXE))
        .args(args)
        .current_dir(dir)
        .spawn()
        .map(|_| ())
        .map_err(|error| format!("无法打开 Nasti：{error}|Could not open Nasti: {error}"))
}

/// Put Nasti in its own folder: a chosen parent such as `D:\Apps` becomes `D:\Apps\Nasti`.
pub fn app_folder(chosen: &Path) -> PathBuf {
    let named = chosen.file_name().is_some_and(|name| name.to_string_lossy().eq_ignore_ascii_case("Nasti"));
    if named || chosen.join(APP_EXE).exists() {
        chosen.to_path_buf()
    } else {
        chosen.join("Nasti")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chosen_folders_get_their_own_nasti_folder() {
        assert_eq!(app_folder(Path::new(r"D:\Apps")), PathBuf::from(r"D:\Apps\Nasti"));
        assert_eq!(app_folder(Path::new(r"D:\Apps\nasti")), PathBuf::from(r"D:\Apps\nasti"));
        assert_eq!(app_folder(Path::new(r"D:\")), PathBuf::from(r"D:\Nasti"));
    }

    #[test]
    fn folders_compare_without_case_or_trailing_separator() {
        assert!(same_dir(Path::new(r"C:\Users\A\Nasti\"), Path::new(r"c:\users\a\nasti")));
        assert!(!same_dir(Path::new(r"C:\Nasti"), Path::new(r"C:\Nasti2")));
    }
}
