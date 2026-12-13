//! "Now playing" in Windows (the media flyout, the lock screen, keyboard media keys, headset
//! buttons): the System Media Transport Controls of the main window. The counterpart of
//! `MPNowPlayingInfoCenter` / `MPRemoteCommandCenter` in `native/playback.m`.

use crate::models::{MediaMode, PlaybackStatus};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;
use windows::core::{factory, Ref, HSTRING};
use windows::Foundation::{TimeSpan, TypedEventHandler};
use windows::Media::{
    MediaPlaybackStatus, MediaPlaybackType, PlaybackPositionChangeRequestedEventArgs,
    SystemMediaTransportControls, SystemMediaTransportControlsButton,
    SystemMediaTransportControlsButtonPressedEventArgs, SystemMediaTransportControlsTimelineProperties,
};
use windows::Win32::Foundation::HWND;
use windows::Win32::System::WinRT::ISystemMediaTransportControlsInterop;

/// What the transport controls ask the app to do.
pub(crate) enum Request {
    Play,
    Pause,
    Next,
    Previous,
    Seek(u64),
}

#[derive(PartialEq)]
struct Shown {
    title: String,
    artist: String,
    video: bool,
    duration_ms: u64,
    position_ms: u64,
}

struct Controls {
    smtc: SystemMediaTransportControls,
    shown: Option<Shown>,
    status: MediaPlaybackStatus,
}

// SystemMediaTransportControls is agile: usable from any thread once created for the window.
static CONTROLS: OnceLock<Mutex<Controls>> = OnceLock::new();

fn time(ms: u64) -> TimeSpan {
    TimeSpan { Duration: (ms.min(i64::MAX as u64 / 10_000) as i64) * 10_000 }
}

/// Attach to the main window. `handler` receives the requests (on a system thread).
pub(crate) fn install(hwnd: HWND, handler: fn(Request)) -> windows::core::Result<()> {
    if CONTROLS.get().is_some() {
        return Ok(());
    }
    let interop = factory::<SystemMediaTransportControls, ISystemMediaTransportControlsInterop>()?;
    let smtc: SystemMediaTransportControls = unsafe { interop.GetForWindow(hwnd)? };
    smtc.SetIsEnabled(false)?;
    smtc.SetIsPlayEnabled(true)?;
    smtc.SetIsPauseEnabled(true)?;
    smtc.SetIsNextEnabled(true)?;
    smtc.SetIsPreviousEnabled(true)?;
    smtc.ButtonPressed(&TypedEventHandler::new(
        move |_: Ref<SystemMediaTransportControls>, args: Ref<SystemMediaTransportControlsButtonPressedEventArgs>| {
            let Some(args) = args.as_ref() else { return Ok(()) };
            let request = match args.Button()? {
                SystemMediaTransportControlsButton::Play => Request::Play,
                SystemMediaTransportControlsButton::Pause => Request::Pause,
                SystemMediaTransportControlsButton::Next => Request::Next,
                SystemMediaTransportControlsButton::Previous => Request::Previous,
                _ => return Ok(()),
            };
            handler(request);
            Ok(())
        },
    ))?;
    smtc.PlaybackPositionChangeRequested(&TypedEventHandler::new(
        move |_: Ref<SystemMediaTransportControls>, args: Ref<PlaybackPositionChangeRequestedEventArgs>| {
            let Some(args) = args.as_ref() else { return Ok(()) };
            let position = args.RequestedPlaybackPosition()?.Duration;
            if position >= 0 {
                handler(Request::Seek((position / 10_000) as u64));
            }
            Ok(())
        },
    ))?;
    let _ = CONTROLS.set(Mutex::new(Controls { smtc, shown: None, status: MediaPlaybackStatus::Closed }));
    std::thread::Builder::new()
        .name("nasti-now-playing".into())
        .spawn(|| loop {
            std::thread::sleep(Duration::from_secs(1));
            super::publish_now_playing();
        })
        .map(|_| ())
        .map_err(|_| windows::core::Error::from_hresult(windows::Win32::Foundation::E_FAIL))
}

pub(crate) struct NowPlaying<'a> {
    pub(crate) title: &'a str,
    pub(crate) artist: &'a str,
    pub(crate) mode: MediaMode,
    pub(crate) status: PlaybackStatus,
    pub(crate) duration_ms: u64,
    pub(crate) position_ms: u64,
}

/// Show the current item, or clear the controls when there is none (or it failed).
pub(crate) fn publish(now: Option<NowPlaying<'_>>) {
    let Some(controls) = CONTROLS.get() else { return };
    let mut controls = controls.lock().unwrap_or_else(|error| error.into_inner());
    let _ = update(&mut controls, now);
}

fn update(controls: &mut Controls, now: Option<NowPlaying<'_>>) -> windows::core::Result<()> {
    let Some(now) = now.filter(|now| now.status != PlaybackStatus::Error) else {
        if controls.shown.take().is_some() || controls.status != MediaPlaybackStatus::Closed {
            controls.smtc.DisplayUpdater()?.ClearAll()?;
            controls.smtc.SetPlaybackStatus(MediaPlaybackStatus::Closed)?;
            controls.smtc.SetIsEnabled(false)?;
            controls.status = MediaPlaybackStatus::Closed;
        }
        return Ok(());
    };
    let status = match now.status {
        PlaybackStatus::Playing => MediaPlaybackStatus::Playing,
        PlaybackStatus::Ended => MediaPlaybackStatus::Stopped,
        PlaybackStatus::Loading => MediaPlaybackStatus::Changing,
        _ => MediaPlaybackStatus::Paused,
    };
    let shown = Shown {
        title: now.title.to_owned(),
        artist: now.artist.to_owned(),
        video: now.mode == MediaMode::Video,
        duration_ms: now.duration_ms,
        position_ms: now.position_ms,
    };
    if controls.shown.as_ref() != Some(&shown) {
        let same_item = controls.shown.as_ref().is_some_and(|old| {
            old.title == shown.title && old.artist == shown.artist && old.video == shown.video
        });
        if !same_item {
            controls.smtc.SetIsEnabled(true)?;
            let display = controls.smtc.DisplayUpdater()?;
            display.SetType(if shown.video { MediaPlaybackType::Video } else { MediaPlaybackType::Music })?;
            if shown.video {
                let video = display.VideoProperties()?;
                video.SetTitle(&HSTRING::from(shown.title.as_str()))?;
                video.SetSubtitle(&HSTRING::from(shown.artist.as_str()))?;
            } else {
                let music = display.MusicProperties()?;
                music.SetTitle(&HSTRING::from(shown.title.as_str()))?;
                music.SetArtist(&HSTRING::from(shown.artist.as_str()))?;
            }
            display.Update()?;
        }
        let timeline = SystemMediaTransportControlsTimelineProperties::new()?;
        timeline.SetStartTime(time(0))?;
        timeline.SetMinSeekTime(time(0))?;
        timeline.SetEndTime(time(shown.duration_ms))?;
        timeline.SetMaxSeekTime(time(shown.duration_ms))?;
        timeline.SetPosition(time(shown.position_ms.min(shown.duration_ms.max(shown.position_ms))))?;
        controls.smtc.UpdateTimelineProperties(&timeline)?;
        controls.shown = Some(shown);
    }
    if controls.status != status {
        controls.smtc.SetPlaybackStatus(status)?;
        controls.status = status;
    }
    Ok(())
}
