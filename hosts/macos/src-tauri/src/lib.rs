//! Load-Bearing Crew (应急承重小组) — Unified macOS & Windows 11 Tauri v2 Host

mod app_update;
mod host_messages;
#[cfg(target_os = "macos")]
mod app_update_install;
mod catalog_commands;
#[cfg(target_os = "macos")]
mod link;
mod playback;
mod runtime_storage;
mod ui_locale;
mod window_frame;
mod youtube_commands;

pub use nasti_library::models;
use tauri::Manager;

pub fn run() {
    let builder = tauri::Builder::default();
    #[cfg(any(target_os = "macos", target_os = "windows"))]
    let builder = builder
        .plugin(tauri_plugin_updater::Builder::new().build())
        .manage(app_update::AppUpdater::default());
    builder
        .setup(|app| {
            if let Some(window) = app.get_webview_window("main") {
                window_frame::restore(&window);
            }
            playback::install_remote_skip(app.handle());
            catalog_commands::setup(app)
        })
        .on_window_event(|window, event| {
            if window.label() != "main" {
                return;
            }
            match event {
                // macOS: the red close button only hides the window; playback keeps going and
                // the Dock icon brings it back. Quit (⌘Q) still ends the app.
                #[cfg(target_os = "macos")]
                tauri::WindowEvent::CloseRequested { api, .. } => {
                    api.prevent_close();
                    let _ = window.hide();
                }
                tauri::WindowEvent::Moved(_) | tauri::WindowEvent::Resized(_) => {
                    if let Some(window) = window.app_handle().get_webview_window(window.label()) {
                        window_frame::save_soon(&window);
                    }
                }
                tauri::WindowEvent::Destroyed => playback::shutdown(),
                _ => {}
            }
        })
        .invoke_handler(tauri::generate_handler![
            app_update::app_update_check,
            app_update::app_update_install,
            ui_locale::ui_set_language,
            catalog_commands::catalog_fetch_columns,
            catalog_commands::catalog_search,
            catalog_commands::vault_download_track,
            catalog_commands::vault_remove_track,
            catalog_commands::vault_get_storage_stats,
            catalog_commands::vault_list_tracks,
            catalog_commands::vault_set_storage_limit,
            catalog_commands::catalog_preview_youtube_playlist,
            catalog_commands::lyrics_lookup,
            catalog_commands::catalog_find_music_video,
            catalog_commands::playback_preload,
            catalog_commands::media_tools_status,
            playback::playback_load,
            playback::playback_get_state,
            playback::playback_set_playing,
            playback::playback_fade,
            playback::playback_set_sound,
            playback::playback_crossfade,
            playback::playback_seek,
            playback::playback_set_volume,
            playback::playback_list_outputs,
            playback::playback_set_output,
            playback::playback_set_video_frame,
            playback::playback_prepare,
            playback::playback_commit,
            playback::playback_cancel_preparation,
            youtube_commands::youtube_playlist_action,
            #[cfg(target_os = "macos")]
            link::link_set_enabled,
            #[cfg(target_os = "macos")]
            link::link_publish,
            #[cfg(target_os = "macos")]
            link::link_answer,
            #[cfg(target_os = "macos")]
            link::link_devices,
            #[cfg(target_os = "macos")]
            link::link_forget,
        ])
        .build(tauri::generate_context!())
        .expect("Nasti desktop host failed")
        .run(|app, event| match event {
            #[cfg(target_os = "macos")]
            tauri::RunEvent::Reopen { .. } => {
                if let Some(window) = app.get_webview_window("main") {
                    let _ = window.unminimize();
                    let _ = window.show();
                    let _ = window.set_focus();
                }
            }
            tauri::RunEvent::Exit => playback::shutdown(),
            _ => {}
        });
}
