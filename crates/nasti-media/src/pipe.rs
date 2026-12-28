use crate::archive_media::{ArchiveHttp, ArchiveMedia, MP3_MIME};
use crate::mp4_duration::{self, Header, HEADER_LIMIT};
use crate::vault::{valid_media_id, Vault, VaultError, VaultPlaybackFile, VIDEO_ONLY};
use crate::youtube_media::{
    youtube_vault_key, YoutubeHttp, YoutubePublicPlaylist, YoutubeSearchResults, YoutubeStream,
};
use axum::body::{Body, Bytes};
use axum::extract::{Path, State};
use axum::http::header::{
    ACCEPT_RANGES, CACHE_CONTROL, CONTENT_LENGTH, CONTENT_RANGE, CONTENT_TYPE, RANGE,
};
use axum::http::{HeaderMap, Method, Response, StatusCode};
use axum::routing::get;
use axum::Router;
use futures_util::{Stream, StreamExt};
use std::{
    collections::HashMap,
    io,
    io::SeekFrom,
    net::SocketAddr,
    path::PathBuf,
    pin::Pin,
    sync::{Arc, Mutex, OnceLock, RwLock},
    time::Duration,
};
use tokio::fs::File;
use tokio::io::{AsyncReadExt, AsyncSeekExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::task::JoinHandle;
use tokio_util::io::ReaderStream;
use uuid::Uuid;

pub struct MediaSource {
    pub id: String,
    pub audio_path: PathBuf,
    pub video_path: Option<PathBuf>,
}

impl MediaSource {
    fn path(&self, mode: &str) -> Option<&PathBuf> {
        match mode {
            "audio" => Some(&self.audio_path),
            "video" => self.video_path.as_ref(),
            _ => None,
        }
    }
}

struct Registry {
    token: String,
    sources: HashMap<String, MediaSource>,
    playbacks: RwLock<HashMap<String, Arc<PlaybackEntry>>>,
    http: ArchiveHttp,
    youtube: YoutubeHttp,
    vault: Arc<Vault>,
}

enum OriginalMedia {
    Bundled(PathBuf),
    Archive(ArchiveMedia),
    Youtube(YoutubeSource),
    VaultOnly,
}

/// How a YouTube stream was resolved, so a failed or expired one can be resolved the same way.
#[derive(Clone, Copy)]
enum YoutubeKind {
    /// `resolve(id, mode)`: audio, or a single progressive video.
    Single,
    /// The video half of a separately encoded video + audio pair.
    PairVideo,
    /// The audio half of that pair.
    PairAudio,
}

/// One playback's YouTube stream. The address can be swapped for a fresh one mid-play.
struct YoutubeSource {
    id: String,
    mode: String,
    kind: YoutubeKind,
    stream: RwLock<YoutubeStream>,
    renewing: tokio::sync::Mutex<()>,
}

impl YoutubeSource {
    fn new(id: &str, mode: &str, kind: YoutubeKind, stream: YoutubeStream) -> Self {
        Self { id: id.to_owned(), mode: mode.to_owned(), kind, stream: RwLock::new(stream), renewing: Default::default() }
    }

    fn current(&self) -> YoutubeStream {
        self.stream.read().map(|stream| stream.clone()).unwrap_or_else(|poisoned| poisoned.into_inner().clone())
    }

    fn size(&self) -> u64 {
        self.current().size
    }

    /// Replace `failed` with a newly resolved address (once, however many requests noticed).
    /// The media must be byte-identical in length, or positions the player knows would break.
    async fn renew(&self, youtube: &YoutubeHttp, failed: &YoutubeStream) -> io::Result<()> {
        let _turn = self.renewing.lock().await;
        if !self.current().same_address(failed) {
            return Ok(()); // Another request already renewed it.
        }
        let next = match self.kind {
            YoutubeKind::Single => youtube.refresh(&self.id, &self.mode).await?,
            #[cfg(any(target_os = "macos", target_os = "windows", target_os = "ios"))]
            YoutubeKind::PairVideo | YoutubeKind::PairAudio => {
                let (video, audio) = youtube.resolve_video(&self.id).await?;
                match self.kind {
                    YoutubeKind::PairVideo => video,
                    _ => audio.ok_or_else(|| io::Error::other("YouTube 视频音轨暂不可用"))?,
                }
            }
            #[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "ios")))]
            _ => return Err(io::Error::other("YouTube 媒体暂不可用")),
        };
        if next.size != failed.size {
            return Err(io::Error::other("YouTube 媒体已变化，请重新播放"));
        }
        if let Ok(mut stream) = self.stream.write() {
            *stream = next;
        }
        Ok(())
    }
}

/// Read a byte range of a YouTube stream, recovering on the way: an address about to expire is
/// renewed first; a failed request is retried once, then retried again on a renewed address.
async fn youtube_fetch(
    youtube: &YoutubeHttp,
    source: &YoutubeSource,
    start: u64,
    end: u64,
) -> io::Result<reqwest::Response> {
    let stream = source.current();
    if !stream.fresh_for(std::time::Duration::from_secs(60)) {
        let _ = source.renew(youtube, &stream).await;
    }
    let stream = source.current();
    if let Ok(response) = youtube.get(&stream, start, end).await {
        return Ok(response);
    }
    tokio::time::sleep(std::time::Duration::from_millis(250)).await;
    if let Ok(response) = youtube.get(&stream, start, end).await {
        return Ok(response);
    }
    source.renew(youtube, &stream).await?;
    youtube.get(&source.current(), start, end).await
}

struct PlaybackEntry {
    media_id: String,
    mode: String,
    original: OriginalMedia,
    vault: Mutex<PlaybackVault>,
    /// Header bytes to clear so the player sees the real length (see `mp4_duration`); learnt
    /// from the first bytes served. Empty when the media needs no change.
    duration_fix: OnceLock<Vec<(u64, u64)>>,
}

struct PlaybackVault {
    active: bool,
    file: Option<VaultPlaybackFile>,
}

impl PlaybackEntry {
    fn vault_file(&self, vault: &Vault) -> Option<VaultPlaybackFile> {
        let mut state = self.vault.lock().ok()?;
        if !state.active {
            return vault.playback_file(&self.media_id, &self.mode);
        }
        if state.file.is_none() {
            state.file = vault.playback_file(&self.media_id, &self.mode);
        }
        state.file.clone()
    }
}

/// Owns the Range URL assigned to one native player's current media item.
pub struct PlaybackSource {
    key: String,
    url: String,
    companion: Option<Box<PlaybackSource>>,
    entry: Arc<PlaybackEntry>,
    registry: Arc<Registry>,
}

impl PlaybackSource {
    pub fn url(&self) -> &str {
        &self.url
    }

    pub fn companion_url(&self) -> Option<&str> {
        self.companion.as_ref().map(|source| source.url())
    }

    pub fn finish(&self) {
        if let Some(companion) = &self.companion {
            companion.finish();
        }
        let mut state = self
            .entry
            .vault
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        state.active = false;
        state.file = None;
    }

    pub fn restart(&self) {
        if let Some(companion) = &self.companion {
            companion.restart();
        }
        let mut state = self
            .entry
            .vault
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        if !state.active {
            state.active = true;
            state.file = self
                .registry
                .vault
                .playback_file(&self.entry.media_id, &self.entry.mode);
        }
    }
}

impl Drop for PlaybackSource {
    fn drop(&mut self) {
        self.finish();
        let mut playbacks = self
            .registry
            .playbacks
            .write()
            .unwrap_or_else(|error| error.into_inner());
        playbacks.remove(&self.key);
    }
}

pub struct MediaPipe {
    address: RwLock<SocketAddr>,
    registry: Arc<Registry>,
    server: tokio::sync::Mutex<JoinHandle<()>>,
}

/// How long the proxy may take to answer itself before it counts as gone.
const SELF_CHECK: Duration = Duration::from_millis(800);

impl MediaPipe {
    pub async fn start(sources: Vec<MediaSource>, vault: Arc<Vault>) -> io::Result<Self> {
        let listener = TcpListener::bind(("127.0.0.1", 0)).await?;
        let address = listener.local_addr()?;
        let registry = Arc::new(Registry {
            token: Uuid::new_v4().simple().to_string(),
            sources: sources
                .into_iter()
                .filter(|source| valid_media_id(&source.id))
                .map(|source| (source.id.clone(), source))
                .collect(),
            playbacks: RwLock::new(HashMap::new()),
            http: ArchiveHttp::new().map_err(io::Error::other)?,
            youtube: YoutubeHttp::new().map_err(io::Error::other)?,
            vault,
        });
        Ok(Self {
            address: RwLock::new(address),
            server: tokio::sync::Mutex::new(Self::serve(listener, &registry)),
            registry,
        })
    }

    fn serve(listener: TcpListener, registry: &Arc<Registry>) -> JoinHandle<()> {
        let router = Router::new()
            .route("/media/:token/:session", get(serve).head(serve))
            .with_state(Arc::clone(registry));
        tokio::spawn(async move {
            if let Err(error) = axum::serve(listener, router).await {
                tracing::error!(%error, "Authorized media loopback server stopped");
            }
        })
    }

    fn address(&self) -> SocketAddr {
        *self.address.read().unwrap_or_else(|error| error.into_inner())
    }

    /// Make sure the proxy still answers, and open it again if not. A phone takes the listening
    /// socket away from an app it has suspended. Returns whether it was reopened: addresses handed
    /// out before then may be dead, so ask for a new one. Resolved streams are kept.
    pub async fn ensure_serving(&self) -> io::Result<bool> {
        let mut server = self.server.lock().await;
        if !server.is_finished() && self.answers().await {
            return Ok(false);
        }
        server.abort();
        let _ = (&mut *server).await; // lets go of the old socket
        let before = self.address();
        let listener = match TcpListener::bind(before).await {
            Ok(listener) => listener,
            Err(_) => TcpListener::bind(("127.0.0.1", 0)).await?,
        };
        *self.address.write().unwrap_or_else(|error| error.into_inner()) = listener.local_addr()?;
        *server = Self::serve(listener, &self.registry);
        Ok(true)
    }

    /// An unknown session is answered with an error page; any answer will do.
    async fn answers(&self) -> bool {
        tokio::time::timeout(SELF_CHECK, async {
            let mut stream = TcpStream::connect(self.address()).await?;
            stream.write_all(b"GET /media/-/- HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n").await?;
            let mut start = [0; 5];
            stream.read_exact(&mut start).await?;
            io::Result::Ok(&start == b"HTTP/")
        })
        .await
        .is_ok_and(|answer| answer.unwrap_or(false))
    }

    pub fn bundled_playback(&self, id: &str, mode: &str) -> Option<PlaybackSource> {
        let path = self.registry.sources.get(id)?.path(mode)?;
        self.begin_playback(id, mode, OriginalMedia::Bundled(path.clone()))
    }

    pub fn archive_playback(&self, id: &str, media: ArchiveMedia) -> Option<PlaybackSource> {
        if !valid_media_id(id) || self.registry.sources.contains_key(id) {
            return None;
        }
        self.begin_playback(id, "audio", OriginalMedia::Archive(media))
    }

    pub async fn youtube_search(
        &self,
        query: &str,
        filter: &str,
    ) -> io::Result<YoutubeSearchResults> {
        self.registry.youtube.search(query, filter).await
    }

    /// The official music video of a song: among its artist's own videos (D22), else matched
    /// strictly in a search (D8). `None` when not found.
    pub async fn youtube_official_video(&self, video_id: &str, title: &str, artist: &str) -> io::Result<Option<String>> {
        self.registry.youtube.official_video(video_id, title, artist).await
    }

    /// Read a public playlist without signing in (link preview before subscribing).
    pub async fn youtube_public_playlist(&self, id: &str) -> io::Result<YoutubePublicPlaylist> {
        self.registry.youtube.public_playlist(id).await
    }

    pub async fn youtube_playback(&self, id: &str, mode: &str) -> io::Result<PlaybackSource> {
        let key = youtube_vault_key(id).ok_or_else(|| io::Error::other("YouTube 视频 ID 无效"))?;
        let register = |mode, original| {
            self.begin_playback(&key, mode, original)
                .ok_or_else(|| io::Error::other("无法创建 YouTube 播放会话"))
        };
        if let Some(path) = self.registry.vault.path(&key, mode) {
            let mut source = register(mode, OriginalMedia::VaultOnly)?;
            if path.file_name().is_some_and(|name| name == VIDEO_ONLY) {
                source.companion = Some(Box::new(register("audio", OriginalMedia::VaultOnly)?));
            }
            return Ok(source);
        }
        #[cfg(any(target_os = "macos", target_os = "windows", target_os = "ios"))]
        if mode == "video" {
            // The separately encoded streams may be unavailable to this client; then fall through.
            if let Ok((video, audio)) = self.registry.youtube.resolve_video(id).await {
                let kind = if audio.is_some() { YoutubeKind::PairVideo } else { YoutubeKind::Single };
                let mut source = register(mode, OriginalMedia::Youtube(YoutubeSource::new(id, mode, kind, video)))?;
                if let Some(audio) = audio {
                    // The audio paired with this video must keep the extractor's common timeline.
                    source.companion =
                        Some(Box::new(self.begin_youtube_companion(&key, id, audio)?));
                }
                return Ok(source);
            }
        }
        let stream = self.registry.youtube.resolve(id, mode).await?;
        register(mode, OriginalMedia::Youtube(YoutubeSource::new(id, mode, YoutubeKind::Single, stream)))
    }

    /// Whether the track can start without running yt-dlp: a Vault copy or a resolved address.
    pub fn youtube_ready(&self, id: &str, mode: &str) -> bool {
        youtube_vault_key(id).is_some_and(|key| self.registry.vault.path(&key, mode).is_some())
            || self.registry.youtube.is_resolved(id, mode)
    }

    /// Resolve a track ahead of time (the next one in the queue), so playing it starts at once.
    /// Nothing to do when the Vault already holds it.
    pub async fn youtube_preload(&self, id: &str, mode: &str) -> io::Result<()> {
        let key = youtube_vault_key(id).ok_or_else(|| io::Error::other("YouTube 视频 ID 无效"))?;
        if self.registry.vault.path(&key, mode).is_some() {
            return Ok(());
        }
        self.registry.youtube.resolve(id, mode).await.map(|_| ())
    }

    #[cfg(any(target_os = "macos", target_os = "windows", target_os = "ios"))]
    fn begin_youtube_companion(
        &self,
        key: &str,
        id: &str,
        audio: YoutubeStream,
    ) -> io::Result<PlaybackSource> {
        let source = YoutubeSource::new(id, "video", YoutubeKind::PairAudio, audio);
        self.begin_playback(key, "audio-companion", OriginalMedia::Youtube(source))
            .ok_or_else(|| io::Error::other("无法创建 YouTube 视频的音轨"))
    }

    pub async fn save_youtube(&self, id: String, include_video: bool) -> Result<(), VaultError> {
        let key = youtube_vault_key(&id).ok_or(VaultError::InvalidId)?;
        let registry = Arc::clone(&self.registry);
        tokio::spawn(async move {
            registry
                .vault
                .download_youtube(&key, &id, include_video, &registry.youtube)
                .await
        })
        .await
        .map_err(|_| VaultError::Busy)?
    }

    fn begin_playback(
        &self,
        media_id: &str,
        mode: &str,
        original: OriginalMedia,
    ) -> Option<PlaybackSource> {
        let key = Uuid::new_v4().simple().to_string();
        let mut playbacks = self.registry.playbacks.write().ok()?;
        let entry = Arc::new(PlaybackEntry {
            media_id: media_id.to_owned(),
            mode: mode.to_owned(),
            original,
            vault: Mutex::new(PlaybackVault {
                active: true,
                file: self.registry.vault.playback_file(media_id, mode),
            }),
            duration_fix: OnceLock::new(),
        });
        playbacks.insert(key.clone(), Arc::clone(&entry));
        Some(PlaybackSource {
            url: format!("http://{}/media/{}/{key}", self.address(), self.registry.token),
            key,
            companion: None,
            entry,
            registry: Arc::clone(&self.registry),
        })
    }

    pub async fn remove_saved(&self, id: String) -> Result<bool, VaultError> {
        let registry = Arc::clone(&self.registry);
        tokio::task::spawn_blocking(move || {
            registry.vault.remove_with(&id, || {
                let sessions = registry.playbacks.read().map_err(|_| VaultError::Busy)?;
                for playback in sessions.values().filter(|playback| playback.media_id == id) {
                    let mut state = playback.vault.lock().map_err(|_| VaultError::Busy)?;
                    if state.active && state.file.is_none() {
                        state.file = registry.vault.playback_file(&id, &playback.mode);
                    }
                }
                Ok(())
            })
        })
        .await
        .map_err(|_| VaultError::Busy)?
    }

    pub async fn save_archive(&self, id: String, media: ArchiveMedia) -> Result<(), VaultError> {
        let registry = Arc::clone(&self.registry);
        // Keep the atomic save alive if an IPC caller disconnects during the download.
        tokio::spawn(async move {
            registry
                .vault
                .download_archive(&id, &media, &registry.http)
                .await
        })
        .await
        .map_err(|_| VaultError::Busy)?
    }
}

impl Drop for MediaPipe {
    fn drop(&mut self) {
        self.server.get_mut().abort();
    }
}

async fn serve(
    State(registry): State<Arc<Registry>>,
    Path((token, session)): Path<(String, String)>,
    method: Method,
    headers: HeaderMap,
) -> Response<Body> {
    if token != registry.token {
        return empty_response(StatusCode::NOT_FOUND);
    }
    let playback = registry
        .playbacks
        .read()
        .ok()
        .and_then(|playbacks| playbacks.get(&session).cloned());
    let Some(playback) = playback else {
        return empty_response(StatusCode::NOT_FOUND);
    };
    let mime = match (&playback.original, playback.mode.as_str()) {
        (_, "video") => "video/mp4",
        (OriginalMedia::Archive(_), _) => MP3_MIME,
        _ => "audio/mp4",
    };

    if let Some(lease) = playback.vault_file(&registry.vault) {
        if let Ok(file) = lease.open() {
            let fix = matches!(playback.original, OriginalMedia::Youtube(_) | OriginalMedia::VaultOnly)
                .then(|| Arc::clone(&playback));
            return serve_file(File::from_std(file), &headers, method, mime, Some(lease), fix).await;
        }
    }
    match &playback.original {
        OriginalMedia::Bundled(path) => match File::open(path).await {
            Ok(file) => serve_file(file, &headers, method, mime, None, None).await,
            Err(_) => empty_response(StatusCode::NOT_FOUND),
        },
        OriginalMedia::Archive(media) => {
            serve_archive(&registry.http, media, &headers, method).await
        }
        OriginalMedia::Youtube(source) => {
            let size = source.size();
            let Some(range) = ResponseRange::from_headers(&headers, size) else {
                return out_of_range(size);
            };
            if method == Method::HEAD {
                return range.response(size, mime, Body::empty());
            }
            let first_end = range
                .end()
                .min(range.start.saturating_add(YOUTUBE_RANGE_CHUNK - 1));
            match youtube_fetch(&registry.youtube, source, range.start, first_end).await {
                Ok(first) => range.response(
                    size,
                    mime,
                    Body::from_stream(fix_durations(
                        youtube_body(
                            registry.clone(),
                            playback.clone(),
                            first,
                            range.start,
                            first_end,
                            range.end(),
                        ),
                        range.start,
                        playback.clone(),
                    )),
                ),
                Err(_) => empty_response(StatusCode::BAD_GATEWAY),
            }
        }
        OriginalMedia::VaultOnly => empty_response(StatusCode::NOT_FOUND),
    }
}

struct ResponseRange {
    start: u64,
    length: u64,
    partial: bool,
}

impl ResponseRange {
    fn from_headers(headers: &HeaderMap, size: u64) -> Option<Self> {
        match headers.get(RANGE) {
            Some(range) => {
                let (start, length) = byte_range(range.to_str().ok()?, size)?;
                Some(Self {
                    start,
                    length,
                    partial: true,
                })
            }
            None => Some(Self {
                start: 0,
                length: size,
                partial: false,
            }),
        }
    }

    fn end(&self) -> u64 {
        self.start + self.length - 1
    }

    fn response(&self, size: u64, mime: &str, body: Body) -> Response<Body> {
        let mut response = Response::builder()
            .header(ACCEPT_RANGES, "bytes")
            .header(CACHE_CONTROL, "no-store")
            .header(CONTENT_LENGTH, self.length)
            .header(CONTENT_TYPE, mime);
        if self.partial {
            response = response.status(StatusCode::PARTIAL_CONTENT).header(
                CONTENT_RANGE,
                format!("bytes {}-{}/{size}", self.start, self.end()),
            );
        }
        response.body(body).unwrap()
    }
}

async fn serve_file(
    mut file: File,
    headers: &HeaderMap,
    method: Method,
    mime: &str,
    lease: Option<VaultPlaybackFile>,
    fix: Option<Arc<PlaybackEntry>>,
) -> Response<Body> {
    let Ok(metadata) = file.metadata().await else {
        return empty_response(StatusCode::INTERNAL_SERVER_ERROR);
    };
    let size = metadata.len();
    let Some(range) = ResponseRange::from_headers(headers, size) else {
        return out_of_range(size);
    };
    if method == Method::HEAD {
        return range.response(size, mime, Body::empty());
    }
    // A saved YouTube copy has the same doubled length as the stream: read its header once.
    let fields = match &fix {
        Some(entry) => match entry.duration_fix.get() {
            Some(fields) => fields.clone(),
            None => {
                let mut head = vec![0; HEADER_LIMIT.min(size as usize)];
                let read = file.read_exact(&mut head).await.is_ok();
                let fields = match (read, mp4_duration::header(&head)) {
                    (true, Header::Fields(fields)) => fields,
                    _ => Vec::new(),
                };
                entry.duration_fix.get_or_init(|| fields).clone()
            }
        },
        None => Vec::new(),
    };
    if file.seek(SeekFrom::Start(range.start)).await.is_err() {
        return empty_response(StatusCode::INTERNAL_SERVER_ERROR);
    }
    let mut offset = range.start;
    let body = ReaderStream::new(file.take(range.length)).map(move |chunk| {
        // Keep removed bytes accounted for until this Range response releases the file.
        let _ = &lease;
        let chunk = chunk?;
        let at = offset;
        offset += chunk.len() as u64;
        Ok::<_, io::Error>(patched(chunk, at, &fields))
    });
    range.response(size, mime, Body::from_stream(body))
}

async fn serve_archive(
    http: &ArchiveHttp,
    media: &ArchiveMedia,
    headers: &HeaderMap,
    method: Method,
) -> Response<Body> {
    let size = media.size;
    let Some(range) = ResponseRange::from_headers(headers, size) else {
        return out_of_range(size);
    };
    if method == Method::HEAD {
        return range.response(size, MP3_MIME, Body::empty());
    }
    let response = http
        .get(media, range.partial.then(|| (range.start, range.end())))
        .await;
    let Ok(response) = response else {
        return empty_response(StatusCode::BAD_GATEWAY);
    };
    range.response(size, MP3_MIME, exact_body(response, range.length))
}

const YOUTUBE_RANGE_CHUNK: u64 = 4 * 1024 * 1024;

type ByteStream = Pin<Box<dyn Stream<Item = io::Result<Bytes>> + Send>>;

fn patched(chunk: Bytes, offset: u64, fields: &[(u64, u64)]) -> Bytes {
    let end = offset + chunk.len() as u64;
    if !fields.iter().any(|&(start, length)| start < end && start + length > offset) {
        return chunk;
    }
    let mut owned = chunk.to_vec();
    mp4_duration::patch(&mut owned, offset, fields);
    Bytes::from(owned)
}

/// Clears the doubled length in a YouTube stream's header (see `mp4_duration`). A response from
/// the start of the file holds the header back until it is complete, then remembers what to
/// clear for every later response of this playback.
fn fix_durations(inner: ByteStream, start: u64, entry: Arc<PlaybackEntry>) -> ByteStream {
    let collecting = (start == 0 && entry.duration_fix.get().is_none()).then(Vec::new);
    Box::pin(futures_util::stream::try_unfold(
        (inner, start, collecting, entry),
        |(mut inner, offset, mut collecting, entry)| async move {
            loop {
                let next = inner.next().await.transpose()?;
                let Some(buffer) = collecting.as_mut() else {
                    let Some(chunk) = next else { return Ok(None) };
                    let fields = entry.duration_fix.get().map(Vec::as_slice).unwrap_or_default();
                    let length = chunk.len() as u64;
                    let chunk = patched(chunk, offset, fields);
                    return Ok(Some((chunk, (inner, offset + length, None, entry))));
                };
                let ended = next.is_none();
                if let Some(chunk) = next {
                    buffer.extend_from_slice(&chunk);
                }
                let fields = match mp4_duration::header(buffer) {
                    Header::Fields(fields) => Some(entry.duration_fix.get_or_init(|| fields).clone()),
                    Header::NeedMore if ended => None, // a short probe (e.g. bytes 0-1)
                    Header::NeedMore => continue,
                };
                let mut head = collecting.take().unwrap_or_default();
                if let Some(fields) = fields {
                    mp4_duration::patch(&mut head, offset, &fields);
                }
                if head.is_empty() {
                    return Ok(None);
                }
                let length = head.len() as u64;
                return Ok(Some((Bytes::from(head), (inner, offset + length, None, entry))));
            }
        },
    ))
}

fn youtube_body(
    registry: Arc<Registry>,
    playback: Arc<PlaybackEntry>,
    first: reqwest::Response,
    start: u64,
    first_end: u64,
    end: u64,
) -> ByteStream {
    Box::pin(futures_util::stream::try_unfold(
        (registry, playback, first, start, first_end),
        move |(registry, playback, mut response, offset, mut segment_end)| async move {
            if offset > end {
                return Ok(None);
            }
            if offset > segment_end {
                let OriginalMedia::Youtube(source) = &playback.original else {
                    unreachable!()
                };
                segment_end = end.min(offset.saturating_add(YOUTUBE_RANGE_CHUNK - 1));
                response = youtube_fetch(&registry.youtube, source, offset, segment_end).await?;
            }
            // A connection dropped mid-segment: ask again for the rest of it (youtube_fetch
            // retries and renews the address as needed) instead of ending the playback.
            let chunk = match response.chunk().await {
                Ok(Some(chunk)) => chunk,
                _ => {
                    let OriginalMedia::Youtube(source) = &playback.original else {
                        unreachable!()
                    };
                    response = youtube_fetch(&registry.youtube, source, offset, segment_end).await?;
                    response
                        .chunk()
                        .await
                        .map_err(|error| io::Error::other(error.without_url()))?
                        .ok_or_else(|| {
                            io::Error::new(
                                io::ErrorKind::UnexpectedEof,
                                "Incomplete YouTube media segment",
                            )
                        })?
                }
            };
            let offset = offset + chunk.len() as u64;
            if offset > segment_end + 1 {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "Oversized YouTube media segment",
                ));
            }
            Ok(Some((
                chunk,
                (registry, playback, response, offset, segment_end),
            )))
        },
    ))
}

