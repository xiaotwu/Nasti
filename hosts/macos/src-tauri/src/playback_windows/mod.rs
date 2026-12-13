//! Native playback on Windows: the same commands and states as the macOS AVPlayer bridge
//! (`native/playback.m` with the `native` module in `playback.rs`), built on Media Foundation
//! (decoding), WASAPI (output) and the System Media Transport Controls (media keys, flyout).
//!
//! Like the macOS controller there is a current item, a candidate prepared for a switch (to the
//! music video and back), the audio item parked while its video plays, and the item a crossfade
//! is leaving. The interface draws a video item's picture itself (`videoUrl` in the snapshot).

mod http_source;
mod media_controls;
mod outputs;
mod player;
mod sound;
mod spectrum;

use crate::catalog_commands;
use crate::models::{
    MediaMode, PlaybackCommitArgs, PlaybackLoadArgs, PlaybackOutputs, PlaybackPrepareArgs,
    PlaybackSnapshot, PlaybackStatus, PlaybackVideoFrame, PreparedPlayback,
};
use player::{FadeThen, LoadRequest, Player};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::time::Duration;
use tauri::{AppHandle, WebviewWindow};

pub(super) mod com {
    use std::cell::Cell;
    use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};

    thread_local!(static READY: Cell<bool> = const { Cell::new(false) });

    /// COM on this thread (multithreaded apartment); a thread already in an apartment keeps it.
    pub(crate) fn ensure() {
        READY.with(|ready| {
            if !ready.get() {
                let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
                ready.set(true);
            }
        });
    }
}

static LOAD_REVISION: AtomicU64 = AtomicU64::new(0);
/// How long a load that needs yt-dlp waits for a further skip before resolving.
const SKIP_SETTLE: Duration = Duration::from_millis(180);
static PREPARATION: AtomicU64 = AtomicU64::new(0);
static WINDOW_CLOSED: AtomicBool = AtomicBool::new(false);

struct Engine {
    controller: Option<Arc<Player>>,
    candidate: Option<Arc<Player>>,
    parked_audio: Option<Arc<Player>>,
    /// Decision D20: the track a crossfade is leaving, fading out under the new current one.
    outgoing: Option<Arc<Player>>,
    selected_output: Option<String>,
    /// The volume when nothing is loaded yet (AVPlayer keeps it on the idle controller).
    volume: f32,
}

static ENGINE: Mutex<Engine> = Mutex::new(Engine {
    controller: None,
    candidate: None,
    parked_audio: None,
    outgoing: None,
    selected_output: None,
    volume: 1.0,
});

fn engine() -> MutexGuard<'static, Engine> {
    ENGINE.lock().unwrap_or_else(|error| error.into_inner())
}

fn same(left: &Option<Arc<Player>>, right: &Option<Arc<Player>>) -> bool {
    matches!((left, right), (Some(left), Some(right)) if Arc::ptr_eq(left, right))
}

fn shut(player: Option<Arc<Player>>) {
    if let Some(player) = player {
        player.shutdown();
    }
}

impl Engine {
    fn idle_snapshot(&self) -> PlaybackSnapshot {
        PlaybackSnapshot {
            video_id: None,
            mode: MediaMode::Audio,
            status: PlaybackStatus::Idle,
            position_ms: 0,
            duration_ms: 0,
            volume: self.volume,
            error: None,
            spectrum: None,
            video_url: None,
        }
    }

    fn snapshot(&mut self) -> PlaybackSnapshot {
        self.collect_outgoing();
        match &self.controller {
            Some(player) => player.snapshot(),
            None => self.idle_snapshot(),
        }
    }

    /// A crossfade's outgoing item is dropped once it has faded away.
    fn collect_outgoing(&mut self) {
        if self.outgoing.as_ref().is_some_and(|player| player.faded_out()) {
            self.drop_outgoing();
        }
    }

    fn drop_outgoing(&mut self) {
        shut(self.outgoing.take());
    }

    fn cancel_preparation(&mut self) {
        let candidate = self.candidate.take();
        if !same(&candidate, &self.parked_audio) {
            shut(candidate);
        }
    }

    fn new_player(&self, request: LoadRequest) -> Arc<Player> {
        Player::start(request, self.volume, self.selected_output.clone())
    }

    fn load(&mut self, request: LoadRequest, fade_in: f64) {
        self.drop_outgoing();
        shut(self.parked_audio.take());
        let autoplay = request.autoplay;
        shut(self.controller.take());
        let player = self.new_player(request);
        if autoplay && fade_in > 0.0 {
            player.set_playback_requested(true, fade_in);
        }
        self.controller = Some(player);
    }

