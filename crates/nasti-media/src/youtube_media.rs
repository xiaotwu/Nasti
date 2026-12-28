use reqwest::{
    header::{ACCEPT_ENCODING, CONTENT_LENGTH, CONTENT_RANGE, RANGE},
    Client, Response, StatusCode, Url,
};
use serde::Deserialize;
use std::{
    collections::HashMap,
    io,
    path::{Path, PathBuf},
    process::Stdio,
    sync::{Arc, Mutex},
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use tokio::process::Command;
use crate::youtube_music::{self, MusicSection};

/// Runs yt-dlp with these arguments and returns what it printed, or its error output.
pub type Extractor = fn(Vec<String>) -> Result<Vec<u8>, Vec<u8>>;
static EXTRACTOR: std::sync::OnceLock<Extractor> = std::sync::OnceLock::new();

/// Where programs cannot be launched (iOS), the host runs yt-dlp itself, in process. Called from
/// threads that may block; set once, before anything plays.
pub fn set_extractor(extractor: Extractor) {
    let _ = EXTRACTOR.set(extractor);
}

#[derive(Clone)]
pub(crate) struct YoutubeHttp {
    client: Client,
    search_slots: Arc<tokio::sync::Semaphore>,
    /// Resolved stream addresses by "id/mode", reused until shortly before they expire, so a
    /// replay, "previous" or a preloaded next track starts without running yt-dlp again.
    streams: Arc<Mutex<HashMap<String, YoutubeStream>>>,
    /// One resolution at a time per "id/mode": a preload and a play of the same track share it.
    resolving: Arc<Mutex<HashMap<String, Arc<tokio::sync::Mutex<()>>>>>,
    /// Each artist's own videos by artist channel, read once per session for MV lookups.
    artist_videos: Arc<Mutex<HashMap<String, Arc<Vec<YoutubeSearchHit>>>>>,
}

/// Artists whose videos are kept; the list is emptied when it is full.
const ARTIST_VIDEO_CACHE: usize = 64;

/// A new address stays closed (403) until about the `available_at` yt-dlp reports: a few seconds,
/// longer behind a pre-roll ad. It opens a little earlier than that, so probing starts this long
/// before the reported time.
const PROBE_LEAD: Duration = Duration::from_secs(5);
/// How long after `available_at` a 403 still counts as "not open yet".
const PROBE_GRACE: Duration = Duration::from_secs(4);
/// The shortest and longest time a closed address is waited for, whatever `available_at` says.
const PROBE_MIN_WAIT: Duration = Duration::from_secs(10);
const PROBE_MAX_WAIT: Duration = Duration::from_secs(40);
/// The error a video YouTube no longer serves resolves to (removed, private, region-locked). The
/// interface recognises this text and says so instead of offering a retry that cannot help.
pub(crate) const VIDEO_GONE: &str = "YouTube 上已无法播放这首（已下架、设为私享或有地区限制）";
const PROBE_INTERVAL: Duration = Duration::from_millis(700);
/// Most stream addresses kept; the oldest-expiring are dropped first.
const STREAM_CACHE_LIMIT: usize = 64;
/// A cached address is used only while it has at least this long left.
const STREAM_REUSE_MARGIN: Duration = Duration::from_secs(10 * 60);
/// Audio formats the native player can open, best first: AAC in M4A, any AAC, then a progressive
/// MP4 (its audio track plays) when YouTube withholds the separate AAC stream.
const AUDIO_FORMATS: &str =
    "bestaudio[ext=m4a][protocol=https]/bestaudio[acodec^=mp4a][protocol=https]/best[ext=mp4][acodec^=mp4a][protocol=https]";

fn unix_now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |now| now.as_secs())
}

/// One address as yt-dlp prints it.
#[derive(Deserialize)]
struct ExtractedFormat {
    url: Option<String>,
    /// Unix seconds; fractional when an ad can be skipped after a fraction of a second.
    available_at: Option<f64>,
}

/// The addresses of one extraction: a single stream, or video then audio.
#[derive(Debug)]
struct Extracted {
    urls: Vec<Url>,
    /// When the last of them opens (Unix seconds), if yt-dlp says.
    available_at: Option<u64>,
}

/// Reads the two lines `extract` asks yt-dlp to print: the chosen format, whose `url` is missing
/// when video and audio are separate, then the list of those separate formats.
fn parse_extracted(output: &[u8]) -> Option<Extracted> {
    if output.len() > 32_768 {
        return None;
    }
    let mut lines = std::str::from_utf8(output).ok()?.lines();
    let single: ExtractedFormat = serde_json::from_str(lines.next()?).ok()?;
    let formats = if single.url.is_some() {
        vec![single]
    } else {
        serde_json::from_str::<Vec<ExtractedFormat>>(lines.next()?).ok()?
    };
    let available_at = formats.iter()
        .filter_map(|format| format.available_at)
        .map(|at| at.ceil() as u64)
        .max();
    let urls = formats.iter()
        .map(|format| Url::parse(format.url.as_deref()?).ok().filter(allowed_cdn))
        .collect::<Option<Vec<_>>>()
        .filter(|urls| matches!(urls.len(), 1 | 2))?;
    Some(Extracted { urls, available_at })
}

