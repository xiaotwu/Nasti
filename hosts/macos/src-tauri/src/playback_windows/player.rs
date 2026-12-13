//! One playing item: the Windows counterpart of `NastiPlayerController` in `native/playback.m`.
//!
//! A decoder thread reads the local media URL (Symphonia: AAC in plain or fragmented MP4, MP3,
//! the audio of an MP4 video) into float samples; a render thread runs them through the sound
//! effects and the visualiser, applies the volume and the fade gain, and feeds a shared-mode WASAPI
//! stream on the chosen output. Every decision about playing or pausing is made under `State`'s lock
//! with the same rules as the macOS controller, so the interface sees the same states.

use super::http_source::{self, Closed, HttpSource};
use super::sound::SoundState;
use super::spectrum::{SpectrumAnalyser, SpectrumOutput};
use super::{com, outputs};
use crate::models::{MediaMode, PlaybackSnapshot, PlaybackStatus};
use nasti_media::PlaybackSource;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};
use symphonia::core::audio::SampleBuffer;
use symphonia::core::codecs::{Decoder, DecoderOptions, CODEC_TYPE_NULL};
use symphonia::core::errors::Error as SymphoniaError;
use symphonia::core::formats::{FormatOptions, FormatReader, SeekMode, SeekTo};
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;
use symphonia::core::units::Time;
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::Media::Audio::{
    IAudioClient, IAudioRenderClient, AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM,
    AUDCLNT_STREAMFLAGS_EVENTCALLBACK, AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY, WAVEFORMATEX,
    WAVEFORMATEXTENSIBLE, WAVEFORMATEXTENSIBLE_0,
};
use windows::Win32::Media::KernelStreaming::WAVE_FORMAT_EXTENSIBLE;
use windows::Win32::Media::Multimedia::KSDATAFORMAT_SUBTYPE_IEEE_FLOAT;
use windows::Win32::System::Com::CLSCTX_ALL;
use windows::Win32::System::Threading::{CreateEventW, WaitForSingleObject};

/// Decoded audio kept ahead of the output.
const QUEUE_SECONDS: usize = 2;
/// The shared-mode buffer: short, so volume and fades answer quickly.
const BUFFER_HNS: i64 = 800_000;
/// How often a player that follows the system output checks whether the default changed.
const DEFAULT_CHECK: Duration = Duration::from_secs(1);
/// The generation of the seek to a start position made when the media opens.
const INITIAL_SEEK: u64 = u64::MAX - 1;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum FadeThen {
    Nothing,
    /// The pause that waited for its fade-out.
    Pause,
    /// A crossfade's outgoing item has faded away: stop it (the engine drops it later).
    Stop,
}

struct Fade {
    from: f32,
    to: f32,
    start: Instant,
    seconds: f64,
    then: FadeThen,
}

struct State {
    identifier: Option<String>,
    video: bool,
    video_url: Option<String>,
    error: Option<String>,
    ready: bool,
    position_pending: bool,
    requested_position: u64,
    ended: bool,
    wants_playing: bool,
    transport_used: bool,
    /// Fading out before a pause: reported as paused, still audible until the fade ends.
    pausing: bool,
    /// What the output is told to do (AVPlayer's rate).
    engine_playing: bool,
    /// Playing, but the decoder has not caught up (AVPlayer's "waiting to play").
    starved: bool,
    faded_out: bool,
    duration_ms: u64,
    position_ms: u64,
    /// Decision D20: the volume you set, times a fade gain that ramps for transitions.
    user_volume: f32,
    gain: f32,
    fade: Option<Fade>,
    /// Fade in over this long the next time playback actually starts.
    pending_fade_in: f64,
    source: Option<PlaybackSource>,
}

struct Queue {
    generation: u64,
    samples: VecDeque<f32>,
    channels: usize,
    rate: u32,
    eos: bool,
    /// Where the first sample of this generation sits in the media.
    base_ms: u64,
}

struct Shared {
    state: Mutex<State>,
    queue: Mutex<Queue>,
    wake: Condvar,
    spectrum: SpectrumOutput,
    closed: AtomicBool,
    output: Mutex<Option<String>>,
    output_revision: AtomicU64,
}

