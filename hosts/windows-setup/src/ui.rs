//! The installer window: a frameless WebView2 page (`ui/index.html`) and the commands it sends.

use crate::install::{self, Options};
use crate::system::{self, Installed};
use crate::windows_main::Args;
use serde_json::{json, Value};
use std::borrow::Cow;
use std::path::PathBuf;
use tao::dpi::{LogicalSize, PhysicalPosition};
use tao::event::{Event, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy};
use tao::platform::windows::{IconExtWindows, WindowBuilderExtWindows, WindowExtWindows};
use tao::window::{Icon, Window, WindowBuilder};
use windows::Win32::Foundation::HWND;
use wry::http::{header, Request, Response};
use wry::{WebContext, WebViewBuilder, WebViewBuilderExtWindows};

pub enum Start {
    Install { args: Args, installed: Option<Installed>, dir: PathBuf },
    /// `temporary`: this executable is a copy in %TEMP% to remove on exit.
    Uninstall { dir: PathBuf, temporary: bool },
}

enum UserEvent {
    Command(String),
    Script(String),
    Exit(i32),
}

/// What the page is for, and the window size that fits it.
#[derive(Clone, Copy, PartialEq)]
enum Mode {
    Install,
    /// Started by Nasti's updater: progress only, then reopen.
    Update,
    Uninstall,
}

struct Session {
    mode: Mode,
    dir: PathBuf,
    installed: Option<Installed>,
    restart: bool,
    restart_args: Vec<String>,
    /// When the window appeared (an update stays on screen long enough to read).
    shown: Option<std::time::Instant>,
    /// Files to remove once the process has ended.
    leftovers: Vec<PathBuf>,
    /// Finished successfully (closing the window then exits with 0).
    done: bool,
    busy: bool,
}

const INDEX: &str = include_str!("ui/index.html");
static ART: &[u8] = include_bytes!("../../../assets/foundry-art/desktop/boot-prism-reveal.png");
static MARK_WHITE: &[u8] = include_bytes!("../../../assets/foundry-art/desktop/rhine-lab-mark-white.png");

/// A plain message box (before any window exists).
pub fn message(in_english: bool, chinese: &str, english: &str) {
    use windows::core::HSTRING;
    use windows::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONINFORMATION, MB_OK};
    let text = if in_english { english } else { chinese };
    unsafe {
        MessageBoxW(None, &HSTRING::from(text), &HSTRING::from("Nasti"), MB_OK | MB_ICONINFORMATION);
    }
}

pub fn run(start: Start, english: bool) -> i32 {
    system::com();
    let session = match start {
        Start::Install { args, installed, dir } => Session {
            mode: if args.update && (args.passive || args.restart) { Mode::Update } else { Mode::Install },
            dir,
            installed,
            restart: args.restart,
            restart_args: args.restart_args,
            shown: None,
            leftovers: updater_download().into_iter().collect(),
            done: false,
            busy: false,
        },
        Start::Uninstall { dir, temporary } => Session {
            mode: Mode::Uninstall,
            installed: system::installed(),
            dir,
            restart: false,
            restart_args: Vec::new(),
            shown: None,
            leftovers: if temporary { std::env::current_exe().into_iter().collect() } else { Vec::new() },
            done: false,
            busy: false,
        },
    };
    let dark = system::dark_theme();
    let chinese = !english;
    let (width, height) = if session.mode == Mode::Update { (600.0, 312.0) } else { (940.0, 580.0) };

    let event_loop = EventLoopBuilder::<UserEvent>::with_user_event().build();
    let proxy = event_loop.create_proxy();
    let title = match (session.mode, chinese) {
        (Mode::Uninstall, true) => "卸载 Nasti",
        (Mode::Uninstall, false) => "Uninstall Nasti",
        (Mode::Update, true) => "更新 Nasti",
        (Mode::Update, false) => "Updating Nasti",
        (Mode::Install, true) => "Nasti 安装程序",
        (Mode::Install, false) => "Nasti Setup",
    };
    let window = match WindowBuilder::new()
        .with_title(title)
        .with_inner_size(LogicalSize::new(width, height))
        .with_resizable(false)
        .with_maximizable(false)
        .with_decorations(false)
        .with_undecorated_shadow(true)
        .with_visible(false)
        .with_window_icon(Icon::from_resource(32512, None).ok())
        .build(&event_loop)
    {
        Ok(window) => window,
        Err(_) => return 1,
    };
    let hwnd = HWND(window.hwnd() as *mut _);
    system::round_corners(hwnd);
    center(&window);

    let data_dir = std::env::temp_dir().join(format!("NastiSetup-{}.WebView2", std::process::id()));
    let mut context = WebContext::new(Some(data_dir.clone()));
    let state = initial_state(&session, chinese, dark);
    let ipc_proxy = proxy.clone();
    let background = if dark { (0x35, 0x2f, 0x2e, 255) } else { (0xe3, 0xda, 0xd5, 255) };
    let webview = WebViewBuilder::new_with_web_context(&mut context)
        .with_custom_protocol("nasti".into(), |_, request| serve(&request))
        .with_url("nasti://localhost/index.html")
        .with_initialization_script(format!("window.__SETUP = {state};"))
        .with_ipc_handler(move |request: Request<String>| {
            let _ = ipc_proxy.send_event(UserEvent::Command(request.into_body()));
        })
        .with_background_color(background)
        .with_browser_accelerator_keys(false)
        .with_default_context_menus(false)
        .with_theme(if dark { wry::Theme::Dark } else { wry::Theme::Light })
        .build(&window);
    let webview = match webview {
        Ok(webview) => webview,
        Err(_) => {
            message(
                english,
                "无法显示安装程序：缺少 Microsoft Edge WebView2 运行时。",
                "The installer cannot open: the Microsoft Edge WebView2 Runtime is missing.",
            );
            return 1;
        }
    };

    let mut session = session;
    event_loop.run(move |event, _, control_flow| {
        *control_flow = ControlFlow::Wait;
        match event {
            Event::WindowEvent { event: WindowEvent::CloseRequested, .. } => {
                if !session.busy {
                    let _ = proxy.send_event(UserEvent::Exit(if session.done { 0 } else { 2 }));
                }
            }
            Event::UserEvent(UserEvent::Script(script)) => {
                let _ = webview.evaluate_script(&script);
            }
            Event::UserEvent(UserEvent::Command(text)) => {
                let Ok(command) = serde_json::from_str::<Value>(&text) else { return };
                handle(&command, &mut session, &window, hwnd, &proxy, english);
            }
            Event::UserEvent(UserEvent::Exit(code)) => {
                window.set_visible(false);
                let mut leftovers = vec![data_dir.as_path()];
                leftovers.extend(session.leftovers.iter().map(PathBuf::as_path));
                system::delete_after_exit(&leftovers);
                *control_flow = ControlFlow::ExitWithCode(code);
            }
            _ => {}
        }
    });
}