/// From `now`: how long to wait before the first probe, and until when a 403 is probed again.
fn probe_window(available_at: Option<u64>, now: u64) -> (Duration, Duration) {
    let opens_in = Duration::from_secs(available_at.unwrap_or(now).saturating_sub(now))
        .min(PROBE_MAX_WAIT - PROBE_GRACE);
    (opens_in.saturating_sub(PROBE_LEAD), (opens_in + PROBE_GRACE).max(PROBE_MIN_WAIT))
}

#[derive(Deserialize)]
pub struct YoutubeSearchHit {
    pub id: String,
    pub title: Option<String>,
    pub channel: Option<String>,
    pub duration: Option<f64>,
    pub url: Option<String>,
    /// Structured search only (empty from `yt-dlp`): each credited artist, the album, square art.
    #[serde(default)]
    pub artists: Vec<String>,
    #[serde(default)]
    pub album: Option<String>,
    #[serde(default)]
    pub thumbnail: Option<String>,
    /// YouTube Music's classification: `MUSIC_VIDEO_TYPE_OMV` (official video), `_ATV` (audio
    /// track with still art), `_UGC` (uploads). Structured search only.
    #[serde(default)]
    pub video_type: Option<String>,
}

#[derive(Default)]
pub struct YoutubeSearchResults {
    pub songs: Vec<YoutubeSearchHit>,
    pub videos: Vec<YoutubeSearchHit>,
    pub playlists: Vec<YoutubeSearchHit>,
}

#[derive(Deserialize)]
struct FlatPlaylist {
    entries: Vec<Option<YoutubeSearchHit>>,
}

/// A public playlist read without signing in, for previewing a pasted link.
pub struct YoutubePublicPlaylist {
    pub title: Option<String>,
    pub owner: Option<String>,
    pub entries: Vec<YoutubeSearchHit>,
}

#[derive(Deserialize)]
struct FlatPlaylistInfo {
    title: Option<String>,
    channel: Option<String>,
    uploader: Option<String>,
    entries: Vec<Option<YoutubeSearchHit>>,
}

/// Longest public playlist a preview reads. Larger lists are cut, not rejected.
pub const PUBLIC_PLAYLIST_LIMIT: usize = 500;

fn plausible_playlist_id(id: &str) -> bool {
    (10..=64).contains(&id.len())
        && id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_')
}

#[derive(Clone)]
pub(crate) struct YoutubeStream {
    url: Url,
    pub(crate) size: u64,
    /// When YouTube stops serving this address (Unix seconds, from its `expire` parameter).
    expires: Option<u64>,
}

impl YoutubeStream {
    pub(crate) fn same_address(&self, other: &YoutubeStream) -> bool {
        self.url == other.url
    }

    /// Whether the address has at least `margin` left (unknown expiry counts as fresh).
    pub(crate) fn fresh_for(&self, margin: Duration) -> bool {
        self.expires.is_none_or(|expires| expires > unix_now() + margin.as_secs())
    }
}

impl YoutubeHttp {
    pub(crate) fn new() -> Result<Self, reqwest::Error> {
        Client::builder()
            .https_only(true)
            .redirect(reqwest::redirect::Policy::none())
            .connect_timeout(Duration::from_secs(8))
            .read_timeout(Duration::from_secs(20))
            .build()
            .map(|client| Self {
                client,
                search_slots: Arc::new(tokio::sync::Semaphore::new(2)),
                streams: Arc::default(),
                resolving: Arc::default(),
                artist_videos: Arc::default(),
            })
    }

    pub(crate) async fn search(
        &self,
        query: &str,
        filter: &str,
    ) -> io::Result<YoutubeSearchResults> {
        let _slot = self
            .search_slots
            .try_acquire()
            .map_err(|_| io::Error::other("YouTube Music 正在搜索，请稍后重试"))?;
        let search = |kind: &str, section| {
            let query = query.trim();
            let enabled = filter == "all" || kind == filter;
            async move {
                if !enabled {
                    return Ok(vec![]);
                }
                // Songs and videos: structured results first (artist, album, duration), yt-dlp as fallback.
                let music = match section {
                    "songs" => Some(MusicSection::Songs),
                    "videos" => Some(MusicSection::Videos),
                    _ => None,
                };
                if let Some(music) = music {
                    if let Some(hits) = self.music_search(query, music).await.filter(|hits| !hits.is_empty()) {
                        return Ok(hits);
                    }
                }
                self.search_section(query, section).await
            }
        };
        let (songs, videos, playlists) = tokio::try_join!(
            search("songs", "songs"),
            search("videos", "videos"),
            search("playlists", "playlists"),
        )?;
        Ok(YoutubeSearchResults {
            songs,
            videos,
            playlists,
        })
    }