enum Command {
    Seek { position_ms: u64, generation: u64 },
}

pub(crate) struct Player {
    shared: Arc<Shared>,
    commands: Mutex<Sender<Command>>,
    generation: AtomicU64,
    pub(crate) title: String,
    pub(crate) artist: String,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|error| error.into_inner())
}

impl State {
    /// `applyPlaybackIntent`: play when ready and wanted, otherwise pause (unless a fade-out
    /// before a pause is still running).
    fn apply_intent(&mut self) {
        if self.ready && !self.position_pending && self.error.is_none() && self.wants_playing {
            if self.pending_fade_in > 0.0 {
                let seconds = std::mem::take(&mut self.pending_fade_in);
                self.fade = None;
                self.gain = 0.0;
                self.engine_playing = true;
                self.fade_to(1.0, seconds, FadeThen::Nothing);
                return;
            }
            // Full level unless a ramp is under way (an end-of-track fade, a crossfade).
            if self.fade.is_none() && self.gain < 1.0 {
                self.gain = 1.0;
            }
            self.engine_playing = true;
        } else if !self.pausing {
            self.engine_playing = false;
        }
    }

    /// Ramp the fade gain to `target`. Equal-power: a rise follows sin and a fall cos. `then` runs
    /// only if the ramp completes.
    fn fade_to(&mut self, target: f32, seconds: f64, then: FadeThen) {
        self.fade = None;
        let target = target.clamp(0.0, 1.0);
        let from = self.gain;
        if seconds <= 0.001 || (from - target).abs() < 0.001 {
            self.gain = target;
            self.finish_fade(then);
            return;
        }
        self.fade = Some(Fade { from, to: target, start: Instant::now(), seconds, then });
    }

    fn finish_fade(&mut self, then: FadeThen) {
        match then {
            FadeThen::Nothing => {}
            FadeThen::Pause => {
                if self.pausing {
                    self.pausing = false;
                    self.apply_intent();
                }
            }
            FadeThen::Stop => {
                self.engine_playing = false;
                self.faded_out = true;
            }
        }
    }

    /// Advance the running fade to now; the render thread calls this for every buffer.
    fn step_fade(&mut self) {
        let Some(fade) = &self.fade else { return };
        let t = (fade.start.elapsed().as_secs_f64() / fade.seconds).min(1.0);
        let shape = if fade.to > fade.from {
            (t * std::f64::consts::FRAC_PI_2).sin()
        } else {
            1.0 - (t * std::f64::consts::FRAC_PI_2).cos()
        };
        self.gain = (f64::from(fade.from) + f64::from(fade.to - fade.from) * shape) as f32;
        if t >= 1.0 {
            let then = fade.then;
            self.fade = None;
            self.finish_fade(then);
        }
    }

    fn level(&self) -> f32 {
        (self.user_volume * self.gain).clamp(0.0, 1.0)
    }

    fn report_error(&mut self, message: String) {
        self.wants_playing = false;
        self.position_pending = false;
        self.engine_playing = false;
        self.error = Some(message);
        if let Some(source) = &self.source {
            source.finish();
        }
    }

    fn status(&self) -> PlaybackStatus {
        if self.identifier.is_none() {
            PlaybackStatus::Idle
        } else if self.error.is_some() {
            PlaybackStatus::Error
        } else if self.ended {
            PlaybackStatus::Ended
        } else if !self.ready || self.position_pending {
            PlaybackStatus::Loading
        } else if self.pausing {
            PlaybackStatus::Paused
        } else if self.engine_playing {
            if self.starved {
                PlaybackStatus::Loading
            } else {
                PlaybackStatus::Playing
            }
        } else if self.transport_used {
            PlaybackStatus::Paused
        } else {
            PlaybackStatus::Ready
        }
    }
}

pub(crate) struct LoadRequest {
    pub(crate) url: String,
    pub(crate) audio_url: Option<String>,
    pub(crate) video_id: String,
    pub(crate) title: String,
    pub(crate) artist: String,
    pub(crate) video: bool,
    pub(crate) position_ms: u64,
    pub(crate) autoplay: bool,
    pub(crate) source: PlaybackSource,
}

