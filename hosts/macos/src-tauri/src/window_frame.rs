//! The main window's size, position and maximised state, kept between launches
//! (decision D17). Saved shortly after the window is moved or resized; restored at launch, the
//! position only if the title bar would land on a connected display.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use tauri::{LogicalPosition, LogicalSize, Manager, Runtime, WebviewWindow};

const FILE: &str = "window-frame.json";
/// How much of the title bar must stay on a display for a saved position to be used.
const VISIBLE_WIDTH: f64 = 120.0;
const VISIBLE_HEIGHT: f64 = 40.0;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
struct Frame {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    #[serde(default)]
    maximized: bool,
}

/// A display's area in logical points.
#[derive(Clone, Copy, Debug)]
struct Area {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
}

fn path<R: Runtime>(window: &WebviewWindow<R>) -> Option<PathBuf> {
    let dir = match std::env::var_os("NASTI_DATA_DIR").filter(|path| !path.is_empty()) {
        Some(path) => PathBuf::from(path),
        None => window.app_handle().path().app_data_dir().ok()?,
    };
    Some(dir.join(FILE))
}

fn read(path: &PathBuf) -> Option<Frame> {
    let bytes = std::fs::read(path).ok()?;
    let frame: Frame = serde_json::from_slice(&bytes).ok()?;
    let finite = [frame.x, frame.y, frame.width, frame.height]
        .iter()
        .all(|value| value.is_finite());
    (finite && frame.width > 0.0 && frame.height > 0.0).then_some(frame)
}

/// True when the top strip of `frame` (its title bar) overlaps one of `displays` enough to grab.
fn reachable(frame: &Frame, displays: &[Area]) -> bool {
    displays.iter().any(|area| {
        let left = frame.x.max(area.x);
        let right = (frame.x + frame.width).min(area.x + area.width);
        let top = frame.y.max(area.y);
        let bottom = (frame.y + VISIBLE_HEIGHT).min(area.y + area.height);
        right - left >= VISIBLE_WIDTH && bottom - top >= VISIBLE_HEIGHT
    })
}

fn displays<R: Runtime>(window: &WebviewWindow<R>) -> Vec<Area> {
    window
        .available_monitors()
        .unwrap_or_default()
        .iter()
        .map(|monitor| {
            let scale = monitor.scale_factor();
            let position = monitor.position().to_logical::<f64>(scale);
            let size = monitor.size().to_logical::<f64>(scale);
            Area {
                x: position.x,
                y: position.y,
                width: size.width,
                height: size.height,
            }
        })
        .collect()
}

/// Put the window back where it was. Size is always restored; position only when reachable.
pub(crate) fn restore<R: Runtime>(window: &WebviewWindow<R>) {
    let Some(frame) = path(window).as_ref().and_then(read) else {
        return;
    };
    let _ = window.set_size(LogicalSize::new(frame.width, frame.height));
    if reachable(&frame, &displays(window)) {
        let _ = window.set_position(LogicalPosition::new(frame.x, frame.y));
    }
    if frame.maximized {
        let _ = window.maximize();
    }
}

static SAVES: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Save shortly after the window stops moving or resizing (a drag sends many events). Quitting
/// from the menu does not reliably report itself first, so the frame is kept current instead.
pub(crate) fn save_soon<R: Runtime>(window: &WebviewWindow<R>) {
    use std::sync::atomic::Ordering;
    let ticket = SAVES.fetch_add(1, Ordering::Relaxed) + 1;
    let window = window.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(std::time::Duration::from_millis(400)).await;
        if SAVES.load(Ordering::Relaxed) == ticket {
            save(&window);
        }
    });
}

/// Remember the current frame. A maximised or full-screen window keeps the last normal frame,
/// so un-maximising after the next launch returns to it.
pub(crate) fn save<R: Runtime>(window: &WebviewWindow<R>) {
    let Some(path) = path(window) else {
        return;
    };
    if window.is_fullscreen().unwrap_or(false) {
        return;
    }
    let maximized = window.is_maximized().unwrap_or(false);
    let frame = match (maximized, read(&path)) {
        (true, Some(previous)) => Frame {
            maximized: true,
            ..previous
        },
        _ => {
            let Ok(scale) = window.scale_factor() else {
                return;
            };
            let (Ok(position), Ok(size)) = (window.outer_position(), window.inner_size()) else {
                return;
            };
            let position = position.to_logical::<f64>(scale);
            let size = size.to_logical::<f64>(scale);
            Frame {
                x: position.x,
                y: position.y,
                width: size.width,
                height: size.height,
                maximized,
            }
        }
    };
    if let Ok(bytes) = serde_json::to_vec(&frame) {
        let _ = std::fs::write(path, bytes);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MAIN: Area = Area {
        x: 0.0,
        y: 0.0,
        width: 1512.0,
        height: 982.0,
    };
    const RIGHT: Area = Area {
        x: 1512.0,
        y: -200.0,
        width: 2560.0,
        height: 1440.0,
    };

    fn at(x: f64, y: f64) -> Frame {
        Frame {
            x,
            y,
            width: 1200.0,
            height: 800.0,
            maximized: false,
        }
    }

    #[test]
    fn a_frame_on_a_connected_display_is_reachable() {
        assert!(reachable(&at(100.0, 80.0), &[MAIN]));
        assert!(reachable(&at(2000.0, 0.0), &[MAIN, RIGHT]));
    }

    #[test]
    fn a_frame_left_on_a_removed_display_is_not() {
        assert!(!reachable(&at(2000.0, 0.0), &[MAIN]));
        assert!(!reachable(&at(-1300.0, 100.0), &[MAIN]));
        // Title bar above the top of the screen: the window could not be dragged.
        assert!(!reachable(&at(100.0, -500.0), &[MAIN]));
    }

    #[test]
    fn a_frame_mostly_off_screen_still_counts_if_the_title_bar_can_be_grabbed() {
        assert!(reachable(&at(1512.0 - 150.0, 300.0), &[MAIN]));
        assert!(!reachable(&at(1512.0 - 60.0, 300.0), &[MAIN]));
    }

    #[test]
    fn unreadable_or_empty_files_are_ignored() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join(FILE);
        std::fs::write(&file, b"{not json").unwrap();
        assert!(read(&file).is_none());
        std::fs::write(&file, br#"{"x":0,"y":0,"width":0,"height":600}"#).unwrap();
        assert!(read(&file).is_none());
        std::fs::write(&file, br#"{"x":10,"y":20,"width":1200,"height":800}"#).unwrap();
        assert_eq!(
            read(&file),
            Some(Frame {
                x: 10.0,
                y: 20.0,
                width: 1200.0,
                height: 800.0,
                maximized: false
            })
        );
    }
}