    /// One request to YouTube Music's web client API; `None` when it fails or answers too much.
    async fn music_request(&self, url: &str, body: Vec<u8>) -> Option<Vec<u8>> {
        let response = self
            .client
            .post(url)
            .header("Content-Type", "application/json")
            .header("Origin", "https://music.youtube.com")
            .header("User-Agent", "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.0 Safari/605.1.15")
            .body(body)
            .timeout(Duration::from_secs(10))
            .send()
            .await
            .ok()?;
        if !response.status().is_success()
            || response.content_length().is_some_and(|length| length as usize > youtube_music::MAX_RESPONSE_BYTES)
        {
            return None;
        }
        response.bytes().await.ok().map(|bytes| bytes.to_vec())
    }

    async fn music_search(&self, query: &str, section: MusicSection) -> Option<Vec<YoutubeSearchHit>> {
        let body = self.music_request(youtube_music::SEARCH_URL, youtube_music::search_body(query, section)).await?;
        youtube_music::parse_search(&body)
    }

    /// The videos on the page of the artist credited on a song: the song's queue entry names the
    /// artist, the artist page links its "Videos" list. `None` if any step fails or is missing.
    async fn artist_videos(&self, video_id: &str) -> Option<Arc<Vec<YoutubeSearchHit>>> {
        let queue = self.music_request(youtube_music::NEXT_URL, youtube_music::next_body(video_id)).await?;
        let artist = youtube_music::parse_song_artist(&queue)?;
        if let Some(known) = self.artist_videos.lock().ok()?.get(&artist) {
            return Some(known.clone());
        }
        let page = self.music_request(youtube_music::BROWSE_URL, youtube_music::browse_body(&artist)).await?;
        let list = youtube_music::parse_artist_videos_list(&page)?;
        let videos = self.music_request(youtube_music::BROWSE_URL, youtube_music::browse_body(&list)).await?;
        let videos = Arc::new(youtube_music::parse_playlist(&videos)?);
        let mut cache = self.artist_videos.lock().ok()?;
        if cache.len() >= ARTIST_VIDEO_CACHE {
            cache.clear();
        }
        cache.insert(artist, videos.clone());
        Some(videos)
    }

    /// The official music video for a song. First among the videos of the song's own artist
    /// (decision D22), then by the stricter search match (decision D8): an OMV whose artist and
    /// title match. `Ok(None)` means YouTube Music answered and has none; an error means it could
    /// not be asked (the search is tried twice), so the answer must not be remembered as "no video".
    pub(crate) async fn official_video(&self, video_id: &str, title: &str, artist: &str) -> io::Result<Option<String>> {
        if youtube_id(video_id) {
            if let Some(found) = self.artist_videos(video_id).await.and_then(|videos| youtube_music::artist_video_match(&videos, title)) {
                return Ok(Some(found));
            }
        }
        let query = format!("{title} {artist}");
        let mut hits = self.music_search(&query, MusicSection::Videos).await;
        if hits.is_none() {
            tokio::time::sleep(Duration::from_millis(400)).await;
            hits = self.music_search(&query, MusicSection::Videos).await;
        }
        let hits = hits.ok_or_else(|| io::Error::other("暂时无法查找 MV"))?;
        Ok(youtube_music::official_video_match(&hits, title, artist))
    }

    async fn search_section(
        &self,
        query: &str,
        section: &str,
    ) -> io::Result<Vec<YoutubeSearchHit>> {
        let playlists = section == "playlists";
        let mut url = Url::parse(if playlists {
            "https://www.youtube.com/results"
        } else {
            "https://music.youtube.com/search"
        })
        .expect("known search origins");
        let query = query.chars().take(256).collect::<String>();
        url.query_pairs_mut().append_pair("q", &query);
        if playlists {
            // The flat Music playlist results omit titles. The public playlist filter returns them.
            url.query_pairs_mut().append_pair("sp", "EgIQAw%3D%3D");
        } else {
            url.set_fragment(Some(section));
        }
        let output = run_extractor(
            &[
                "--flat-playlist",
                "--playlist-end",
                "16",
                "--dump-single-json",
                "--",
                url.as_str(),
            ],
            Duration::from_secs(15),
            "YouTube Music 搜索暂不可用",
        )
        .await?;
        if output.len() > 1024 * 1024 {
            return Err(io::Error::other("YouTube Music 返回了过大的搜索结果"));
        }
        let playlist: FlatPlaylist = serde_json::from_slice(&output)
            .map_err(|_| io::Error::other("YouTube Music 返回了无效的搜索结果"))?;
        Ok(playlist.entries.into_iter().flatten().take(16).collect())
    }