fn local_media(url: &str) -> bool {
    url.starts_with("http://127.0.0.1:") || url.starts_with("http://127.0.0.1/")
}

impl Player {
    pub(crate) fn start(request: LoadRequest, volume: f32, output: Option<String>) -> Arc<Self> {
        let LoadRequest { url, audio_url, video_id, title, artist, video, position_ms, autoplay, source } = request;
        let (send, receive) = mpsc::channel();
        let shared = Arc::new(Shared {
            state: Mutex::new(State {
                identifier: Some(video_id),
                video,
                video_url: video.then(|| url.clone()),
                error: None,
                ready: false,
                position_pending: position_ms != 0,
                requested_position: position_ms,
                ended: false,
                wants_playing: autoplay,
                transport_used: autoplay,
                pausing: false,
                engine_playing: false,
                starved: false,
                faded_out: false,
                duration_ms: 0,
                position_ms: 0,
                user_volume: volume.clamp(0.0, 1.0),
                gain: 1.0,
                fade: None,
                pending_fade_in: 0.0,
                source: Some(source),
            }),
            queue: Mutex::new(Queue {
                generation: 0,
                samples: VecDeque::new(),
                channels: 0,
                rate: 0,
                eos: false,
                base_ms: 0,
            }),
            wake: Condvar::new(),
            spectrum: SpectrumOutput::new(),
            closed: AtomicBool::new(false),
            output: Mutex::new(output),
            output_revision: AtomicU64::new(0),
        });
        let player = Arc::new(Self {
            shared: Arc::clone(&shared),
            commands: Mutex::new(send),
            generation: AtomicU64::new(0),
            title,
            artist,
        });
        // The sound plays from the companion when a video has a separate audio stream.
        let media = audio_url.unwrap_or(url);
        let valid = local_media(&media) && (!video || player.video_url().is_some_and(|url| local_media(&url)));
        if !valid {
            lock(&shared.state).report_error("授权曲目缺少有效媒体地址".into());
            return player;
        }
        let worker = Arc::clone(&shared);
        let spawned = std::thread::Builder::new()
            .name("nasti-decode".into())
            .spawn(move || decode(worker, media, receive));
        if spawned.is_err() {
            lock(&shared.state).report_error("媒体播放失败".into());
        }
        player
    }

    fn video_url(&self) -> Option<String> {
        lock(&self.shared.state).video_url.clone()
    }

    pub(crate) fn snapshot(&self) -> PlaybackSnapshot {
        let state = lock(&self.shared.state);
        let status = state.status();
        let mut position = if state.position_pending { state.requested_position } else { state.position_ms };
        if state.ended && state.duration_ms > 0 {
            position = state.duration_ms;
        }
        PlaybackSnapshot {
            video_id: state.identifier.clone(),
            mode: if state.video { MediaMode::Video } else { MediaMode::Audio },
            status,
            position_ms: position,
            duration_ms: state.duration_ms,
            volume: state.user_volume,
            error: state.error.clone(),
            spectrum: if status == PlaybackStatus::Playing { self.shared.spectrum.read() } else { None },
            video_url: state.video_url.clone(),
        }
    }

    pub(crate) fn user_volume(&self) -> f32 {
        lock(&self.shared.state).user_volume
    }

    pub(crate) fn faded_out(&self) -> bool {
        lock(&self.shared.state).faded_out
    }

    pub(crate) fn set_volume(&self, volume: f32) {
        lock(&self.shared.state).user_volume = volume.clamp(0.0, 1.0);
    }

    pub(crate) fn fade(&self, gain: f32, seconds: f64, then: FadeThen) {
        lock(&self.shared.state).fade_to(gain, seconds, then);
        self.shared.wake.notify_all();
    }