fn exact_body(response: reqwest::Response, length: u64) -> Body {
    let body = futures_util::stream::try_unfold(
        (response, length),
        |(mut response, remaining)| async move {
            if remaining == 0 {
                return Ok(None);
            }
            let chunk = response
                .chunk()
                .await
                .map_err(|error| io::Error::other(error.without_url()))?
                .ok_or_else(|| {
                    io::Error::new(io::ErrorKind::UnexpectedEof, "Incomplete media response")
                })?;
            let left = remaining.checked_sub(chunk.len() as u64).ok_or_else(|| {
                io::Error::new(io::ErrorKind::InvalidData, "Oversized media response")
            })?;
            Ok::<_, io::Error>(Some((chunk, (response, left))))
        },
    );
    Body::from_stream(body)
}

fn empty_response(status: StatusCode) -> Response<Body> {
    Response::builder()
        .status(status)
        .body(Body::empty())
        .unwrap()
}

fn out_of_range(size: u64) -> Response<Body> {
    Response::builder()
        .status(StatusCode::RANGE_NOT_SATISFIABLE)
        .header(ACCEPT_RANGES, "bytes")
        .header(CONTENT_RANGE, format!("bytes */{size}"))
        .body(Body::empty())
        .unwrap()
}

fn byte_range(value: &str, size: u64) -> Option<(u64, u64)> {
    let (first, last) = value.strip_prefix("bytes=")?.split_once('-')?;
    if size == 0 {
        return None;
    }
    if first.is_empty() {
        let length = last.parse::<u64>().ok()?.min(size);
        return (length > 0).then(|| (size - length, length));
    }
    let start: u64 = first.parse().ok()?;
    let end = if last.is_empty() {
        size - 1
    } else {
        last.parse::<u64>().ok()?.min(size - 1)
    };
    (start <= end).then(|| (start, end - start + 1))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn range_handles_avplayer_probe_and_suffix() {
        assert_eq!(byte_range("bytes=0-1", 10), Some((0, 2)));
        assert_eq!(byte_range("bytes=4-", 10), Some((4, 6)));
        assert_eq!(byte_range("bytes=-3", 10), Some((7, 3)));
        assert_eq!(byte_range("bytes=7-20", 10), Some((7, 3)));
        assert_eq!(byte_range("bytes=11-", 10), None);
        assert_eq!(byte_range("bytes=-0", 10), None);
        assert_eq!(byte_range("bytes=0-1,3-4", 10), None);
    }

    #[tokio::test]
    async fn removed_archive_copy_remains_seekable_until_playback_finishes() {
        let scratch = tempfile::tempdir().unwrap();
        let vault = Arc::new(Vault::open(scratch.path().join("vault")).unwrap());
        let cached = scratch.path().join("vault/ia-offline");
        std::fs::create_dir(&cached).unwrap();
        std::fs::write(cached.join("audio.mp3"), b"abcdefghij").unwrap();
        let pipe = MediaPipe::start(vec![], Arc::clone(&vault)).await.unwrap();
        let media = ArchiveMedia::new(
            "not-an-archive-item",
            "song.mp3",
            10,
            "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
        )
        .unwrap();
        let source = pipe.archive_playback("ia-offline", media).unwrap();
        let client = reqwest::Client::builder().no_proxy().build().unwrap();
        let response = client
            .get(source.url())
            .header(RANGE, "bytes=2-4")
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::PARTIAL_CONTENT);
        assert_eq!(response.headers()[CONTENT_RANGE], "bytes 2-4/10");
        assert_eq!(response.headers()[CONTENT_TYPE], MP3_MIME);
        assert_eq!(response.bytes().await.unwrap().as_ref(), b"cde");

        let storage = Arc::clone(&vault);
        tokio::task::spawn_blocking(move || storage.set_limit(10).unwrap())
            .await
            .unwrap();
        assert!(pipe.remove_saved("ia-offline".into()).await.unwrap());
        let storage = Arc::clone(&vault);
        tokio::task::spawn_blocking(move || {
            assert!(storage.path("ia-offline", "audio").is_none());
            assert!(storage.items().unwrap().is_empty());
            assert_eq!(storage.stats().unwrap(), (10, 10, 0));
            assert!(matches!(
                storage.set_limit(9),
                Err(VaultError::LimitBelowUsage)
            ));
        })
        .await
        .unwrap();

        for (requested, expected) in [("bytes=7-9", b"hij"), ("bytes=0-2", b"abc")] {
            let response = client
                .get(source.url())
                .header(RANGE, requested)
                .send()
                .await
                .unwrap();
            assert_eq!(response.status(), StatusCode::PARTIAL_CONTENT);
            assert_eq!(response.bytes().await.unwrap().as_ref(), expected);
        }

        source.finish();
        let directory = scratch.path().join("vault");
        tokio::task::spawn_blocking(move || {
            assert_eq!(vault.stats().unwrap(), (0, 10, 0));
            assert!(std::fs::read_dir(directory).unwrap().all(|entry| {
                !entry
                    .unwrap()
                    .file_name()
                    .to_string_lossy()
                    .starts_with(".removed-")
            }));
        })
        .await
        .unwrap();
    }

    #[tokio::test]
    async fn prepared_copy_and_inflight_range_keep_the_removed_generation_separate() {
        let scratch = tempfile::tempdir().unwrap();
        let bundled = scratch.path().join("bundled.m4a");
        let old = scratch.path().join("old.m4a");
        let updated = scratch.path().join("updated.m4a");
        std::fs::write(&bundled, b"bundle").unwrap();
        std::fs::write(&old, b"old").unwrap();
        std::fs::write(&updated, b"newer").unwrap();
        let vault = Arc::new(Vault::open(scratch.path().join("vault")).unwrap());
        let setup = Arc::clone(&vault);
        tokio::task::spawn_blocking(move || setup.download("track", &old, None).unwrap())
            .await
            .unwrap();
        let pipe = MediaPipe::start(
            vec![MediaSource {
                id: "track".into(),
                audio_path: bundled,
                video_path: None,
            }],
            Arc::clone(&vault),
        )
        .await
        .unwrap();
        let first = pipe.bundled_playback("track", "audio").unwrap();
        let candidate = pipe.bundled_playback("track", "audio").unwrap();
        let lease = first.entry.vault_file(&vault).unwrap();
        let file = File::from_std(lease.open().unwrap());
        let response = serve_file(
            file,
            &HeaderMap::new(),
            Method::GET,
            "audio/mp4",
            Some(lease),
            None,
        )
        .await;

        let storage = Arc::clone(&vault);
        tokio::task::spawn_blocking(move || {
            assert!(storage.remove("track").unwrap());
            storage.download("track", &updated, None).unwrap();
        })
        .await
        .unwrap();
        let updated = pipe.bundled_playback("track", "audio").unwrap();
        let client = reqwest::Client::builder().no_proxy().build().unwrap();
        for (source, expected) in [
            (&candidate, b"old".as_slice()),
            (&updated, b"newer".as_slice()),
        ] {
            let response = client.get(source.url()).send().await.unwrap();
            assert_eq!(response.bytes().await.unwrap().as_ref(), expected);
        }

        let first_url = first.url().to_owned();
        drop(first);
        drop(candidate);
        let storage = Arc::clone(&vault);
        tokio::task::spawn_blocking(move || assert_eq!(storage.stats().unwrap().0, 8))
            .await
            .unwrap();
        assert_eq!(
            axum::body::to_bytes(response.into_body(), 3)
                .await
                .unwrap()
                .as_ref(),
            b"old"
        );
        assert_eq!(
            client.get(first_url).send().await.unwrap().status(),
            StatusCode::NOT_FOUND
        );
        tokio::task::spawn_blocking(move || assert_eq!(vault.stats().unwrap().0, 5))
            .await
            .unwrap();
    }
    #[tokio::test]
    async fn removal_preserves_a_copy_saved_after_playback_started() {
        let scratch = tempfile::tempdir().unwrap();
        let vault = Arc::new(Vault::open(scratch.path().join("vault")).unwrap());
        let pipe = MediaPipe::start(vec![], Arc::clone(&vault)).await.unwrap();
        let media = ArchiveMedia::new("fixture", "song.mp3", 10, &"a".repeat(40)).unwrap();
        let source = pipe.archive_playback("ia-fixture", media).unwrap();
        assert!(source.entry.vault.lock().unwrap().file.is_none());
        let copy = scratch.path().join("vault/ia-fixture");
        std::fs::create_dir(&copy).unwrap();
        std::fs::write(copy.join("audio.mp3"), b"downloaded").unwrap();

        assert!(pipe.remove_saved("ia-fixture".into()).await.unwrap());
        let response = reqwest::Client::builder()
            .no_proxy()
            .build()
            .unwrap()
            .get(source.url())
            .header(RANGE, "bytes=1-4")
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::PARTIAL_CONTENT);
        assert_eq!(response.bytes().await.unwrap().as_ref(), b"ownl");
        source.finish();
        let stats = tokio::task::spawn_blocking(move || vault.stats().unwrap())
            .await
            .unwrap();
        assert_eq!(stats.0, 0);
    }

    fn entry() -> Arc<PlaybackEntry> {
        Arc::new(PlaybackEntry {
            media_id: "id".into(),
            mode: "audio".into(),
            original: OriginalMedia::VaultOnly,
            vault: Mutex::new(PlaybackVault { active: true, file: None }),
            duration_fix: OnceLock::new(),
        })
    }

    fn pieces(data: &[u8], size: usize) -> ByteStream {
        let chunks: Vec<io::Result<Bytes>> =
            data.chunks(size).map(|piece| Ok(Bytes::copy_from_slice(piece))).collect();
        Box::pin(futures_util::stream::iter(chunks))
    }

    async fn collect(stream: ByteStream) -> Vec<u8> {
        stream
            .map(|chunk| chunk.unwrap().to_vec())
            .collect::<Vec<_>>()
            .await
            .concat()
    }

    #[tokio::test]
    async fn youtube_streams_lose_the_doubled_length_in_every_response() {
        let file = crate::mp4_duration::tests::sample(true);
        let mut expected = file.clone();
        let crate::mp4_duration::Header::Fields(fields) = crate::mp4_duration::header(&file) else {
            panic!("complete header")
        };
        crate::mp4_duration::patch(&mut expected, 0, &fields);
        let playback = entry();
        // AVPlayer's two-byte probe passes through untouched and learns nothing.
        assert_eq!(collect(fix_durations(pieces(&file[..2], 1), 0, playback.clone())).await, &file[..2]);
        assert!(playback.duration_fix.get().is_none());
        // The first full read, in small pieces, comes out with the header fixed.
        assert_eq!(collect(fix_durations(pieces(&file, 5), 0, playback.clone())).await, expected);
        // A later read starting inside the header is fixed from what was learnt.
        let from = 40;
        assert_eq!(
            collect(fix_durations(pieces(&file[from..], 9), from as u64, playback.clone())).await,
            &expected[from..]
        );
    }

    #[tokio::test]
    async fn a_proxy_whose_socket_was_taken_away_opens_again_where_it_was() {
        let folder = tempfile::tempdir().unwrap();
        let vault = Arc::new(Vault::open(folder.path().join("vault")).unwrap());
        let pipe = MediaPipe::start(vec![], vault).await.unwrap();
        let address = pipe.address();
        assert!(!pipe.ensure_serving().await.unwrap(), "a healthy proxy is left alone");
        pipe.server.lock().await.abort();
        tokio::time::sleep(Duration::from_millis(50)).await;
        assert!(!pipe.answers().await);
        assert!(pipe.ensure_serving().await.unwrap());
        assert!(pipe.answers().await);
        assert_eq!(pipe.address(), address);

        // Its port went to another program meanwhile: it moves.
        pipe.server.lock().await.abort();
        tokio::time::sleep(Duration::from_millis(50)).await;
        let _other = std::net::TcpListener::bind(address).unwrap();
        assert!(pipe.ensure_serving().await.unwrap());
        assert_ne!(pipe.address(), address);
        assert!(pipe.answers().await);
    }
}