    pub(crate) async fn public_playlist(&self, id: &str) -> io::Result<YoutubePublicPlaylist> {
        if !plausible_playlist_id(id) {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "YouTube 歌单 ID 无效"));
        }
        let _slot = self
            .search_slots
            .try_acquire()
            .map_err(|_| io::Error::other("YouTube 正在处理其他请求，请稍后重试"))?;
        let url = format!("https://www.youtube.com/playlist?list={id}");
        let limit = PUBLIC_PLAYLIST_LIMIT.to_string();
        let output = run_extractor(
            &[
                "--flat-playlist",
                "--playlist-end",
                &limit,
                "--dump-single-json",
                "--",
                &url,
            ],
            Duration::from_secs(30),
            "无法读取这个 YouTube 歌单，它可能不是公开歌单",
        )
        .await?;
        parse_public_playlist(&output)
    }

    /// A playable stream for the track: the cached address while it is fresh, else a new one.
    pub(crate) async fn resolve(&self, id: &str, mode: &str) -> io::Result<YoutubeStream> {
        self.resolve_with(id, mode, false).await
    }

    /// A new address even if one is cached (the cached one failed or expired mid-play).
    pub(crate) async fn refresh(&self, id: &str, mode: &str) -> io::Result<YoutubeStream> {
        self.resolve_with(id, mode, true).await
    }

    async fn resolve_with(&self, id: &str, mode: &str, fresh: bool) -> io::Result<YoutubeStream> {
        let format = match mode {
            "audio" => AUDIO_FORMATS,
            "video" => "best[ext=mp4][vcodec^=avc1][protocol=https]",
            _ => return Err(io::Error::new(io::ErrorKind::InvalidInput, "媒体模式无效")),
        };
        let key = format!("{id}/{mode}");
        let lock = Arc::clone(
            self.resolving.lock().map_err(|_| io::Error::other("YouTube 解析状态不可用"))?
                .entry(key.clone()).or_default(),
        );
        let _turn = lock.lock().await;
        if fresh {
            self.forget(&key);
        } else if let Some(stream) = self.cached(&key) {
            return Ok(stream);
        }
        // One retry: a first extraction after a cold start or a network blip often fails once.
        let stream = match self.extract_and_probe(id, format).await {
            Ok(stream) => stream,
            // Gone for good: asking again only makes the failure take twice as long.
            Err(error) if error.to_string() == VIDEO_GONE => return Err(error),
            Err(_) => {
                tokio::time::sleep(Duration::from_millis(400)).await;
                self.extract_and_probe(id, format).await?
            }
        };
        self.remember(key, stream.clone());
        Ok(stream)
    }

    async fn extract_and_probe(&self, id: &str, format: &str) -> io::Result<YoutubeStream> {
        let Extracted { urls, available_at } = self.extract(id, format).await?;
        self.probe(urls.into_iter().next().unwrap(), available_at).await
    }

    /// Whether playing "id/mode" now would reuse a resolved address (no yt-dlp run).
    pub(crate) fn is_resolved(&self, id: &str, mode: &str) -> bool {
        self.cached(&format!("{id}/{mode}")).is_some()
    }

    fn cached(&self, key: &str) -> Option<YoutubeStream> {
        let streams = self.streams.lock().ok()?;
        streams.get(key).filter(|stream| stream.fresh_for(STREAM_REUSE_MARGIN)).cloned()
    }

    fn forget(&self, key: &str) {
        if let Ok(mut streams) = self.streams.lock() {
            streams.remove(key);
        }
    }

    fn remember(&self, key: String, stream: YoutubeStream) {
        let Ok(mut streams) = self.streams.lock() else { return };
        streams.retain(|_, stream| stream.fresh_for(STREAM_REUSE_MARGIN));
        while streams.len() >= STREAM_CACHE_LIMIT {
            let Some(oldest) = streams.iter()
                .min_by_key(|(_, stream)| stream.expires.unwrap_or(u64::MAX))
                .map(|(key, _)| key.clone()) else { break };
            streams.remove(&oldest);
        }
        streams.insert(key, stream);
    }

    #[cfg(any(target_os = "macos", target_os = "windows", target_os = "ios"))]
    pub(crate) async fn resolve_video(
        &self,
        id: &str,
    ) -> io::Result<(YoutubeStream, Option<YoutubeStream>)> {
        let Extracted { urls, available_at } = self
            .extract(
                id,
                concat!(
                    "bestvideo[ext=mp4][vcodec^=avc1][protocol=https]+bestaudio[ext=m4a][protocol=https]",
                    "/best[ext=mp4][vcodec^=avc1][protocol=https]"
                ),
            )
            .await?;
        let mut urls = urls.into_iter();
        let video = urls.next().unwrap();
        match urls.next() {
            Some(audio) => {
                let (video, audio) = tokio::try_join!(self.probe(video, available_at), self.probe(audio, available_at))?;
                Ok((video, Some(audio)))
            }
            None => Ok((self.probe(video, available_at).await?, None)),
        }
    }

    async fn extract(&self, id: &str, format: &str) -> io::Result<Extracted> {
        if !youtube_id(id) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "YouTube 视频 ID 无效",
            ));
        }
        let watch = format!("https://www.youtube.com/watch?v={id}");
        let output = run_extractor(
            &[
                "--no-playlist",
                "--format",
                format,
                "--print",
                "%(.{url,available_at})j",
                "--print",
                "%(requested_formats.:.{url,available_at})j",
                "--",
                &watch,
            ],
            Duration::from_secs(35),
            "YouTube 暂未提供可在播放器内使用的媒体格式",
        )
        .await?;
        parse_extracted(&output).ok_or_else(|| io::Error::other("YouTube 媒体地址无效"))
    }

    async fn probe(&self, url: Url, available_at: Option<u64>) -> io::Result<YoutubeStream> {
        // New addresses answer 403 until they open (see `PROBE_LEAD`). Wait it out.
        let started = tokio::time::Instant::now();
        let (delay, give_up) = probe_window(available_at, unix_now());
        tokio::time::sleep(delay).await;
        let probe = loop {
            match self.request(&url, 0, 0).await {
                Ok(probe) => break probe,
                Err(error) if started.elapsed() < give_up && error.to_string().contains("HTTP 403") => {
                    tokio::time::sleep(PROBE_INTERVAL).await;
                }
                Err(error) => return Err(error),
            }
        };
        let size = probe
            .headers()
            .get(CONTENT_RANGE)
            .and_then(|header| header.to_str().ok())
            .and_then(|header| header.strip_prefix("bytes 0-0/"))
            .and_then(|total| total.parse::<u64>().ok())
            .filter(|size| *size > 0)
            .ok_or_else(|| io::Error::other("YouTube 媒体未提供可寻址长度"))?;
        let expires = url.query_pairs()
            .find(|(name, _)| name == "expire")
            .and_then(|(_, value)| value.parse::<u64>().ok());
        Ok(YoutubeStream { url, size, expires })
    }

    pub(crate) async fn get(
        &self,
        stream: &YoutubeStream,
        start: u64,
        end: u64,
    ) -> io::Result<Response> {
        let response = self.request(&stream.url, start, end).await?;
        let expected = format!("bytes {start}-{end}/{}", stream.size);
        let length = response
            .headers()
            .get(CONTENT_LENGTH)
            .and_then(|value| value.to_str().ok())
            .and_then(|value| value.parse::<u64>().ok());
        if response
            .headers()
            .get(CONTENT_RANGE)
            .and_then(|value| value.to_str().ok())
            != Some(&expected)
            || length.is_some_and(|length| length != end - start + 1)
        {
            return Err(io::Error::other("YouTube 返回了不匹配的媒体范围"));
        }
        Ok(response)
    }

    async fn request(&self, url: &Url, start: u64, end: u64) -> io::Result<Response> {
        let response = self
            .client
            .get(url.clone())
            .header(ACCEPT_ENCODING, "identity")
            .header(RANGE, format!("bytes={start}-{end}"))
            .send()
            .await
            .map_err(|error| io::Error::other(error.without_url()))?;
        if response.status() != StatusCode::PARTIAL_CONTENT {
            return Err(io::Error::other(format!(
                "YouTube 媒体暂不可读（HTTP {}）",
                response.status().as_u16()
            )));
        }
        Ok(response)
    }
}