    /// Pause after fading out, or start with a fade in, over `seconds` (0 = at once).
    pub(crate) fn set_playback_requested(&self, requested: bool, seconds: f64) {
        let restart = {
            let mut state = lock(&self.shared.state);
            if state.identifier.is_none() || state.error.is_some() {
                return;
            }
            let audible = state.ready && state.engine_playing;
            let was_pausing = state.pausing;
            state.wants_playing = requested;
            state.transport_used = true;
            state.pausing = false;
            if !requested && seconds > 0.0 && audible {
                state.pausing = true;
                state.fade_to(0.0, seconds, FadeThen::Pause);
                return;
            }
            if requested && was_pausing {
                // Resumed while still fading out: it never stopped, so come back up from here.
                state.fade_to(1.0, seconds, FadeThen::Nothing);
                return;
            }
            state.fade = None;
            state.pending_fade_in = if requested { seconds } else { 0.0 };
            if state.ended && requested {
                true
            } else {
                state.apply_intent();
                false
            }
        };
        if restart {
            self.seek(0);
        }
        self.shared.wake.notify_all();
    }

    pub(crate) fn seek(&self, position_ms: u64) {
        let generation = {
            let mut state = lock(&self.shared.state);
            if !state.pausing {
                state.fade = None;
            }
            if state.identifier.is_none() || state.error.is_some() {
                return;
            }
            if state.ended {
                if let Some(source) = &state.source {
                    source.restart();
                }
            }
            state.requested_position = if state.duration_ms > 0 {
                position_ms.min(state.duration_ms)
            } else {
                position_ms
            };
            state.position_pending = true;
            state.ended = false;
            if !state.ready {
                return; // The decoder seeks there once the media opens.
            }
            state.engine_playing = false;
            self.generation.fetch_add(1, Ordering::AcqRel) + 1
        };
        let position_ms = lock(&self.shared.state).requested_position;
        let _ = lock(&self.commands).send(Command::Seek { position_ms, generation });
        self.shared.wake.notify_all();
    }

    /// Start playing at `position` (a switch that keeps the previous item's time).
    pub(crate) fn start_aligned(&self, position_ms: u64) {
        {
            let mut state = lock(&self.shared.state);
            state.wants_playing = true;
            state.transport_used = true;
        }
        self.seek(position_ms);
    }

    pub(crate) fn set_output(&self, identifier: Option<String>) {
        let mut output = lock(&self.shared.output);
        if *output != identifier {
            *output = identifier;
            self.shared.output_revision.fetch_add(1, Ordering::AcqRel);
            self.shared.wake.notify_all();
        }
    }

    /// Stop for good and hand the media source back (the item is being replaced).
    pub(crate) fn shutdown(&self) {
        if self.shared.closed.swap(true, Ordering::AcqRel) {
            return;
        }
        let source = {
            let mut state = lock(&self.shared.state);
            state.engine_playing = false;
            state.fade = None;
            state.source.take()
        };
        self.shared.spectrum.clear();
        self.shared.wake.notify_all();
        drop(source);
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        self.shutdown();
    }
}

// ---------------------------------------------------------------------------------------------
// Decoder thread

struct Reader {
    format: Box<dyn FormatReader>,
    decoder: Box<dyn Decoder>,
    track: u32,
    channels: usize,
    rate: u32,
    duration_ms: u64,
    /// What was decoded to learn the layout, played first unless a seek comes before it.
    primed: Vec<f32>,
}

/// Opens the media and its first audio track. YouTube's audio arrives as fragmented (DASH) MP4,
/// which the Media Foundation source reader opens but reads as empty, so decoding is done here.
fn closed_check(shared: &Arc<Shared>) -> Closed {
    let shared = Arc::clone(shared);
    Box::new(move || shared.closed.load(Ordering::Acquire))
}

/// A DASH stream's length, from its segment index near the start.
fn indexed_duration_ms(url: &str, shared: &Arc<Shared>) -> Option<u64> {
    use std::io::Read;
    let mut source = HttpSource::open(url, closed_check(shared)).ok()?;
    let mut head = Vec::new();
    source.by_ref().take(64 * 1024).read_to_end(&mut head).ok()?;
    http_source::sidx_duration_ms(&head)
}