    fn prepare(&mut self, request: LoadRequest) {
        self.cancel_preparation();
        self.candidate = Some(self.new_player(request));
    }

    fn prepare_parked_audio(&mut self, video_id: &str) -> bool {
        let Some(parked) = &self.parked_audio else { return false };
        let audio = parked.snapshot();
        if audio.video_id.as_deref() != Some(video_id) || audio.status == PlaybackStatus::Error {
            return false;
        }
        self.cancel_preparation();
        self.candidate = self.parked_audio.clone();
        true
    }

    fn preparation(&self) -> Option<PlaybackSnapshot> {
        self.candidate.as_ref().map(|player| player.snapshot())
    }

    fn seek_preparation(&self, position_ms: u64) {
        if !same(&self.candidate, &self.parked_audio) {
            if let Some(candidate) = &self.candidate {
                candidate.seek(position_ms);
            }
        }
    }

    fn commit_preparation(&mut self, autoplay: bool, align_time: bool, position_ms: u64) -> bool {
        let Some(prepared) = self.preparation() else { return false };
        let restoring = same(&self.candidate, &self.parked_audio);
        if !restoring && prepared.status != PlaybackStatus::Ready {
            return false;
        }
        self.drop_outgoing();
        let previous = self.snapshot();
        let entering_video = prepared.mode == MediaMode::Video
            && previous.mode == MediaMode::Audio
            && previous.video_id.is_some()
            && previous.status != PlaybackStatus::Error;
        if entering_video {
            shut(self.parked_audio.take());
            if let Some(controller) = &self.controller {
                controller.set_playback_requested(false, 0.0);
            }
            self.parked_audio = self.controller.take();
        } else {
            shut(self.controller.take());
            if restoring {
                self.parked_audio = None;
            } else if prepared.mode == MediaMode::Audio {
                shut(self.parked_audio.take());
            }
        }
        let Some(controller) = self.candidate.take() else { return false };
        controller.set_volume(previous.volume);
        if autoplay && align_time {
            controller.start_aligned(position_ms);
        } else {
            controller.set_playback_requested(autoplay, 0.0);
            if align_time {
                let drift = prepared.position_ms.abs_diff(position_ms);
                if drift > 80 {
                    controller.seek(position_ms);
                }
            }
        }
        self.controller = Some(controller);
        true
    }

    fn crossfade_preparation(&mut self, duration_ms: u64) -> bool {
        let Some(prepared) = self.preparation() else { return false };
        if same(&self.candidate, &self.parked_audio)
            || self.controller.is_none()
            || prepared.status != PlaybackStatus::Ready
            || prepared.mode != MediaMode::Audio
        {
            return false;
        }
        let seconds = duration_ms as f64 / 1000.0;
        self.drop_outgoing();
        shut(self.parked_audio.take());
        let (Some(leaving), Some(controller)) = (self.controller.take(), self.candidate.take()) else {
            return false;
        };
        controller.set_volume(leaving.user_volume());
        controller.set_playback_requested(true, seconds);
        leaving.fade(0.0, seconds, FadeThen::Stop);
        self.controller = Some(controller);
        self.outgoing = Some(leaving);
        true
    }

    fn set_playing(&mut self, playing: bool, seconds: f64) {
        self.drop_outgoing();
        if let Some(controller) = &self.controller {
            controller.set_playback_requested(playing, seconds);
        }
    }

    fn seek(&mut self, position_ms: u64) {
        self.drop_outgoing();
        if let Some(controller) = &self.controller {
            controller.seek(position_ms);
        }
    }

    fn set_volume(&mut self, volume: f32) {
        self.volume = volume;
        for player in [&self.controller, &self.outgoing].into_iter().flatten() {
            player.set_volume(volume);
        }
    }

    fn apply_output(&mut self, identifier: Option<String>) {
        self.selected_output = identifier;
        for player in [&self.controller, &self.candidate, &self.parked_audio, &self.outgoing]
            .into_iter()
            .flatten()
        {
            player.set_output(self.selected_output.clone());
        }
    }

    fn outputs(&mut self) -> Option<PlaybackOutputs> {
        let devices = outputs::list()?;
        if let Some(selected) = &self.selected_output {
            if !devices.iter().any(|device| &device.id == selected) {
                self.apply_output(None);
            }
        }
        Some(PlaybackOutputs {
            supported: true,
            selected_device_id: self.selected_output.clone(),
            default_device_id: outputs::default_id(),
            devices,
        })
    }