fn parse_public_playlist(output: &[u8]) -> io::Result<YoutubePublicPlaylist> {
    if output.len() > 8 * 1024 * 1024 {
        return Err(io::Error::other("YouTube 返回了过大的歌单"));
    }
    let info: FlatPlaylistInfo = serde_json::from_slice(output)
        .map_err(|_| io::Error::other("YouTube 返回了无效的歌单"))?;
    Ok(YoutubePublicPlaylist {
        title: info.title.filter(|title| !title.is_empty()),
        owner: info.channel.or(info.uploader).filter(|owner| !owner.is_empty()),
        entries: info
            .entries
            .into_iter()
            .flatten()
            .filter(|hit| youtube_id(&hit.id) && hit.title.as_deref().is_some_and(|t| !t.is_empty()))
            .take(PUBLIC_PLAYLIST_LIMIT)
            .collect(),
    })
}

async fn run_extractor(
    args: &[&str],
    timeout: Duration,
    failure: &'static str,
) -> io::Result<Vec<u8>> {
    if let Some(extractor) = EXTRACTOR.get() {
        let args = args.iter().map(|&arg| arg.to_owned()).collect();
        return tokio::time::timeout(timeout, tokio::task::spawn_blocking(move || extractor(args)))
            .await
            .map_err(|_| io::Error::new(io::ErrorKind::TimedOut, "YouTube 请求超时"))?
            .map_err(io::Error::other)?
            .map_err(|errors| io::Error::other(if video_gone(&errors) { VIDEO_GONE } else { failure }));
    }
    let mut command = Command::new(extractor());
    // Opened from Finder or the Start menu, the app's PATH may lack the package manager's folder,
    // and yt-dlp would not find deno.
    command
        .env("PATH", tool_path())
        .args([
            "--ignore-config",
            "--no-plugin-dirs",
            "--no-cache-dir",
            "--no-progress",
            "--socket-timeout",
            "10",
            "--retries",
            "1",
        ])
        .args(args)
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    // A console tool started from a windowed app would otherwise flash a console window.
    #[cfg(windows)]
    command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    let output = tokio::time::timeout(timeout, command.output())
    .await
    .map_err(|_| io::Error::new(io::ErrorKind::TimedOut, "YouTube 请求超时"))?
    .map_err(|error| {
        if error.kind() == io::ErrorKind::NotFound {
            io::Error::new(error.kind(), MISSING_EXTRACTOR)
        } else {
            error
        }
    })?;
    if !output.status.success() {
        let reason = if video_gone(&output.stderr) { VIDEO_GONE } else { failure };
        return Err(io::Error::other(reason));
    }
    Ok(output.stdout)
}