fn open_reader(url: &str, shared: &Arc<Shared>) -> Result<Reader, String> {
    let source = HttpSource::open(url, closed_check(shared)).map_err(|error| error.to_string())?;
    let stream = MediaSourceStream::new(Box::new(source), Default::default());
    let probed = symphonia::default::get_probe()
        .format(&Hint::new(), stream, &FormatOptions::default(), &MetadataOptions::default())
        .map_err(|error| error.to_string())?;
    let mut format = probed.format;
    let track = format
        .tracks()
        .iter()
        .find(|track| track.codec_params.codec != CODEC_TYPE_NULL)
        .ok_or("no audio track")?;
    let params = track.codec_params.clone();
    let track = track.id;
    let mut decoder = symphonia::default::get_codecs()
        .make(&params, &DecoderOptions::default())
        .map_err(|error| error.to_string())?;
    let mut rate = params.sample_rate.unwrap_or(0);
    let mut channels = params.channels.map_or(0, |channels| channels.count());
    let mut primed = Vec::new();
    // An MP4 track header may leave the layout out (YouTube's DASH audio does): decode until known.
    let mut attempts = 0;
    while channels == 0 || rate == 0 {
        attempts += 1;
        if attempts > 64 {
            return Err("no audio layout".into());
        }
        let packet = format.next_packet().map_err(|error| error.to_string())?;
        if packet.track_id() != track {
            continue;
        }
        let Ok(decoded) = decoder.decode(&packet) else { continue };
        if decoded.frames() == 0 {
            continue;
        }
        let spec = *decoded.spec();
        channels = spec.channels.count();
        rate = spec.rate;
        let mut buffer = SampleBuffer::<f32>::new(decoded.capacity() as u64, spec);
        buffer.copy_interleaved_ref(decoded);
        primed.extend_from_slice(buffer.samples());
    }
    let duration_ms = match (params.n_frames, params.time_base) {
        (Some(frames), Some(base)) => {
            let time = base.calc_time(frames);
            time.seconds * 1000 + (time.frac * 1000.0) as u64
        }
        (Some(frames), None) => frames * 1000 / u64::from(rate),
        _ => 0,
    };
    let duration_ms = match duration_ms {
        0 => indexed_duration_ms(url, shared).unwrap_or(0),
        known => known,
    };
    Ok(Reader { format, decoder, track, channels, rate, duration_ms, primed })
}