    fn shutdown(&mut self) {
        self.cancel_preparation();
        self.drop_outgoing();
        shut(self.controller.take());
        shut(self.parked_audio.take());
        self.selected_output = None;
    }
}

/// Run against the engine unless the window has closed (the macOS bridge's `on_main`).
fn with_engine<T>(action: impl FnOnce(&mut Engine) -> Result<T, String>) -> Result<T, String> {
    if WINDOW_CLOSED.load(Ordering::Acquire) {
        return Err("原生播放桥已关闭".into());
    }
    let result = action(&mut engine());
    publish_now_playing();
    result
}

fn label(value: Option<String>) -> String {
    value.unwrap_or_default().replace('\0', "")
}

pub(super) async fn load(app: AppHandle, args: PlaybackLoadArgs) -> Result<PlaybackSnapshot, String> {
    let revision = LOAD_REVISION.fetch_add(1, Ordering::Relaxed) + 1;
    // Stop the previous item straight away (or fade it out, decision D20), so a skip is heard at
    // once even while the new stream is still being resolved. The new item starts once the fade
    // has finished.
    let fade_out = super::fade_ms(args.fade_out_ms);
    let faded = tokio::time::Instant::now() + Duration::from_millis(fade_out);
    let _ = with_engine(|engine| {
        engine.set_playing(false, fade_out as f64 / 1000.0);
        Ok(())
    });
    // A burst of skips resolves only the track it ends on: one that still needs yt-dlp waits a
    // moment for another press first. A preloaded or saved track starts straight away.
    if !catalog_commands::playback_ready(&app, &args.video_id, args.mode.as_str()) {
        tokio::time::sleep(SKIP_SETTLE).await;
        if LOAD_REVISION.load(Ordering::Relaxed) != revision {
            return Err("已切换到另一首曲目".into());
        }
    }
    let source = catalog_commands::resolve_playback(&app, &args.video_id, args.mode.as_str()).await?;
    let request = LoadRequest {
        url: source.url().to_owned(),
        audio_url: source.companion_url().map(str::to_owned),
        video_id: args.video_id,
        title: label(args.title),
        artist: label(args.artist),
        video: args.mode == MediaMode::Video,
        position_ms: args.position_ms.unwrap_or(0),
        autoplay: args.autoplay.unwrap_or(false),
        source,
    };
    let fade_in = super::fade_ms(args.fade_in_ms) as f64 / 1000.0;
    tokio::time::sleep_until(faded).await;
    with_engine(move |engine| {
        if LOAD_REVISION.load(Ordering::Relaxed) != revision {
            return Err("已切换到另一首曲目".into());
        }
        PREPARATION.store(0, Ordering::Release);
        engine.cancel_preparation();
        engine.load(request, fade_in);
        Ok(engine.snapshot())
    })
}

fn check_preparation(id: u64) -> Result<(), String> {
    if id == 0 || PREPARATION.load(Ordering::Acquire) != id {
        return Err("媒体切换已取消".into());
    }
    Ok(())
}

async fn wait_until_ready(id: u64) -> Result<(), String> {
    tokio::time::timeout(Duration::from_secs(10), async {
        loop {
            let state = with_engine(move |engine| {
                check_preparation(id)?;
                engine.preparation().ok_or_else(|| "原生播放状态读取失败".to_owned())
            })?;
            match state.status {
                PlaybackStatus::Ready | PlaybackStatus::Paused | PlaybackStatus::Ended => return Ok(()),
                PlaybackStatus::Error => {
                    return Err(state.error.unwrap_or_else(|| "媒体暂时无法准备".into()))
                }
                _ => tokio::time::sleep(Duration::from_millis(45)).await,
            }
        }
    })
    .await
    .map_err(|_| "媒体准备超时".to_owned())?
}

pub(super) async fn prepare(app: AppHandle, args: PlaybackPrepareArgs) -> Result<(), String> {
    let id = args.switch_id;
    if id == 0 {
        return Err("媒体切换标识无效".into());
    }
    PREPARATION.store(id, Ordering::Release);
    let result = async {
        if args.mode == MediaMode::Audio {
            let video_id = args.video_id.clone();
            let parked = with_engine(move |engine| {
                check_preparation(id)?;
                Ok(engine.prepare_parked_audio(&video_id))
            })?;
            if parked {
                return wait_until_ready(id).await;
            }
        }
        let source = catalog_commands::resolve_playback(&app, &args.video_id, args.mode.as_str()).await?;
        let request = LoadRequest {
            url: source.url().to_owned(),
            audio_url: source.companion_url().map(str::to_owned),
            video_id: args.video_id,
            title: label(args.title),
            artist: label(args.artist),
            video: args.mode == MediaMode::Video,
            position_ms: 0,
            autoplay: false,
            source,
        };
        with_engine(move |engine| {
            check_preparation(id)?;
            engine.prepare(request);
            Ok(())
        })?;
        wait_until_ready(id).await
    }
    .await;
    if result.is_err() {
        let _ = cancel_preparation(app, id).await;
    }
    result
}