/// Whether yt-dlp failed because the video itself is gone or blocked here, as opposed to a
/// network problem or a missing format.
fn video_gone(stderr: &[u8]) -> bool {
    const SIGNS: &[&str] = &[
        "Video unavailable",
        "This video is not available",
        "This video is unavailable",
        "This video is private",
        "Private video",
        "This video has been removed",
        "available in your country",
    ];
    let text = String::from_utf8_lossy(stderr);
    SIGNS.iter().any(|sign| text.contains(sign))
}

/// Where package managers put command-line tools that an app opened from Finder (macOS: Homebrew,
/// Apple silicon then Intel) or from the Start menu before the next sign-in (Windows: winget,
/// Scoop, the Deno installer, Chocolatey) may not have on its PATH.
#[cfg(target_os = "macos")]
fn tool_dirs() -> Vec<PathBuf> {
    ["/opt/homebrew/bin", "/usr/local/bin"].map(PathBuf::from).to_vec()
}
#[cfg(target_os = "windows")]
fn tool_dirs() -> Vec<PathBuf> {
    let env = |name: &str| std::env::var_os(name).filter(|value| !value.is_empty()).map(PathBuf::from);
    let mut dirs = Vec::new();
    if let Some(local) = env("LOCALAPPDATA") {
        dirs.push(local.join("Microsoft").join("WinGet").join("Links"));
    }
    if let Some(home) = env("USERPROFILE") {
        dirs.push(home.join("scoop").join("shims"));
        dirs.push(home.join(".deno").join("bin"));
    }
    if let Some(data) = env("ProgramData") {
        dirs.push(data.join("chocolatey").join("bin"));
    }
    dirs
}
#[cfg(not(any(target_os = "macos", target_os = "windows")))]
fn tool_dirs() -> Vec<PathBuf> {
    Vec::new()
}

/// How to install the tools, for the message shown when yt-dlp is missing.
#[cfg(target_os = "windows")]
const MISSING_EXTRACTOR: &str = "未找到 yt-dlp，请先安装：winget install yt-dlp.yt-dlp DenoLand.Deno";
#[cfg(not(target_os = "windows"))]
const MISSING_EXTRACTOR: &str = "未找到 yt-dlp，请先安装：brew install yt-dlp deno";

/// The app's PATH with those folders added, for yt-dlp and the runtimes it looks up.
fn tool_path() -> std::ffi::OsString {
    let extra = tool_dirs();
    let mut dirs = extra.clone();
    if let Some(path) = std::env::var_os("PATH") {
        dirs.extend(std::env::split_paths(&path).filter(|dir| !extra.iter().any(|tool| dir == tool)));
    }
    std::env::join_paths(dirs).unwrap_or_default()
}

/// The first executable called `name` in those folders or on PATH.
fn find_tool(name: &str) -> Option<PathBuf> {
    let file = if cfg!(windows) { format!("{name}.exe") } else { name.to_owned() };
    std::env::split_paths(&tool_path())
        .map(|dir| dir.join(&file))
        .find(|path| path.is_file())
}

fn extractor() -> PathBuf {
    if let Some(path) = std::env::var_os("NASTI_YT_DLP").filter(|path| !path.is_empty()) {
        return path.into();
    }
    find_tool("yt-dlp").unwrap_or_else(|| "yt-dlp".into())
}

/// Whether the tools YouTube playback needs are installed (see `MediaToolsStatus`).
pub fn media_tools() -> crate::models::MediaToolsStatus {
    crate::models::MediaToolsStatus {
        yt_dlp: std::env::var_os("NASTI_YT_DLP").is_some_and(|path| Path::new(&path).is_file())
            || find_tool("yt-dlp").is_some(),
        deno: find_tool("deno").is_some(),
    }
}