fn decode(shared: Arc<Shared>, url: String, commands: Receiver<Command>) {
    let mut reader = match open_reader(&url, &shared) {
        Ok(reader) => reader,
        Err(error) => {
            if !shared.closed.load(Ordering::Acquire) {
                eprintln!("nasti: media open failed: {error}");
                lock(&shared.state).report_error("媒体播放失败".into());
                shared.wake.notify_all();
            }
            return;
        }
    };
    if shared.closed.load(Ordering::Acquire) {
        return;
    }
    // A start position seeks first and drops these.
    let keep_primed = !lock(&shared.state).position_pending;
    {
        let mut queue = lock(&shared.queue);
        queue.channels = reader.channels;
        queue.rate = reader.rate;
        if keep_primed {
            queue.samples.extend(reader.primed.drain(..));
        }
    }
    let renderer = Arc::clone(&shared);
    if std::thread::Builder::new()
        .name("nasti-render".into())
        .spawn(move || render(renderer))
        .is_err()
    {
        lock(&shared.state).report_error("媒体播放失败".into());
        return;
    }
    // Ready: seek first if a start position was asked for, as AVPlayer does on readyToPlay.
    let initial_seek = {
        let mut state = lock(&shared.state);
        state.duration_ms = reader.duration_ms;
        state.ready = true;
        if state.position_pending {
            if reader.duration_ms > 0 {
                state.requested_position = state.requested_position.min(reader.duration_ms);
            }
            Some(state.requested_position)
        } else {
            state.apply_intent();
            None
        }
    };
    shared.wake.notify_all();

    let channels = reader.channels;
    let mut buffer: Option<SampleBuffer<f32>> = None;
    // Frames still to drop after a seek: the reader lands on the packet before the target.
    let mut trim_frames: u64 = 0;
    let mut awaiting_seek = false;
    // Its own generation, distinct from every `Player::seek`, so the render thread notices it.
    let mut pending = initial_seek.map(|position_ms| (position_ms, INITIAL_SEEK));
    let limit = reader.rate as usize * channels * QUEUE_SECONDS;
    loop {
        if shared.closed.load(Ordering::Acquire) {
            return;
        }
        // Take the newest seek, dropping any older ones still queued.
        while let Ok(Command::Seek { position_ms, generation }) = commands.try_recv() {
            pending = Some((position_ms, generation));
        }
        if let Some((position_ms, generation)) = pending.take() {
            let time = Time::new(position_ms / 1000, (position_ms % 1000) as f64 / 1000.0);
            let seeked = reader.format.seek(
                SeekMode::Accurate,
                SeekTo::Time { time, track_id: Some(reader.track) },
            );
            reader.decoder.reset();
            let mut queue = lock(&shared.queue);
            queue.samples.clear();
            queue.generation = generation;
            queue.base_ms = position_ms;
            trim_frames = 0;
            match seeked {
                Ok(seeked) => {
                    trim_frames = seeked.required_ts.saturating_sub(seeked.actual_ts);
                    queue.eos = false;
                }
                // Past the end (or a stream that cannot seek there): play on from where it ends.
                Err(_) => queue.eos = true,
            }
            awaiting_seek = true;
            drop(queue);
            shared.wake.notify_all();
        }
        let (full, eos) = {
            let queue = lock(&shared.queue);
            (queue.samples.len() >= limit, queue.eos)
        };
        if full || eos {
            if eos && awaiting_seek {
                awaiting_seek = false;
                settle_seek(&shared);
            }
            match commands.recv_timeout(Duration::from_millis(if eos { 200 } else { 20 })) {
                Ok(command) => {
                    let Command::Seek { position_ms, generation } = command;
                    pending = Some((position_ms, generation));
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return,
            }
            continue;
        }
        let packet = match reader.format.next_packet() {
            Ok(packet) => packet,
            Err(SymphoniaError::IoError(error)) if error.kind() == std::io::ErrorKind::UnexpectedEof => {
                lock(&shared.queue).eos = true;
                shared.wake.notify_all();
                continue;
            }
            Err(error) => {
                if shared.closed.load(Ordering::Acquire) {
                    return;
                }
                eprintln!("nasti: media read failed: {error}");
                // What was decoded still plays; the item then ends as AVPlayer's would.
                lock(&shared.queue).eos = true;
                shared.wake.notify_all();
                continue;
            }
        };
        if packet.track_id() != reader.track {
            continue;
        }
        let decoded = match reader.decoder.decode(&packet) {
            Ok(decoded) => decoded,
            Err(SymphoniaError::DecodeError(_)) | Err(SymphoniaError::IoError(_)) => continue,
            Err(error) => {
                eprintln!("nasti: media decode failed: {error}");
                lock(&shared.state).report_error("媒体播放失败".into());
                shared.wake.notify_all();
                return;
            }
        };
        let spec = *decoded.spec();
        let frames = decoded.frames();
        if frames == 0 || spec.channels.count() != channels {
            continue;
        }
        let samples = {
            let needed = decoded.capacity() as u64;
            if buffer.as_ref().map_or(true, |buffer| (buffer.capacity() as u64) < needed * channels as u64) {
                buffer = Some(SampleBuffer::new(needed, spec));
            }
            let buffer = buffer.as_mut().expect("made above");
            buffer.copy_interleaved_ref(decoded);
            buffer.samples()
        };
        let skip = (trim_frames.min(frames as u64)) as usize;
        trim_frames -= skip as u64;
        {
            let mut queue = lock(&shared.queue);
            queue.samples.extend(samples[skip * channels..].iter().copied());
        }
        if awaiting_seek && skip < frames {
            awaiting_seek = false;
            settle_seek(&shared);
        }
        shared.wake.notify_all();
    }
}

/// The first sound after a seek has arrived: the position is known again.
fn settle_seek(shared: &Shared) {
    let mut state = lock(&shared.state);
    if state.position_pending {
        state.position_pending = false;
        state.position_ms = state.requested_position;
        state.apply_intent();
    }
}

// ---------------------------------------------------------------------------------------------
// Render thread

struct Output {
    client: IAudioClient,
    render: IAudioRenderClient,
    event: HANDLE,
    frames: u32,
    device: Option<String>,
}

impl Drop for Output {
    fn drop(&mut self) {
        unsafe {
            let _ = self.client.Stop();
            let _ = CloseHandle(self.event);
        }
    }
}

fn channel_mask(channels: usize) -> u32 {
    match channels {
        1 => 0x4,
        2 => 0x3,
        4 => 0x33,
        6 => 0x3F,
        8 => 0x63F,
        _ => 0,
    }
}

fn open_output(identifier: Option<&str>, channels: usize, rate: u32) -> windows::core::Result<Output> {
    unsafe {
        let device = outputs::open(identifier)?;
        let device_id = outputs::device_id(&device);
        let client: IAudioClient = device.Activate(CLSCTX_ALL, None)?;
        let block = (channels * std::mem::size_of::<f32>()) as u16;
        let format = WAVEFORMATEXTENSIBLE {
            Format: WAVEFORMATEX {
                wFormatTag: WAVE_FORMAT_EXTENSIBLE as u16,
                nChannels: channels as u16,
                nSamplesPerSec: rate,
                nAvgBytesPerSec: rate * u32::from(block),
                nBlockAlign: block,
                wBitsPerSample: 32,
                cbSize: (std::mem::size_of::<WAVEFORMATEXTENSIBLE>() - std::mem::size_of::<WAVEFORMATEX>()) as u16,
            },
            Samples: WAVEFORMATEXTENSIBLE_0 { wValidBitsPerSample: 32 },
            dwChannelMask: channel_mask(channels),
            SubFormat: KSDATAFORMAT_SUBTYPE_IEEE_FLOAT,
        };
        client.Initialize(
            AUDCLNT_SHAREMODE_SHARED,
            AUDCLNT_STREAMFLAGS_EVENTCALLBACK | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY,
            BUFFER_HNS,
            0,
            (&format as *const WAVEFORMATEXTENSIBLE).cast(),
            None,
        )?;
        let event = CreateEventW(None, false, false, None)?;
        if let Err(error) = client.SetEventHandle(event) {
            let _ = CloseHandle(event);
            return Err(error);
        }
        let frames = client.GetBufferSize()?;
        let render: IAudioRenderClient = client.GetService()?;
        Ok(Output { client, render, event, frames, device: device_id })
    }
}

fn render(shared: Arc<Shared>) {
    com::ensure();
    let (channels, rate) = {
        let queue = lock(&shared.queue);
        (queue.channels, queue.rate)
    };
    let mut sound = SoundState::new(f64::from(rate));
    let mut analyser = SpectrumAnalyser::new(f64::from(rate));
    let mut chunk: Vec<f32> = Vec::new();
    let mut applied_level: Option<f32> = None;
    'device: loop {
        if shared.closed.load(Ordering::Acquire) {
            return;
        }
        let revision = shared.output_revision.load(Ordering::Acquire);
        let selected = lock(&shared.output).clone();
        let output = match open_output(selected.as_deref(), channels, rate) {
            Ok(output) => output,
            Err(error) => {
                // No output at all (nothing plugged in): retry, and say so meanwhile.
                {
                    let mut state = lock(&shared.state);
                    if state.engine_playing {
                        state.starved = true;
                    }
                }
                let queue = lock(&shared.queue);
                let _ = shared.wake.wait_timeout(queue, Duration::from_millis(500));
                let _ = error;
                continue 'device;
            }
        };
        let following_default = selected.is_none() || output.device.as_deref() != selected.as_deref();
        let mut default_checked = Instant::now();
        let mut generation = u64::MAX;
        let mut base_ms = 0u64;
        let mut written: u64 = 0;
        let mut running = false;
        loop {
            if shared.closed.load(Ordering::Acquire) {
                return;
            }
            if shared.output_revision.load(Ordering::Acquire) != revision {
                keep_position(&shared, base_ms, written, rate);
                continue 'device;
            }
            if following_default && default_checked.elapsed() >= DEFAULT_CHECK {
                default_checked = Instant::now();
                let wanted = lock(&shared.output).clone();
                let target = wanted.or_else(outputs::default_id);
                if target.is_some() && target != output.device {
                    keep_position(&shared, base_ms, written, rate);
                    continue 'device;
                }
            }
            // A seek (or the first samples) begins a new generation: drop what the device holds.
            {
                let queue = lock(&shared.queue);
                if queue.generation != generation {
                    generation = queue.generation;
                    base_ms = queue.base_ms;
                    written = 0;
                    drop(queue);
                    unsafe {
                        let _ = output.client.Stop();
                        let _ = output.client.Reset();
                    }
                    running = false;
                    analyser.reset();
                    applied_level = None;
                }
            }
            let padding = match unsafe { output.client.GetCurrentPadding() } {
                Ok(padding) => padding,
                Err(_) => {
                    // The device went away: reopen (on the default if the chosen one is gone).
                    keep_position(&shared, base_ms, written, rate);
                    continue 'device;
                }
            };
            let heard = written.saturating_sub(u64::from(padding));
            let (wanted, level_now) = {
                let mut state = lock(&shared.state);
                if !state.position_pending && !state.ended {
                    state.position_ms = base_ms + heard * 1000 / u64::from(rate);
                }
                state.step_fade();
                (state.engine_playing, state.level())
            };
            if wanted {
                let space = output.frames.saturating_sub(padding) as usize;
                let (eos, taken) = {
                    let mut queue = lock(&shared.queue);
                    let take = (space * channels).min(queue.samples.len());
                    chunk.clear();
                    chunk.extend(queue.samples.drain(..take));
                    (queue.eos && queue.samples.is_empty(), take)
                };
                if taken > 0 {
                    let frames = taken / channels;
                    sound.process(&mut chunk, channels);
                    analyser.push(&chunk, channels, &shared.spectrum);
                    let from = applied_level.unwrap_or(level_now);
                    for (index, frame) in chunk.chunks_exact_mut(channels).enumerate() {
                        let level = from + (level_now - from) * (index + 1) as f32 / frames as f32;
                        for sample in frame {
                            *sample *= level;
                        }
                    }
                    applied_level = Some(level_now);
                    let ok = unsafe {
                        output.render.GetBuffer(frames as u32).and_then(|buffer| {
                            std::ptr::copy_nonoverlapping(chunk.as_ptr(), buffer.cast::<f32>(), frames * channels);
                            output.render.ReleaseBuffer(frames as u32, 0)
                        })
                    };
                    if ok.is_err() {
                        keep_position(&shared, base_ms, written, rate);
                        continue 'device;
                    }
                    written += frames as u64;
                    lock(&shared.state).starved = false;
                } else if padding == 0 {
                    if eos {
                        finish(&shared);
                    } else {
                        lock(&shared.state).starved = true;
                    }
                }
                if !running && written > 0 {
                    running = unsafe { output.client.Start() }.is_ok();
                }
            } else if running {
                unsafe {
                    let _ = output.client.Stop();
                }
                running = false;
                applied_level = None;
            }
            if running {
                unsafe { WaitForSingleObject(output.event, 20) };
            } else {
                let queue = lock(&shared.queue);
                let _ = shared.wake.wait_timeout(queue, Duration::from_millis(15));
            }
        }
    }
}

/// Before reopening the output: the samples still queued start where the written ones ended (what
/// the old device had not played yet is dropped, at most one short buffer).
fn keep_position(shared: &Shared, base_ms: u64, written: u64, rate: u32) {
    lock(&shared.queue).base_ms = base_ms + written * 1000 / u64::from(rate.max(1));
}

/// The item played to its end.
fn finish(shared: &Shared) {
    let mut state = lock(&shared.state);
    if state.ended {
        return;
    }
    state.ended = true;
    state.wants_playing = false;
    state.position_pending = false;
    state.engine_playing = false;
    if state.duration_ms > 0 {
        state.position_ms = state.duration_ms;
    }
    if let Some(source) = &state.source {
        source.finish();
    }
}
