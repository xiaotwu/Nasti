//! Nasti for Windows: installer, updater and uninstaller in one executable.
//!
//! - `Nasti-x64-setup.exe` installs for the current user (no administrator rights), into
//!   `%LOCALAPPDATA%\Programs\Nasti` unless another folder is chosen.
//! - Nasti's in-app updater runs it with the NSIS-style flags of the Tauri updater:
//!   `/P` (passive: progress only), `/S` (silent), `/UPDATE`, `/R` (open Nasti afterwards)
//!   and `/ARGS …` (the arguments to open it with).
//! - The installed copy, `uninstall.exe`, removes Nasti (`/S` without a window). The library,
//!   playlists, offline copies and settings stay.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(windows)]
mod install;
#[cfg(windows)]
mod payload;
#[cfg(windows)]
mod system;
#[cfg(windows)]
mod ui;

#[cfg(not(windows))]
fn main() {
    eprintln!("nasti-setup runs on Windows only");
    std::process::exit(1);
}

#[cfg(windows)]
fn main() {
    std::process::exit(windows_main::run());
}

#[cfg(windows)]
mod windows_main {
    use crate::{install, system, ui};
    use std::path::{Path, PathBuf};

    /// How the installer was started.
    #[derive(Default)]
    pub struct Args {
        pub silent: bool,
        pub passive: bool,
        pub update: bool,
        pub restart: bool,
        pub restart_args: Vec<String>,
        pub dir: Option<PathBuf>,
        pub uninstall: bool,
        /// This process is a temporary copy of the uninstaller (removes itself at the end).
        pub temporary: bool,
        /// `--lang en` or `--lang zh-CN`, from Nasti (its language setting).
        pub english: Option<bool>,
    }

    pub fn parse(args: impl IntoIterator<Item = String>) -> Args {
        let mut parsed = Args::default();
        let mut args = args.into_iter();
        while let Some(arg) = args.next() {
            match arg.to_ascii_uppercase().as_str() {
                "/S" => parsed.silent = true,
                "/P" => parsed.passive = true,
                "/UPDATE" => parsed.update = true,
                "/R" => parsed.restart = true,
                "/ARGS" => {
                    // The Tauri updater puts the extra installer arguments (`--lang …`) last.
                    parsed.restart_args = args.by_ref().collect();
                    let count = parsed.restart_args.len();
                    if count >= 2 && parsed.restart_args[count - 2].eq_ignore_ascii_case("--lang") {
                        parsed.english = Some(parsed.restart_args[count - 1].eq_ignore_ascii_case("en"));
                        parsed.restart_args.truncate(count - 2);
                    }
                }
                "--UNINSTALL" => parsed.uninstall = true,
                "--TEMPORARY" => parsed.temporary = true,
                "--DIR" => parsed.dir = args.next().map(PathBuf::from),
                "--LANG" => parsed.english = args.next().map(|lang| lang.eq_ignore_ascii_case("en")),
                upper if upper.starts_with("/D=") => parsed.dir = Some(PathBuf::from(&arg[3..])),
                _ => {}
            }
        }
        parsed
    }

    pub fn run() -> i32 {
        let mut args = parse(std::env::args().skip(1));
        let me = std::env::current_exe().unwrap_or_default();
        if me.file_name().is_some_and(|name| name.eq_ignore_ascii_case(system::UNINSTALLER)) {
            args.uninstall = true;
        }
        let english = args.english.unwrap_or_else(system::saved_english);
        if system::windows_build() < 22000 {
            if !args.silent {
                ui::message(
                    english,
                    "Nasti 需要 Windows 11 或更高版本。",
                    "Nasti requires Windows 11 or later.",
                );
            }
            return 1;
        }
        if args.uninstall {
            uninstall(args, &me, english)
        } else {
            setup(args, english)
        }
    }

    fn setup(args: Args, english: bool) -> i32 {
        let installed = system::installed();
        let dir = args
            .dir
            .clone()
            .or_else(|| installed.as_ref().map(|installed| installed.dir.clone()))
            .unwrap_or_else(system::default_dir);
        if args.silent {
            let options = install::Options {
                desktop_shortcut: installed.as_ref().map_or(!args.update, |installed| installed.desktop_shortcut),
                update: args.update,
                english,
                dir: dir.clone(),
            };
            let result = install::install(&options, &mut |_, _| {});
            if let Some(download) = ui::updater_download() {
                system::delete_after_exit(&[&download]);
            }
            if result.is_ok() && args.restart {
                let _ = install::launch(&dir, &args.restart_args);
            }
            return if result.is_ok() { 0 } else { 1 };
        }
        ui::run(ui::Start::Install { args, installed, dir }, english)
    }

    fn uninstall(args: Args, me: &Path, english: bool) -> i32 {
        let dir = args
            .dir
            .clone()
            .or_else(|| me.parent().filter(|dir| dir.join(system::APP_EXE).exists()).map(Path::to_path_buf))
            .or_else(|| system::installed().map(|installed| installed.dir));
        let Some(dir) = dir else {
            if !args.silent {
                ui::message(english, "此电脑上没有安装 Nasti。", "Nasti is not installed on this PC.");
            }
            return 1;
        };
        // Running from the folder being removed: continue from a temporary copy.
        if !args.temporary && me.parent().is_some_and(|parent| install::same_dir(parent, &dir)) {
            let copy = std::env::temp_dir().join(format!("Nasti-uninstall-{}.exe", std::process::id()));
            if std::fs::copy(me, &copy).is_ok() {
                let mut command = std::process::Command::new(&copy);
                command.arg("--uninstall").arg("--temporary").arg("--dir").arg(&dir);
                command.arg("--lang").arg(if english { "en" } else { "zh-CN" });
                if args.silent {
                    command.arg("/S");
                }
                return match command.spawn() {
                    Ok(mut child) if args.silent => child.wait().ok().and_then(|status| status.code()).unwrap_or(1),
                    Ok(_) => 0,
                    Err(_) => 1,
                };
            }
        }
        if !args.silent {
            // The window ends the process itself, and removes a temporary copy then.
            return ui::run(ui::Start::Uninstall { dir, temporary: args.temporary }, english);
        }
        let code = match install::uninstall(&dir, &mut |_| {}) {
            Ok(()) => 0,
            Err(_) => 1,
        };
        if args.temporary {
            system::delete_after_exit(&[me]);
        }
        code
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn reads_the_flags_of_the_tauri_updater() {
            let args = parse(
                ["/P", "/UPDATE", "/R", "/ARGS", "--flag", "C:\\a b", "--lang", "en"].map(String::from),
            );
            assert!(args.passive && args.update && args.restart && !args.silent);
            assert_eq!(args.english, Some(true));
            assert_eq!(args.restart_args, ["--flag", "C:\\a b"]);
            let args = parse(["/P", "/UPDATE", "/R", "/ARGS", "--lang", "zh-CN"].map(String::from));
            assert_eq!(args.english, Some(false));
            assert!(args.restart_args.is_empty());
            let args = parse(["/S", "/D=D:\\Apps\\Nasti"].map(String::from));
            assert!(args.silent && args.dir == Some(PathBuf::from("D:\\Apps\\Nasti")));
        }
    }
}