fn allowed_cdn(url: &Url) -> bool {
    url.scheme() == "https"
        && url.port().is_none()
        && url.username().is_empty()
        && url.password().is_none()
        && url.fragment().is_none()
        && url.path() == "/videoplayback"
        && url
            .host_str()
            .is_some_and(|host| host == "googlevideo.com" || host.ends_with(".googlevideo.com"))
}

pub fn youtube_id(id: &str) -> bool {
    id.len() == 11
        && id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
}

/// Vault directories must remain unique on case-insensitive volumes.
pub fn youtube_vault_key(id: &str) -> Option<String> {
    youtube_id(id).then(|| {
        use std::fmt::Write;
        let mut key = String::from("yt-");
        for byte in id.bytes() {
            write!(&mut key, "{byte:02x}").expect("writing to String");
        }
        key
    })
}

pub fn youtube_id_from_vault_key(key: &str) -> Option<String> {
    let bytes = key.strip_prefix("yt-")?;
    if bytes.len() != 22 || !bytes.is_ascii() {
        return None;
    }
    let id: String = (0..22)
        .step_by(2)
        .map(|index| {
            u8::from_str_radix(&bytes[index..index + 2], 16)
                .ok()
                .map(char::from)
        })
        .collect::<Option<_>>()?;
    youtube_id(&id).then_some(id)
}

#[cfg(test)]
mod tests {
    #[test]
    fn tells_a_removed_video_from_other_failures() {
        use super::video_gone;
        assert!(video_gone(b"ERROR: [youtube] ebTXl2QOzOc: Video unavailable. This video is not available"));
        assert!(video_gone(b"ERROR: [youtube] x: Private video. Sign in if you've been granted access"));
        assert!(video_gone(b"ERROR: [youtube] x: The uploader has not made this video available in your country"));
        assert!(!video_gone(b"ERROR: [youtube] x: Requested format is not available"));
        assert!(!video_gone(b"ERROR: Unable to download webpage: timed out"));
    }

    use super::*;

    fn stream(expires: Option<u64>) -> YoutubeStream {
        YoutubeStream { url: Url::parse("https://rr1---sn-x.googlevideo.com/videoplayback").unwrap(), size: 10, expires }
    }

    #[test]
    #[cfg(target_os = "macos")]
    fn tools_are_found_in_homebrew_even_without_it_on_path() {
        let path = tool_path();
        let dirs: Vec<PathBuf> = std::env::split_paths(&path).collect();
        assert_eq!(dirs[0], Path::new("/opt/homebrew/bin"));
        assert_eq!(dirs[1], Path::new("/usr/local/bin"));
        for tool in tool_dirs() {
            assert_eq!(dirs.iter().filter(|dir| **dir == tool).count(), 1, "{} listed once", tool.display());
        }
    }

    const CDN: &str = "https://rr1---sn-x.googlevideo.com/videoplayback";

    #[test]
    fn reads_a_single_address_and_when_it_opens() {
        let read = |at: &str| parse_extracted(format!("{{\"url\": \"{CDN}?itag=140\"{at}}}\n[]\n").as_bytes()).unwrap();
        let known = read(", \"available_at\": 1797393176");
        assert_eq!(known.urls.len(), 1);
        assert_eq!(known.available_at, Some(1797393176));
        assert_eq!(read(", \"available_at\": 1797393176.5").available_at, Some(1797393177));
        assert_eq!(read(", \"available_at\": null").available_at, None);
        assert_eq!(read("").available_at, None);
    }

    #[test]
    fn separate_video_and_audio_open_with_the_later_of_the_two() {
        let output = format!(
            "{{}}\n[{{\"url\": \"{CDN}?itag=137\", \"available_at\": 100}}, {{\"url\": \"{CDN}?itag=140\", \"available_at\": 114}}]\n"
        );
        let pair = parse_extracted(output.as_bytes()).unwrap();
        let queries: Vec<_> = pair.urls.iter().map(|url| url.query().unwrap()).collect();
        assert_eq!(queries, ["itag=137", "itag=140"], "video first");
        assert_eq!(pair.available_at, Some(114));
    }

    #[test]
    fn rejects_extractor_output_without_usable_addresses() {
        for output in ["", "NA\n", "{}\n", "{}\n[]\n", "{}\n[{\"available_at\": 5}]\n",
            "{\"url\": \"https://example.com/videoplayback\"}\n[]\n"] {
            assert!(parse_extracted(output.as_bytes()).is_none(), "{output:?}");
        }
    }

    #[test]
    fn a_closed_address_is_waited_for_until_shortly_after_it_should_open() {
        let window = |available_at| {
            let (delay, give_up) = probe_window(available_at, 1000);
            (delay.as_secs(), give_up.as_secs())
        };
        assert_eq!(window(None), (0, 10), "unknown: probe at once");
        assert_eq!(window(Some(990)), (0, 10), "already open");
        assert_eq!(window(Some(1005)), (0, 10), "ordinary video: no added delay");
        assert_eq!(window(Some(1015)), (10, 19), "behind an ad");
        assert_eq!(window(Some(u64::MAX)), (31, 40), "never longer than the limit");
    }