pub(super) async fn commit(app: AppHandle, args: PlaybackCommitArgs) -> Result<PreparedPlayback, String> {
    let id = args.switch_id;
    let result = async {
        with_engine(move |engine| {
            check_preparation(id)?;
            let target = engine.preparation().ok_or("原生播放状态读取失败")?;
            let current = engine.snapshot();
            let same = args.align_time && current.video_id == target.video_id && current.status != PlaybackStatus::Ended;
            let position = if same { current.position_ms } else { args.position_ms };
            if position > 0 {
                engine.seek_preparation(position);
            }
            Ok(())
        })?;
        wait_until_ready(id).await?;
        with_engine(move |engine| {
            check_preparation(id)?;
            let target = engine.preparation().ok_or("原生播放状态读取失败")?;
            let previous = engine.snapshot();
            let align = args.align_time && previous.video_id == target.video_id && previous.status != PlaybackStatus::Ended;
            PREPARATION
                .compare_exchange(id, 0, Ordering::AcqRel, Ordering::Acquire)
                .map_err(|_| "媒体切换已取消".to_owned())?;
            let autoplay = args
                .autoplay
                .unwrap_or(matches!(previous.status, PlaybackStatus::Playing | PlaybackStatus::Loading));
            if !engine.commit_preparation(autoplay, align, previous.position_ms) {
                engine.cancel_preparation();
                return Err("媒体还未就绪".into());
            }
            Ok(PreparedPlayback { playback: engine.snapshot(), previous })
        })
    }
    .await;
    if result.is_err() {
        let _ = cancel_preparation(app, id).await;
    }
    result
}

/// Decision D20: start the prepared audio item over the current one, crossfading the two.
pub(super) async fn crossfade(app: AppHandle, id: u64, duration_ms: u64) -> Result<PlaybackSnapshot, String> {
    let result = async {
        wait_until_ready(id).await?;
        with_engine(move |engine| {
            check_preparation(id)?;
            PREPARATION
                .compare_exchange(id, 0, Ordering::AcqRel, Ordering::Acquire)
                .map_err(|_| "媒体切换已取消".to_owned())?;
            if !engine.crossfade_preparation(duration_ms) {
                engine.cancel_preparation();
                return Err("媒体还未就绪".into());
            }
            Ok(engine.snapshot())
        })
    }
    .await;
    if result.is_err() {
        let _ = cancel_preparation(app, id).await;
    }
    result
}

pub(super) async fn fade(_: AppHandle, gain: f32, duration_ms: u64) -> Result<PlaybackSnapshot, String> {
    if !gain.is_finite() {
        return Err("音量值无效".into());
    }
    with_engine(move |engine| {
        if let Some(controller) = &engine.controller {
            controller.fade(gain.clamp(0.0, 1.0), duration_ms as f64 / 1000.0, FadeThen::Nothing);
        }
        Ok(engine.snapshot())
    })
}

/// Read by every render thread without locks, so no hop through the engine.
pub(super) fn set_sound(gains: &[f32], widen: bool, night: bool) -> Result<(), String> {
    let gains: [f32; 10] = super::eq_gains(gains)?;
    sound::set_sound(&gains, widen, night);
    Ok(())
}

pub(super) async fn cancel_preparation(_: AppHandle, id: u64) -> Result<(), String> {
    with_engine(move |engine| {
        if PREPARATION.compare_exchange(id, 0, Ordering::AcqRel, Ordering::Acquire).is_ok() {
            engine.cancel_preparation();
        }
        Ok(())
    })
}

pub(super) async fn state(_: AppHandle) -> Result<PlaybackSnapshot, String> {
    with_engine(|engine| Ok(engine.snapshot()))
}

pub(super) async fn set_playing(_: AppHandle, playing: bool, fade_ms: u64) -> Result<PlaybackSnapshot, String> {
    with_engine(move |engine| {
        engine.set_playing(playing, fade_ms as f64 / 1000.0);
        Ok(engine.snapshot())
    })
}