/// The folder the Tauri updater downloaded this installer to (`%TEMP%\Nasti-<version>-updater-…`),
/// which it cannot remove itself while the installer runs.
pub fn updater_download() -> Option<PathBuf> {
    let me = std::env::current_exe().ok()?;
    let folder = me.parent()?;
    let name = folder.file_name()?.to_string_lossy();
    (name.starts_with("Nasti-") && name.contains("-updater-") && install::same_dir(folder.parent()?, &std::env::temp_dir()))
        .then(|| folder.to_path_buf())
}

fn center(window: &Window) {
    if let Some(monitor) = window.current_monitor() {
        let (screen, origin, size) = (monitor.size(), monitor.position(), window.outer_size());
        window.set_outer_position(PhysicalPosition::new(
            origin.x + (screen.width as i32 - size.width as i32) / 2,
            origin.y + (screen.height as i32 - size.height as i32) / 2,
        ));
    }
}

fn initial_state(session: &Session, chinese: bool, dark: bool) -> Value {
    let summary = crate::payload::summary();
    json!({
        "mode": match session.mode { Mode::Install => "install", Mode::Update => "update", Mode::Uninstall => "uninstall" },
        "lang": if chinese { "zh" } else { "en" },
        "dark": dark,
        "version": env!("NASTI_APP_VERSION"),
        "installed": session.installed.as_ref().map(|installed| json!({
            "version": installed.version,
            "dir": installed.dir,
            "desktop": installed.desktop_shortcut,
        })),
        "dir": session.dir,
        "requiredBytes": summary.bytes,
        "freeBytes": system::free_space(&session.dir),
        "empty": summary.files == 0,
    })
}

fn send(proxy: &EventLoopProxy<UserEvent>, message: Value) {
    let _ = proxy.send_event(UserEvent::Script(format!("window.__setupReceive({message});")));
}

/// Errors carry both languages as "中文|English".
fn error_message(error: &str) -> Value {
    let (zh, en) = error.split_once('|').unwrap_or((error, error));
    json!({ "type": "error", "zh": zh, "en": en })
}