    /// Live check against YouTube: `cargo test -p nasti-media -- --ignored --nocapture resolves_live`.
    #[tokio::test]
    #[ignore]
    async fn resolves_live_and_reuses_the_cached_stream() {
        let http = YoutubeHttp::new().unwrap();
        let started = std::time::Instant::now();
        let first = http.resolve("6peMtOYQyNQ", "audio").await.expect("first resolve");
        let cold = started.elapsed();
        let again = std::time::Instant::now();
        let second = http.resolve("6peMtOYQyNQ", "audio").await.expect("cached resolve");
        let warm = again.elapsed();
        println!("cold {cold:?}, cached {warm:?}, size {}", first.size);
        assert!(first.same_address(&second));
        assert!(warm < Duration::from_millis(50));
        let response = http.get(&first, 0, 65_535).await.expect("first range");
        assert_eq!(response.bytes().await.unwrap().len(), 65_536);
    }

    #[test]
    fn cached_streams_are_reused_only_while_well_before_expiry() {
        let now = unix_now();
        assert!(stream(None).fresh_for(STREAM_REUSE_MARGIN));
        assert!(stream(Some(now + 3600)).fresh_for(STREAM_REUSE_MARGIN));
        assert!(!stream(Some(now + 300)).fresh_for(STREAM_REUSE_MARGIN));
        assert!(stream(Some(now + 300)).fresh_for(Duration::from_secs(60)));
        assert!(!stream(Some(now.saturating_sub(5))).fresh_for(Duration::ZERO));
    }

    #[test]
    fn the_cache_keeps_the_newest_streams_within_its_limit() {
        let http = YoutubeHttp::new().unwrap();
        let now = unix_now();
        for index in 0..STREAM_CACHE_LIMIT as u64 + 5 {
            http.remember(format!("id{index}/audio"), stream(Some(now + 3600 + index)));
        }
        let streams = http.streams.lock().unwrap();
        assert_eq!(streams.len(), STREAM_CACHE_LIMIT);
        assert!(!streams.contains_key("id0/audio"), "the soonest-expiring entries go first");
        drop(streams);
        assert!(http.cached(&format!("id{}/audio", STREAM_CACHE_LIMIT + 4)).is_some());
        http.forget(&format!("id{}/audio", STREAM_CACHE_LIMIT + 4));
        assert!(http.cached(&format!("id{}/audio", STREAM_CACHE_LIMIT + 4)).is_none());
    }

    #[test]
    fn public_playlist_keeps_valid_entries_and_falls_back_to_uploader() {
        let json = br#"{
            "title": "Debussy Piano",
            "channel": null,
            "uploader": "Public Domain Classics",
            "entries": [
                {"id": "dQw4w9WgXcQ", "title": "Clair de Lune", "channel": "Pianist", "duration": 301.4},
                {"id": "not a video id", "title": "Broken"},
                {"id": "a1b2c3d4e5F", "title": ""},
                null,
                {"id": "Zz-_0123456", "title": "Arabesque No. 1"}
            ]
        }"#;
        let list = parse_public_playlist(json).unwrap();
        assert_eq!(list.title.as_deref(), Some("Debussy Piano"));
        assert_eq!(list.owner.as_deref(), Some("Public Domain Classics"));
        let ids: Vec<_> = list.entries.iter().map(|hit| hit.id.as_str()).collect();
        assert_eq!(ids, ["dQw4w9WgXcQ", "Zz-_0123456"]);
    }

    #[test]
    fn public_playlist_rejects_malformed_output_and_bad_ids() {
        assert!(parse_public_playlist(b"<html>").is_err());
        assert!(plausible_playlist_id("PLabcdefghij_-12"));
        assert!(!plausible_playlist_id("PL short"));
        assert!(!plausible_playlist_id("PL;rm -rf /;xxxxxxxx"));
    }

    #[test]
    fn unique_keys_preserve_case_and_underscore() {
        let first = youtube_vault_key("AbcDef_h-j0").unwrap();
        let second = youtube_vault_key("abcDef_h-j0").unwrap();
        assert_ne!(first, second);
        assert_eq!(
            youtube_id_from_vault_key(&first).as_deref(),
            Some("AbcDef_h-j0")
        );
        assert!(youtube_vault_key("../bad-url!").is_none());
    }

    #[test]
    fn only_accepts_media_urls_from_the_youtube_cdn() {
        let allowed = |value| allowed_cdn(&Url::parse(value).unwrap());
        assert!(allowed(
            "https://r1.googlevideo.com/videoplayback?id=example"
        ));
        assert!(!allowed(
            "https://googlevideo.com.example.net/videoplayback"
        ));
        assert!(!allowed("https://user@googlevideo.com/videoplayback"));
        assert!(!allowed("https://googlevideo.com:1024/videoplayback"));
    }
}