pub(super) async fn seek(_: AppHandle, position_ms: u64) -> Result<PlaybackSnapshot, String> {
    with_engine(move |engine| {
        engine.seek(position_ms);
        Ok(engine.snapshot())
    })
}

pub(super) async fn set_volume(_: AppHandle, volume: f32) -> Result<PlaybackSnapshot, String> {
    if !volume.is_finite() {
        return Err("音量值无效".into());
    }
    with_engine(move |engine| {
        engine.set_volume(volume.clamp(0.0, 1.0));
        Ok(engine.snapshot())
    })
}

pub(super) async fn list_outputs(_: AppHandle) -> Result<PlaybackOutputs, String> {
    tauri::async_runtime::spawn_blocking(|| with_engine(|engine| engine.outputs().ok_or_else(|| "无法读取播放设备".to_owned())))
        .await
        .map_err(|_| "无法读取播放设备".to_owned())?
}

pub(super) async fn set_output(_: AppHandle, identifier: Option<String>) -> Result<PlaybackOutputs, String> {
    tauri::async_runtime::spawn_blocking(move || {
        with_engine(move |engine| {
            if let Some(identifier) = &identifier {
                let devices = outputs::list().ok_or("无法读取播放设备")?;
                if !devices.iter().any(|device| &device.id == identifier) {
                    return Err("播放设备已断开".into());
                }
            }
            engine.apply_output(identifier);
            engine.outputs().ok_or_else(|| "无法读取播放设备".to_owned())
        })
    })
    .await
    .map_err(|_| "无法读取播放设备".to_owned())?
}

/// The interface draws a video item's picture itself on Windows (`videoUrl`), so there is no
/// native surface to place.
pub(super) async fn set_video_frame(window: WebviewWindow, _: Option<PlaybackVideoFrame>) -> Result<(), String> {
    if window.label() != "main" {
        return Err("视频画面仅支持主窗口".into());
    }
    Ok(())
}

// ---------------------------------------------------------------------------------------------
// Media keys, the media flyout and headset buttons

static REMOTE_APP: OnceLock<AppHandle> = OnceLock::new();

fn remote(request: media_controls::Request) {
    use media_controls::Request;
    match request {
        Request::Play | Request::Pause => {
            let _ = with_engine(|engine| {
                engine.drop_outgoing();
                if let Some(controller) = &engine.controller {
                    controller.set_playback_requested(matches!(request, Request::Play), 0.0);
                }
                Ok(())
            });
        }
        Request::Seek(position_ms) => {
            let _ = with_engine(|engine| {
                engine.seek(position_ms);
                Ok(())
            });
        }
        // The queue lives in the web UI, so skips are forwarded as a `playback-remote` event.
        Request::Next | Request::Previous => {
            use tauri::Emitter;
            if let Some(app) = REMOTE_APP.get() {
                let _ = app.emit("playback-remote", if matches!(request, Request::Next) { "next" } else { "previous" });
            }
        }
    }
}

pub(crate) fn publish_now_playing() {
    let Ok(mut engine) = ENGINE.try_lock() else { return };
    engine.collect_outgoing();
    let Some(controller) = engine.controller.clone() else {
        drop(engine);
        media_controls::publish(None);
        return;
    };
    drop(engine);
    let snapshot = controller.snapshot();
    let Some(video_id) = snapshot.video_id.as_deref() else {
        media_controls::publish(None);
        return;
    };
    let title = if controller.title.is_empty() { video_id } else { controller.title.as_str() };
    media_controls::publish(Some(media_controls::NowPlaying {
        title,
        artist: &controller.artist,
        mode: snapshot.mode,
        status: snapshot.status,
        duration_ms: snapshot.duration_ms,
        position_ms: snapshot.position_ms,
    }));
}

pub(crate) fn install_remote_skip(app: &AppHandle) {
    use tauri::Manager;
    if REMOTE_APP.set(app.clone()).is_err() {
        return;
    }
    let Some(window) = app.get_webview_window("main") else { return };
    let _ = app.run_on_main_thread(move || {
        if let Ok(hwnd) = window.hwnd() {
            let hwnd = windows::Win32::Foundation::HWND(hwnd.0);
            let _ = media_controls::install(hwnd, remote);
        }
    });
}

pub(crate) fn shutdown() {
    // Called when the window is destroyed and again when the app exits.
    if WINDOW_CLOSED.swap(true, Ordering::AcqRel) {
        return;
    }
    LOAD_REVISION.fetch_add(1, Ordering::Relaxed);
    PREPARATION.store(0, Ordering::Release);
    engine().shutdown();
    media_controls::publish(None);
}