fn handle(command: &Value, session: &mut Session, window: &Window, hwnd: HWND, proxy: &EventLoopProxy<UserEvent>, english: bool) {
    match command["cmd"].as_str().unwrap_or_default() {
        "ready" => {
            session.shown = Some(std::time::Instant::now());
            window.set_visible(true);
            window.set_focus();
            if session.mode == Mode::Update {
                start_install(session, proxy, true, english);
            }
        }
        "drag" => {
            let _ = window.drag_window();
        }
        "minimize" => window.set_minimized(true),
        "close" => {
            if !session.busy {
                let _ = proxy.send_event(UserEvent::Exit(if session.done { 0 } else { 2 }));
            }
        }
        "browse" => {
            let start = command["dir"].as_str().map(PathBuf::from).unwrap_or_else(|| session.dir.clone());
            if let Some(chosen) = system::pick_folder(hwnd, &start) {
                let dir = install::app_folder(&chosen);
                send(proxy, json!({ "type": "dir", "dir": dir, "freeBytes": system::free_space(&dir) }));
            }
        }
        "install" => {
            if session.busy {
                return;
            }
            if let Some(dir) = command["dir"].as_str() {
                session.dir = PathBuf::from(dir);
            }
            let desktop = command["desktop"].as_bool().unwrap_or(true);
            // Ask before closing a running Nasti; "force" is the answer.
            if !command["force"].as_bool().unwrap_or(false) && !system::running_in(&session.dir).is_empty() {
                send(proxy, json!({ "type": "running" }));
                return;
            }
            session.busy = true;
            spawn_install(session, proxy, desktop, false, english);
        }
        "uninstall" => {
            if session.busy {
                return;
            }
            if !command["force"].as_bool().unwrap_or(false) && !system::running_in(&session.dir).is_empty() {
                send(proxy, json!({ "type": "running" }));
                return;
            }
            session.busy = true;
            let (dir, proxy) = (session.dir.clone(), proxy.clone());
            std::thread::spawn(move || {
                let result = install::uninstall(&dir, &mut |fraction| {
                    send(&proxy, json!({ "type": "progress", "value": fraction, "step": "removing" }));
                });
                let _ = proxy.send_event(UserEvent::Command(json!({ "cmd": "finished", "ok": result.is_ok() }).to_string()));
                send(&proxy, match result {
                    Ok(()) => json!({ "type": "done" }),
                    Err(error) => error_message(&error),
                });
            });
        }
        "retry" => {
            if session.mode == Mode::Update {
                start_install(session, proxy, true, english);
            }
        }
        "finished" => {
            session.busy = false;
            session.done = command["ok"].as_bool().unwrap_or(false);
            if session.done && session.mode == Mode::Update {
                if session.restart {
                    let _ = install::launch(&session.dir, &session.restart_args);
                }
                // Leave "updated" on screen for a moment, and the window for at least 3 s.
                let shown = session.shown.map_or(std::time::Duration::ZERO, |shown| shown.elapsed());
                let linger = std::time::Duration::from_millis(1500)
                    .max(std::time::Duration::from_millis(3000).saturating_sub(shown));
                let proxy = proxy.clone();
                std::thread::spawn(move || {
                    std::thread::sleep(linger);
                    let _ = proxy.send_event(UserEvent::Exit(0));
                });
            }
        }
        "launch" => {
            match install::launch(&session.dir, &[]) {
                Ok(()) => {
                    let _ = proxy.send_event(UserEvent::Exit(0));
                }
                Err(error) => send(proxy, error_message(&error)),
            }
        }
        _ => {}
    }
}

fn start_install(session: &mut Session, proxy: &EventLoopProxy<UserEvent>, update: bool, english: bool) {
    if session.busy {
        return;
    }
    session.busy = true;
    let desktop = session.installed.as_ref().is_some_and(|installed| installed.desktop_shortcut);
    spawn_install(session, proxy, desktop, update, english);
}

fn spawn_install(session: &Session, proxy: &EventLoopProxy<UserEvent>, desktop: bool, update: bool, english: bool) {
    let options = Options { dir: session.dir.clone(), desktop_shortcut: desktop, update, english };
    let proxy = proxy.clone();
    std::thread::spawn(move || {
        // About one message per half percent.
        let mut shown = (-1.0, "");
        let result = install::install(&options, &mut |fraction, step| {
            if fraction - shown.0 >= 0.005 || step.key() != shown.1 || fraction >= 1.0 {
                shown = (fraction, step.key());
                send(&proxy, json!({ "type": "progress", "value": fraction, "step": step.key() }));
            }
        });
        let _ = proxy.send_event(UserEvent::Command(json!({ "cmd": "finished", "ok": result.is_ok() }).to_string()));
        send(&proxy, match result {
            Ok(()) => json!({ "type": "done" }),
            Err(error) => error_message(&error),
        });
    });
}

fn serve(request: &Request<Vec<u8>>) -> Response<Cow<'static, [u8]>> {
    let (body, kind): (Cow<'static, [u8]>, &str) = match request.uri().path() {
        "/" | "/index.html" => (Cow::Borrowed(INDEX.as_bytes()), "text/html; charset=utf-8"),
        "/art.png" => (Cow::Borrowed(ART), "image/png"),
        "/mark.png" => (Cow::Borrowed(MARK_WHITE), "image/png"),
        _ => {
            return Response::builder().status(404).body(Cow::Borrowed(&[][..])).unwrap();
        }
    };
    Response::builder()
        .header(header::CONTENT_TYPE, kind)
        .header(
            "Content-Security-Policy",
            "default-src 'none'; img-src 'self'; style-src 'unsafe-inline'; script-src 'unsafe-inline'",
        )
        .body(body)
        .unwrap()
}
