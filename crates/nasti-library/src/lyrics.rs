//! Online lyrics for YouTube tracks (decisions D7, D13): LRCLIB first, then YouTube Music (matched
//! by video ID), then NetEase Cloud Music (matched by searching title and artist).
//!
//! Only the track title, artist, album and duration (and, for YouTube Music, the video ID) leave
//! the machine, to match lyrics. Synced lyrics win over plain text from any source:
//! LRCLIB (<https://lrclib.net>) serves time-synced LRC; NetEase Cloud Music serves LRC for a
//! wide catalogue of Chinese, Japanese and game music; YouTube Music serves timed lyrics to its
//! Android client and plain text to the web client.

use crate::models::{LyricLine, LyricsLookup, LyricsResult, LyricsSource};
use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::sync::Mutex;

const LRCLIB: &str = "https://lrclib.net/api";
const NETEASE: &str = "https://music.163.com/api";
const MUSIC_API: &str = "https://music.youtube.com/youtubei/v1";
const MUSIC_CLIENT_VERSION: &str = "1.20241127.01.00";
/// YouTube Music's Android client: the one its timed (line-synced) lyrics are served to.
const ANDROID_CLIENT_VERSION: &str = "7.27.52";
const ANDROID_AGENT: &str = "com.google.android.apps.youtube.music/7.27.52 (Linux; U; Android 14) gzip";
const BROWSER_AGENT: &str = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.0 Safari/605.1.15";
/// LRCLIB asks clients to identify the application; this names the app, not the user.
const APP_AGENT: &str = "Nasti/0.2 (desktop music player)";
const CACHE_ENTRIES: usize = 256;
/// A search hit counts as the same recording when its length is within this many seconds.
const DURATION_TOLERANCE: f64 = 4.0;
/// The last synced line has no following timestamp; hold it this long (or until the track ends).
const LAST_LINE_MS: u64 = 6_000;
/// A NetEase search hit counts as the same song when its title is at least this similar…
const TITLE_SIMILARITY: f64 = 0.7;
/// …or at least this similar with the same length (traditional vs simplified Chinese titles).
const TITLE_SIMILARITY_SAME_LENGTH: f64 = 0.5;
/// Saved lyrics are trusted this long; a "no lyrics" answer only briefly, sources fill in.
const SAVED_FOUND_DAYS: u64 = 90;
const SAVED_EMPTY_DAYS: u64 = 3;
/// Most lyrics kept on disk; the least recently saved go first.
const SAVED_LIMIT: usize = 4000;
/// Bumped when saved results should no longer be trusted (e.g. a new field is filled in).
const SAVED_FORMAT: u32 = 1;
/// A translation from another source's lyrics is used only when the line texts agree this well…
const TRANSLATION_TEXT_SIMILARITY: f64 = 0.6;
/// …within this much time, for at least this share of the lines.
const TRANSLATION_WINDOW_MS: u64 = 2_500;
const TRANSLATION_MIN_SHARE: f64 = 0.4;

#[derive(Debug, thiserror::Error)]
pub enum LyricsError {
    #[error("歌词服务暂时无法连接")]
    Network,
}

pub struct LyricsService {
    http: Client,
    cache: Mutex<(HashMap<String, LyricsResult>, VecDeque<String>)>,
    /// Lyrics saved between runs (`with_saved_lyrics`).
    saved: Option<PathBuf>,
}

impl LyricsService {
    pub fn new() -> Result<Self, reqwest::Error> {
        Ok(Self {
            http: Client::builder()
                .https_only(true)
                .connect_timeout(Duration::from_secs(6))
                .timeout(Duration::from_secs(12))
                .build()?,
            cache: Mutex::new((HashMap::new(), VecDeque::new())),
            saved: None,
        })
    }

    /// Keep lyrics in `dir` between runs, so a track opens at once and offline. Old and surplus
    /// entries are cleared here.
    pub fn with_saved_lyrics(mut self, dir: PathBuf) -> Self {
        if std::fs::create_dir_all(&dir).is_ok() {
            prune_saved(&dir);
            self.saved = Some(dir);
        }
        self
    }

    /// Lyrics for one track. `Ok` with `source: None` means no source has them;
    /// `Err` means a source could not be reached and nothing was found (worth a retry).
    pub async fn lookup(&self, query: &LyricsLookup) -> Result<LyricsResult, LyricsError> {
        if !query.refresh {
            if let Some(hit) = self.cache.lock().await.0.get(&query.video_id) {
                return Ok(hit.clone());
            }
            if let Some(saved) = self.load_saved(&query.video_id).await {
                self.remember(&query.video_id, saved.clone()).await;
                return Ok(saved);
            }
        }
        let mut unreachable = false;
        let mut result = match self.lrclib(query).await {
            Ok(found) => found,
            Err(()) => {
                unreachable = true;
                None
            }
        };
        // Anything short of synced lyrics (or a known instrumental) is worth asking the next
        // source: its synced lyrics beat plain text; its plain text fills a gap.
        if wants_more(&result) {
            match self.youtube_music(&query.video_id).await {
                Ok(found) => result = better(result, found),
                Err(()) => unreachable = true,
            }
        }
        // NetEase's page, once fetched: its lyrics fill a gap, its translations go under any
        // source's synced lines.
        let mut netease: Option<Option<Value>> = None;
        if wants_more(&result) {
            match self.netease_page(query).await {
                Ok(page) => {
                    let found = page.as_ref().and_then(|page| netease_lyrics(page, query.duration_sec));
                    result = better(result, found);
                    netease = Some(page);
                }
                Err(()) => unreachable = true,
            }
        }
        if let Some(found) = result.as_mut().filter(|found| needs_translation(found)) {
            let page = match netease {
                Some(page) => page,
                None => self.netease_page(query).await.ok().flatten(),
            };
            if let Some(page) = page {
                translate_from_netease(found, &page, query.duration_sec);
            }
        }
        let result = match result {
            Some(found) => found,
            None if unreachable => return Err(LyricsError::Network),
            None => empty(),
        };
        self.remember(&query.video_id, result.clone()).await;
        self.save(&query.video_id, &result).await;
        Ok(result)
    }

    async fn remember(&self, video_id: &str, result: LyricsResult) {
        let mut cache = self.cache.lock().await;
        if cache.0.insert(video_id.to_owned(), result).is_none() {
            cache.1.push_back(video_id.to_owned());
            if cache.1.len() > CACHE_ENTRIES {
                let evicted = cache.1.pop_front().expect("over capacity");
                cache.0.remove(&evicted);
            }
        }
    }

    async fn load_saved(&self, video_id: &str) -> Option<LyricsResult> {
        let path = saved_path(self.saved.as_ref()?, video_id)?;
        let bytes = tokio::fs::read(&path).await.ok()?;
        let saved: SavedLyrics = serde_json::from_slice(&bytes).ok()?;
        let found = !saved.result.lines.is_empty() || saved.result.instrumental;
        let days = if found { SAVED_FOUND_DAYS } else { SAVED_EMPTY_DAYS };
        (saved.format == SAVED_FORMAT && now_secs().saturating_sub(saved.saved_at) < days * 86_400)
            .then_some(saved.result)
    }

    async fn save(&self, video_id: &str, result: &LyricsResult) {
        let Some(path) = self.saved.as_ref().and_then(|dir| saved_path(dir, video_id)) else { return };
        let saved = SavedLyrics { format: SAVED_FORMAT, saved_at: now_secs(), result: result.clone() };
        let Ok(bytes) = serde_json::to_vec(&saved) else { return };
        // Write beside, then rename: a crash never leaves half a file.
        let partial = path.with_extension("json.part");
        if tokio::fs::write(&partial, bytes).await.is_ok() && tokio::fs::rename(&partial, &path).await.is_err() {
            let _ = tokio::fs::remove_file(&partial).await;
        }
    }

    async fn lrclib(&self, query: &LyricsLookup) -> Result<Option<LyricsResult>, ()> {
        let title = clean_title(&query.title);
        let artist = clean_artist(&query.artist);
        if title.is_empty() {
            return Ok(None);
        }
        let mut exact = vec![("track_name", title.clone()), ("artist_name", artist.clone())];
        if let Some(album) = query.album.as_deref().filter(|album| !album.is_empty()) {
            exact.push(("album_name", album.to_owned()));
        }
        if query.duration_sec > 0 {
            exact.push(("duration", query.duration_sec.to_string()));
        }
        let response = self.lrclib_get("get", &exact).await?;
        if let Some(entry) = response.and_then(|body| serde_json::from_slice::<LrclibEntry>(&body).ok()) {
            if let Some(found) = entry.into_result(query.duration_sec) {
                return Ok(Some(found));
            }
        }
        let search = [("track_name", title), ("artist_name", artist)];
        let Some(body) = self.lrclib_get("search", &search).await? else { return Ok(None) };
        let entries: Vec<LrclibEntry> = serde_json::from_slice(&body).unwrap_or_default();
        Ok(best_entry(entries, query.duration_sec).and_then(|entry| entry.into_result(query.duration_sec)))
    }

    /// `Ok(None)` for 404; `Err` when LRCLIB could not be reached (after one retry).
    async fn lrclib_get(&self, path: &str, query: &[(&str, String)]) -> Result<Option<Vec<u8>>, ()> {
        match self.lrclib_get_once(path, query).await {
            Err(()) => {
                tokio::time::sleep(Duration::from_millis(300)).await;
                self.lrclib_get_once(path, query).await
            }
            done => done,
        }
    }

    async fn lrclib_get_once(&self, path: &str, query: &[(&str, String)]) -> Result<Option<Vec<u8>>, ()> {
        let response = self
            .http
            .get(format!("{LRCLIB}/{path}"))
            .header("User-Agent", APP_AGENT)
            .query(query)
            .send()
            .await
            .map_err(|_| ())?;
        if response.status() == reqwest::StatusCode::NOT_FOUND {
            return Ok(None);
        }
        if !response.status().is_success() {
            return Err(());
        }
        Ok(Some(response.bytes().await.map_err(|_| ())?.to_vec()))
    }

    /// The lyrics page (LRC and translation) of the closest-named NetEase song, if any.
    async fn netease_page(&self, query: &LyricsLookup) -> Result<Option<Value>, ()> {
        let artist = clean_artist(&query.artist);
        // Full title with the artist first; YouTube's artist names (e.g. "… Records") often differ
        // from NetEase's, so the title alone next, then the short title of a long upload name.
        let mut searches: Vec<(String, String)> = Vec::new();
        for title in netease_titles(&query.title) {
            if !artist.is_empty() {
                searches.push((format!("{title} {artist}"), title.clone()));
            }
            searches.push((title.clone(), title));
        }
        let mut chosen = None;
        for (terms, title) in searches {
            let search: Value = self
                .netease_get("search/get", &[("s", terms), ("type", "1".into()), ("limit", "10".into())])
                .await?;
            let songs: Vec<NeteaseSong> = search
                .pointer("/result/songs")
                .cloned()
                .and_then(|songs| serde_json::from_value(songs).ok())
                .unwrap_or_default();
            if let Some(song) = best_netease_song(&songs, &title, &artist, query.duration_sec) {
                chosen = Some(song.id);
                break;
            }
        }
        let Some(id) = chosen else { return Ok(None) };
        let lyric: Value = self
            .netease_get("song/lyric", &[("id", id.to_string()), ("lv", "1".into()), ("tv", "-1".into())])
            .await?;
        Ok(Some(lyric))
    }

    async fn netease_get(&self, path: &str, query: &[(&str, String)]) -> Result<Value, ()> {
        let response = self
            .http
            .get(format!("{NETEASE}/{path}"))
            .header("User-Agent", BROWSER_AGENT)
            .header("Referer", "https://music.163.com/")
            .query(query)
            .send()
            .await
            .map_err(|_| ())?;
        if !response.status().is_success() {
            return Err(());
        }
        response.json().await.map_err(|_| ())
    }

    async fn youtube_music(&self, video_id: &str) -> Result<Option<LyricsResult>, ()> {
        let next = self.music("next", serde_json::json!({ "videoId": video_id }), MusicClient::Web).await?;
        let Some(browse_id) = lyrics_browse_id(&next) else { return Ok(None) };
        // Timed lyrics first (Android client); a failure there still leaves the plain text.
        if let Ok(page) = self.music("browse", serde_json::json!({ "browseId": &browse_id }), MusicClient::Android).await {
            if let Some(found) = timed_music_lyrics(&page) {
                return Ok(Some(found));
            }
        }
        let page = self.music("browse", serde_json::json!({ "browseId": browse_id }), MusicClient::Web).await?;
        Ok(music_lyrics(&page))
    }

    async fn music(&self, endpoint: &str, mut body: Value, client: MusicClient) -> Result<Value, ()> {
        let (context, agent) = match client {
            MusicClient::Web => (
                serde_json::json!({ "clientName": "WEB_REMIX", "clientVersion": MUSIC_CLIENT_VERSION, "hl": "en", "gl": "US" }),
                BROWSER_AGENT,
            ),
            MusicClient::Android => (
                serde_json::json!({ "clientName": "ANDROID_MUSIC", "clientVersion": ANDROID_CLIENT_VERSION, "androidSdkVersion": 34, "hl": "en", "gl": "US" }),
                ANDROID_AGENT,
            ),
        };
        body["context"] = serde_json::json!({ "client": context });
        let mut request = self
            .http
            .post(format!("{MUSIC_API}/{endpoint}?prettyPrint=false"))
            .header("User-Agent", agent);
        if matches!(client, MusicClient::Web) {
            request = request.header("Origin", "https://music.youtube.com");
        }
        let response = request
            .json(&body)
            .send()
            .await
            .map_err(|_| ())?;
        if !response.status().is_success() {
            return Err(());
        }
        response.json().await.map_err(|_| ())
    }
}

fn empty() -> LyricsResult {
    LyricsResult { source: None, synced: false, instrumental: false, attribution: None, lines: Vec::new() }
}

/// Short of synced lyrics or a known instrumental, another source may do better.
fn wants_more(result: &Option<LyricsResult>) -> bool {
    result.as_ref().is_none_or(|found| !found.synced && !found.instrumental)
}

/// Keep what we have unless the new answer is synced, or we had no lines at all.
fn better(current: Option<LyricsResult>, found: Option<LyricsResult>) -> Option<LyricsResult> {
    match found {
        Some(found) if found.synced || current.as_ref().is_none_or(|old| old.lines.is_empty()) => Some(found),
        _ => current,
    }
}

#[derive(Deserialize, Debug, Clone)]
struct NeteaseSong {
    id: u64,
    name: String,
    #[serde(default)]
    artists: Vec<NeteaseArtist>,
    /// Milliseconds.
    #[serde(default)]
    duration: u64,
}

#[derive(Deserialize, Debug, Clone)]
struct NeteaseArtist {
    name: String,
}

/// Versions that share a song's name but not its vocals or its length.
const NETEASE_VARIANTS: [&str; 8] = ["instrumental", "伴奏", "inst.", "off vocal", "tv size", "tv ver", "live", "karaoke"];

/// Titles to search NetEase with: the cleaned title, then, for long upload names such as
/// "ほめてよ、ほまれ - Praise me, Homare (feat. …)", the part before " - " without credits.
fn netease_titles(title: &str) -> Vec<String> {
    let full = clean_title(title);
    let mut short = full.split(" - ").next().unwrap_or(&full).to_owned();
    for marker in [" (feat", " (ft.", " feat.", " ft.", "（feat"] {
        if let Some(at) = short.to_lowercase().find(marker) {
            short.truncate(at);
        }
    }
    let short = short.trim().to_owned();
    let mut titles = Vec::new();
    if !full.is_empty() {
        titles.push(full.clone());
    }
    if !short.is_empty() && short != full {
        titles.push(short);
    }
    titles
}

fn best_netease_song<'a>(songs: &'a [NeteaseSong], title: &str, artist: &str, duration_sec: u32) -> Option<&'a NeteaseSong> {
    let wanted = title.to_lowercase();
    songs
        .iter()
        .filter(|song| {
            let name = song.name.to_lowercase();
            !NETEASE_VARIANTS.iter().any(|variant| name.contains(variant) && !wanted.contains(variant))
        })
        .filter_map(|song| {
            let same_length = match (duration_sec, song.duration) {
                (0, _) | (_, 0) => None,
                (want, have) => Some((have as f64 / 1000.0 - f64::from(want)).abs() <= DURATION_TOLERANCE),
            };
            if same_length == Some(false) {
                return None;
            }
            let mut score = similarity(&song.name, title);
            if !artist.is_empty() && song.artists.iter().any(|a| similarity(&a.name, artist) >= 0.8) {
                score += 0.2;
            }
            let needed = if same_length == Some(true) { TITLE_SIMILARITY_SAME_LENGTH } else { TITLE_SIMILARITY };
            (score >= needed).then_some((score, song))
        })
        // Search order breaks ties: NetEase ranks the most-played recording first.
        .fold(None, |best: Option<(f64, &NeteaseSong)>, (score, song)| match best {
            Some((top, _)) if top >= score => best,
            _ => Some((score, song)),
        })
        .map(|(_, song)| song)
}

/// Dice coefficient over characters, ignoring case, spaces, punctuation, hiragana/katakana and
/// traditional/simplified Chinese, so "夏日遠去之後" and "夏日远去之后" or "シルべ" and "シルベ" match.
fn similarity(a: &str, b: &str) -> f64 {
    let letters = |text: &str| -> Vec<char> {
        fast2s::convert(&text.to_lowercase())
            .chars()
            .filter(|c| c.is_alphanumeric())
            .map(|c| match c {
                'ぁ'..='ゖ' => char::from_u32(c as u32 + 0x60).unwrap_or(c),
                _ => c,
            })
            .collect()
    };
    let (a, b) = (letters(a), letters(b));
    if a.is_empty() || b.is_empty() {
        return 0.0;
    }
    let mut pool = b.clone();
    let mut shared = 0;
    for c in &a {
        if let Some(at) = pool.iter().position(|d| d == c) {
            pool.swap_remove(at);
            shared += 1;
        }
    }
    2.0 * f64::from(shared) / (a.len() + b.len()) as f64
}

fn netease_lyrics(page: &Value, duration_sec: u32) -> Option<LyricsResult> {
    let base = LyricsResult {
        source: Some(LyricsSource::Netease),
        attribution: Some("网易云音乐".into()),
        ..empty()
    };
    if page.get("pureMusic").and_then(Value::as_bool) == Some(true) {
        return Some(LyricsResult { instrumental: true, ..base });
    }
    let text = page.pointer("/lrc/lyric").and_then(Value::as_str).unwrap_or("");
    let mut synced = drop_credits(parse_lrc(text, duration_sec));
    attach_netease_translation(&mut synced, page, duration_sec);
    // Instrumentals without the flag carry one line: "纯音乐，请欣赏".
    if synced.len() == 1 && synced[0].text.contains("纯音乐") {
        return Some(LyricsResult { instrumental: true, ..base });
    }
    if !synced.is_empty() {
        return Some(LyricsResult { synced: true, lines: synced, ..base });
    }
    let plain = drop_credits(plain_lines(text));
    (!plain.is_empty()).then_some(LyricsResult { lines: plain, ..base })
}

/// NetEase opens its LRC with credit lines ("作词 : …", "Composer : …"); they are not lyrics.
fn drop_credits(lines: Vec<LyricLine>) -> Vec<LyricLine> {
    let credit = |text: &str| {
        let text = text.trim();
        text.find([':', '：']).is_some_and(|at| {
            let label = text[..at].trim();
            !label.is_empty() && label.chars().count() <= 12 && text[at..].chars().count() > 1
                && (text.contains(" : ") || text.contains('：') || label.chars().all(|c| !c.is_ascii()))
        })
    };
    let lead = lines.iter().take_while(|line| credit(&line.text)).count();
    lines.into_iter().skip(lead).collect()
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct LrclibEntry {
    #[serde(default)]
    instrumental: bool,
    duration: Option<f64>,
    plain_lyrics: Option<String>,
    synced_lyrics: Option<String>,
}

impl LrclibEntry {
    fn into_result(self, duration_sec: u32) -> Option<LyricsResult> {
        let base = LyricsResult { source: Some(LyricsSource::Lrclib), attribution: Some("LRCLIB".into()), ..empty() };
        if let Some(lines) = self.synced_lyrics.as_deref().map(|lrc| parse_lrc(lrc, duration_sec)).filter(|l| !l.is_empty()) {
            return Some(LyricsResult { synced: true, lines, ..base });
        }
        if let Some(lines) = self.plain_lyrics.as_deref().map(plain_lines).filter(|l| !l.is_empty()) {
            return Some(LyricsResult { lines, ..base });
        }
        self.instrumental.then_some(LyricsResult { instrumental: true, ..base })
    }

    fn rank(&self) -> u8 {
        if self.synced_lyrics.as_deref().is_some_and(|s| !s.trim().is_empty()) { 3 }
        else if self.plain_lyrics.as_deref().is_some_and(|s| !s.trim().is_empty()) { 2 }
        else if self.instrumental { 1 } else { 0 }
    }
}

/// Among search hits of about the right length, prefer synced, then plain, then instrumental.
fn best_entry(entries: Vec<LrclibEntry>, duration_sec: u32) -> Option<LrclibEntry> {
    entries
        .into_iter()
        .filter(|entry| duration_sec == 0
            || entry.duration.is_some_and(|d| (d - f64::from(duration_sec)).abs() <= DURATION_TOLERANCE))
        .filter(|entry| entry.rank() > 0)
        .max_by_key(LrclibEntry::rank)
}

/// LRC → timed lines. Supports several timestamps per line and blank lines as end markers.
pub fn parse_lrc(lrc: &str, duration_sec: u32) -> Vec<LyricLine> {
    let mut stamped: Vec<(u64, String)> = Vec::new();
    for raw in lrc.lines() {
        let mut rest = raw.trim();
        let mut times = Vec::new();
        while let Some(tag) = rest.strip_prefix('[').and_then(|r| r.split_once(']')) {
            match timestamp(tag.0) {
                Some(ms) => times.push(ms),
                None if times.is_empty() => break, // metadata such as [ar:…]
                None => break,
            }
            rest = tag.1;
        }
        let text = rest.trim().to_owned();
        stamped.extend(times.into_iter().map(|ms| (ms, text.clone())));
    }
    stamped.sort_by_key(|(ms, _)| *ms);
    let track_end = u64::from(duration_sec) * 1000;
    let mut lines = Vec::new();
    for (index, (start, text)) in stamped.iter().enumerate() {
        if text.is_empty() {
            continue;
        }
        let end = stamped.get(index + 1).map(|(next, _)| *next)
            .unwrap_or_else(|| if track_end > *start { track_end.min(start + LAST_LINE_MS * 2) } else { start + LAST_LINE_MS });
        lines.push(line(*start, end.max(*start), text.clone()));
    }
    lines
}

/// "mm:ss", "mm:ss.xx" or "mm:ss.xxx" → milliseconds.
fn timestamp(tag: &str) -> Option<u64> {
    let (minutes, seconds) = tag.split_once(':')?;
    let minutes: u64 = minutes.trim().parse().ok()?;
    let (whole, fraction) = seconds.split_once('.').unwrap_or((seconds, ""));
    let whole: u64 = whole.trim().parse().ok()?;
    if whole >= 60 || !fraction.bytes().all(|b| b.is_ascii_digit()) || fraction.len() > 3 {
        return None;
    }
    let fraction_ms = if fraction.is_empty() { 0 } else { format!("{fraction:0<3}").parse::<u64>().ok()? };
    Some(minutes * 60_000 + whole * 1000 + fraction_ms)
}

/// Untimed text: one line per row, timings zero (the UI shows it as plain lyrics).
pub fn plain_lines(text: &str) -> Vec<LyricLine> {
    let rows: Vec<&str> = text.lines().map(str::trim_end).collect();
    let first = rows.iter().position(|row| !row.trim().is_empty()).unwrap_or(rows.len());
    let last = rows.iter().rposition(|row| !row.trim().is_empty()).map_or(first, |i| i + 1);
    rows[first..last].iter().map(|row| line(0, 0, row.trim().to_owned())).collect()
}

fn line(start_ms: u64, end_ms: u64, text: String) -> LyricLine {
    LyricLine { start_ms, end_ms, text, translation: None, words: None, is_background_vocal: None, duet_side: None }
}

/// NetEase's translation (`tlyric`) shares the original's timestamps: put each translated line
/// under the line that starts at the same moment.
fn attach_netease_translation(lines: &mut [LyricLine], page: &Value, duration_sec: u32) {
    let text = page.pointer("/tlyric/lyric").and_then(Value::as_str).unwrap_or("");
    let translated = drop_credits(parse_lrc(text, duration_sec));
    for line in lines.iter_mut().filter(|line| !line.text.is_empty()) {
        let found = translated
            .iter()
            .filter(|other| other.start_ms.abs_diff(line.start_ms) <= 300)
            .min_by_key(|other| other.start_ms.abs_diff(line.start_ms))
            .map(|other| other.text.trim())
            .filter(|text| !text.is_empty() && *text != "//" && *text != line.text.trim());
        if let Some(text) = found {
            line.translation = Some(text.to_owned());
        }
    }
}

/// Synced lyrics, not yet translated, mostly not in Chinese: NetEase may have a translation.
fn needs_translation(found: &LyricsResult) -> bool {
    let lines: Vec<&str> = found.lines.iter().map(|line| line.text.as_str()).filter(|text| !text.trim().is_empty()).collect();
    if !found.synced || lines.is_empty() || found.lines.iter().any(|line| line.translation.is_some()) {
        return false;
    }
    let chinese = lines
        .iter()
        .filter(|text| {
            text.chars().any(|c| ('\u{4e00}'..='\u{9fff}').contains(&c))
                && !text.chars().any(|c| ('\u{3040}'..='\u{30ff}').contains(&c) || c.is_ascii_alphabetic())
        })
        .count();
    (chinese as f64) < lines.len() as f64 * 0.7
}

/// Translations for another source's synced lyrics, from NetEase's version of the song: a line
/// gets the translation of the NetEase line near it in time whose text agrees with it. Used only
/// when enough lines agree, so a different song or version adds nothing.
fn translate_from_netease(found: &mut LyricsResult, page: &Value, duration_sec: u32) {
    let Some(netease) = netease_lyrics(page, duration_sec).filter(|netease| netease.synced) else { return };
    let translated: Vec<&LyricLine> = netease.lines.iter().filter(|line| line.translation.is_some()).collect();
    if translated.is_empty() {
        return;
    }
    let mut matches = Vec::new();
    let mut candidates = 0;
    for (index, line) in found.lines.iter().enumerate() {
        if line.text.trim().is_empty() {
            continue;
        }
        candidates += 1;
        let best = translated
            .iter()
            .filter(|other| other.start_ms.abs_diff(line.start_ms) <= TRANSLATION_WINDOW_MS)
            .map(|other| (similarity(&line.text, &other.text), *other))
            .filter(|(score, _)| *score >= TRANSLATION_TEXT_SIMILARITY)
            .max_by(|a, b| a.0.total_cmp(&b.0));
        if let Some((_, other)) = best {
            matches.push((index, other.translation.clone()));
        }
    }
    if matches.len() < 3 || (matches.len() as f64) < candidates as f64 * TRANSLATION_MIN_SHARE {
        return;
    }
    for (index, translation) in matches {
        found.lines[index].translation = translation;
    }
    found.attribution = Some(match found.attribution.take() {
        Some(source) => format!("{source} · 翻译：网易云音乐"),
        None => "翻译：网易云音乐".into(),
    });
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SavedLyrics {
    format: u32,
    saved_at: u64,
    result: LyricsResult,
}

fn now_secs() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |time| time.as_secs())
}

/// One file per video; IDs are checked so a name can never leave the folder.
fn saved_path(dir: &std::path::Path, video_id: &str) -> Option<PathBuf> {
    let valid = !video_id.is_empty()
        && video_id.len() <= 64
        && video_id.bytes().all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'));
    valid.then(|| dir.join(format!("{video_id}.json")))
}

/// Drop saved lyrics older than the longest trust period, and the oldest beyond the limit.
fn prune_saved(dir: &std::path::Path) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    let cutoff = SystemTime::now() - Duration::from_secs(SAVED_FOUND_DAYS * 86_400);
    let mut kept: Vec<(SystemTime, PathBuf)> = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        let modified = entry.metadata().and_then(|meta| meta.modified()).unwrap_or(UNIX_EPOCH);
        let stale_part = path.extension().is_some_and(|ext| ext == "part");
        if stale_part || modified < cutoff {
            let _ = std::fs::remove_file(&path);
        } else {
            kept.push((modified, path));
        }
    }
    if kept.len() > SAVED_LIMIT {
        kept.sort();
        for (_, path) in &kept[..kept.len() - SAVED_LIMIT] {
            let _ = std::fs::remove_file(path);
        }
    }
}

fn lyrics_browse_id(next: &Value) -> Option<String> {
    next.pointer("/contents/singleColumnMusicWatchNextResultsRenderer/tabbedRenderer/watchNextTabbedResultsRenderer/tabs")?
        .as_array()?
        .iter()
        .filter_map(|tab| tab.pointer("/tabRenderer/endpoint/browseEndpoint/browseId")?.as_str())
        .find(|id| id.starts_with("MPLY"))
        .map(str::to_owned)
}

#[derive(Clone, Copy)]
enum MusicClient {
    Web,
    Android,
}

/// YouTube Music's timed lyrics (Android client): one line per cue, with start and end times.
fn timed_music_lyrics(page: &Value) -> Option<LyricsResult> {
    let mut found = Vec::new();
    find(page, "timedLyricsData", &mut found);
    let lines: Vec<LyricLine> = found
        .into_iter()
        .next()?
        .as_array()?
        .iter()
        .filter_map(|line| {
            let text = line.get("lyricLine")?.as_str()?.trim().to_owned();
            let cue = line.get("cueRange")?;
            let time = |key: &str| cue.get(key)?.as_str()?.parse::<u64>().ok();
            let (start_ms, end_ms) = (time("startTimeMilliseconds")?, time("endTimeMilliseconds")?);
            (end_ms > start_ms).then_some(LyricLine {
                start_ms, end_ms, text,
                translation: None, words: None, is_background_vocal: None, duet_side: None,
            })
        })
        .collect();
    if lines.iter().all(|line| line.text.is_empty() || line.text == "♪") {
        return None;
    }
    let mut sources = Vec::new();
    find(page, "sourceMessage", &mut sources);
    let attribution = sources.first().and_then(|value| value.as_str()).map(str::to_owned);
    Some(LyricsResult {
        source: Some(LyricsSource::YoutubeMusic),
        synced: true,
        attribution: attribution.or_else(|| Some("YouTube Music".into())),
        lines,
        ..empty()
    })
}

fn music_lyrics(page: &Value) -> Option<LyricsResult> {
    let mut shelves = Vec::new();
    find(page, "musicDescriptionShelfRenderer", &mut shelves);
    let shelf = shelves.into_iter().next()?;
    let text = runs_text(shelf.pointer("/description/runs")?);
    let lines = plain_lines(&text);
    if lines.is_empty() {
        return None;
    }
    let attribution = shelf.pointer("/footer/runs").map(runs_text).filter(|t| !t.trim().is_empty());
    Some(LyricsResult {
        source: Some(LyricsSource::YoutubeMusic),
        attribution: attribution.or_else(|| Some("YouTube Music".into())),
        lines,
        ..empty()
    })
}

fn runs_text(runs: &Value) -> String {
    runs.as_array().into_iter().flatten().filter_map(|run| run.get("text")?.as_str()).collect()
}

fn find<'a>(value: &'a Value, key: &str, out: &mut Vec<&'a Value>) {
    match value {
        Value::Object(map) => map.iter().for_each(|(name, child)| {
            if name == key { out.push(child) } else { find(child, key, out) }
        }),
        Value::Array(items) => items.iter().for_each(|item| find(item, key, out)),
        _ => {}
    }
}

/// Drop video/upload decorations that are not part of the song title, e.g. "(Official Video)".
pub fn clean_title(title: &str) -> String {
    const NOISE: [&str; 12] = ["official", "video", "mv", "m/v", "audio", "lyric", "visualizer", "hd", "4k", "remaster", "music video", "topic"];
    let mut out = title.to_owned();
    for (open, close) in [('(', ')'), ('[', ']'), ('【', '】')] {
        while let Some(start) = out.find(open) {
            let Some(len) = out[start..].find(close) else { break };
            let inner = out[start + open.len_utf8()..start + len].to_lowercase();
            if NOISE.iter().any(|word| inner.contains(word)) {
                out.replace_range(start..start + len + close.len_utf8(), "");
            } else {
                break;
            }
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// First credited artist, without YouTube's " - Topic" channel suffix.
pub fn clean_artist(artist: &str) -> String {
    let first = artist.split([',', '&', '、']).next().unwrap_or(artist);
    first.trim().trim_end_matches(" - Topic").trim().to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lrc_handles_multi_stamps_metadata_and_gaps() {
        let lines = parse_lrc("[ar:Someone]\n[00:01.50]First\n[00:04.00][01:00.000]Chorus\n[00:08.2]\n[00:09]Last", 70);
        let view: Vec<_> = lines.iter().map(|l| (l.start_ms, l.end_ms, l.text.as_str())).collect();
        assert_eq!(view, [
            (1500, 4000, "First"), (4000, 8200, "Chorus"), (9000, 60000, "Last"), (60000, 70000, "Chorus"),
        ]);
    }

    #[test]
    fn rejects_bad_timestamps_and_trims_plain_text() {
        assert_eq!(timestamp("01:75.00"), None);
        assert_eq!(timestamp("00:03.1234"), None);
        let lines = plain_lines("\n\nOne\n\nTwo  \n\n");
        let texts: Vec<_> = lines.iter().map(|l| l.text.as_str()).collect();
        assert_eq!(texts, ["One", "", "Two"]);
        assert!(lines.iter().all(|l| l.start_ms == 0 && l.end_ms == 0));
    }

    #[test]
    fn search_prefers_synced_entries_of_matching_length() {
        let entry = |duration: f64, synced: Option<&str>, plain: Option<&str>, instrumental| LrclibEntry {
            instrumental, duration: Some(duration), synced_lyrics: synced.map(Into::into), plain_lyrics: plain.map(Into::into),
        };
        let chosen = best_entry(vec![
            entry(200.0, Some("[00:01]far off"), None, false),
            entry(181.0, None, Some("plain"), false),
            entry(179.0, Some("[00:01]right"), None, false),
        ], 180).unwrap();
        assert_eq!(chosen.synced_lyrics.as_deref(), Some("[00:01]right"));
        let instrumental = entry(317.0, None, None, true).into_result(317).unwrap();
        assert!(instrumental.instrumental && instrumental.lines.is_empty());
        assert!(entry(10.0, None, None, false).into_result(10).is_none());
    }

    #[test]
    fn reads_youtube_music_timed_lyrics() {
        let cue = |start: &str, end: &str, text: &str| serde_json::json!({
            "lyricLine": text, "cueRange": { "startTimeMilliseconds": start, "endTimeMilliseconds": end }
        });
        let page = serde_json::json!({ "contents": { "elementRenderer": { "newElement": { "type": { "componentType": {
            "model": { "timedLyricsModel": { "lyricsData": {
                "timedLyricsData": [cue("740", "3220", "first"), cue("3220", "5000", "second"), cue("x", "1", "broken")],
                "sourceMessage": "Source: LyricFind"
            } } } } } } } } });
        let found = timed_music_lyrics(&page).unwrap();
        assert!(found.synced);
        assert_eq!(found.lines.len(), 2, "a cue without valid times is dropped");
        assert_eq!((found.lines[0].start_ms, found.lines[0].end_ms), (740, 3220));
        assert_eq!(found.attribution.as_deref(), Some("Source: LyricFind"));
        let only_notes = serde_json::json!({ "timedLyricsData": [cue("0", "4000", "♪")] });
        assert!(timed_music_lyrics(&only_notes).is_none(), "notes alone are not lyrics");
    }

    #[test]
    fn reads_youtube_music_lyrics_tab_and_page() {
        let next = serde_json::json!({ "contents": { "singleColumnMusicWatchNextResultsRenderer": { "tabbedRenderer": {
            "watchNextTabbedResultsRenderer": { "tabs": [
                { "tabRenderer": { "title": "Up next" } },
                { "tabRenderer": { "endpoint": { "browseEndpoint": { "browseId": "MPLYt_abc" } } } }
            ] } } } } });
        assert_eq!(lyrics_browse_id(&next).as_deref(), Some("MPLYt_abc"));
        let page = serde_json::json!({ "contents": { "x": [ { "musicDescriptionShelfRenderer": {
            "description": { "runs": [ { "text": "Line one\nLine two" } ] },
            "footer": { "runs": [ { "text": "Source: Musixmatch" } ] } } } ] } });
        let result = music_lyrics(&page).unwrap();
        assert_eq!(result.source, Some(LyricsSource::YoutubeMusic));
        assert!(!result.synced);
        assert_eq!(result.attribution.as_deref(), Some("Source: Musixmatch"));
        assert_eq!(result.lines.len(), 2);
    }

    #[test]
    fn cleans_titles_and_artists_for_matching() {
        assert_eq!(clean_title("Bohemian Rhapsody (Official Video Remastered)"), "Bohemian Rhapsody");
        assert_eq!(clean_title("Song [MV] (Live at Wembley)"), "Song (Live at Wembley)");
        assert_eq!(clean_title("夜曲【Official MV】"), "夜曲");
        assert_eq!(clean_artist("Queen - Topic"), "Queen");
        assert_eq!(clean_artist("Claude Debussy, Pianist"), "Claude Debussy");
    }

    #[test]
    fn picks_the_closest_netease_song_and_skips_variants() {
        let song = |id, name: &str, artist: &str, duration| NeteaseSong {
            id, name: name.into(), artists: vec![NeteaseArtist { name: artist.into() }], duration,
        };
        let songs = vec![
            song(1, "酸橙色信笺 (Instrumental)", "塞壬唱片-MSR", 229_500),
            song(2, "酸橙色信笺", "塞壬唱片-MSR", 229_500),
            song(3, "别的歌", "Monster Siren Records", 229_500),
        ];
        assert_eq!(best_netease_song(&songs, "酸橙色信箋", "Monster Siren Records", 0).map(|s| s.id), Some(2));
        // An unrelated top hit is not taken.
        let unrelated = vec![song(9, "みそか", "スピッツ", 277_560)];
        assert!(best_netease_song(&unrelated, "スーベニア", "Hazuki Tanda", 0).is_none());
        // A known length rules out other recordings.
        assert!(best_netease_song(&songs[1..2], "酸橙色信箋", "", 180).is_none());
        // Hiragana and katakana spellings are the same title.
        let kana = vec![song(4, "シルベ", "常闇トワ", 199_573)];
        assert_eq!(best_netease_song(&kana, "シルべ", "Tokoyami Towa", 0).map(|s| s.id), Some(4));
        // Traditional and simplified spellings are the same title.
        let simplified = vec![song(5, "夏日远去之后", "塞壬唱片-MSR", 200_000)];
        assert_eq!(best_netease_song(&simplified, "夏日遠去之後", "Monster Siren Records", 0).map(|s| s.id), Some(5));
        // A different recording length still rules it out.
        assert!(best_netease_song(&simplified, "夏日遠去之後", "Monster Siren Records", 150).is_none());
    }

    #[test]
    fn reads_netease_lrc_without_credits() {
        let page = serde_json::json!({ "lrc": { "lyric":
            "[00:00.000] 作词 : *Luna\n[00:01.000] 作曲 : *Luna\n[00:03.000] 制作人 : miuG\n[00:26.129]Soaring through the city again today\n[00:29.021]I get to see a smile again\n" } });
        let found = netease_lyrics(&page, 0).unwrap();
        assert_eq!(found.source, Some(LyricsSource::Netease));
        assert!(found.synced);
        assert_eq!(found.lines.len(), 2);
        assert_eq!(found.lines[0].text, "Soaring through the city again today");
        assert_eq!(found.lines[0].start_ms, 26_129);

        let pure = serde_json::json!({ "pureMusic": true, "lrc": { "lyric": "[00:00.00] 纯音乐，请欣赏\n" } });
        assert!(netease_lyrics(&pure, 0).unwrap().instrumental);
        let flagless = serde_json::json!({ "lrc": { "lyric": "[00:00.00] 纯音乐，请欣赏\n" } });
        assert!(netease_lyrics(&flagless, 0).unwrap().instrumental);
        assert!(netease_lyrics(&serde_json::json!({ "nolyric": true }), 0).is_none());
    }

    fn timed(start_ms: u64, text: &str) -> LyricLine {
        line(start_ms, start_ms + 2_000, text.into())
    }

    #[test]
    fn netease_translations_sit_under_lines_with_the_same_timestamp() {
        let page = serde_json::json!({
            "lrc": { "lyric": "[00:10.00]Calling out to you\n[00:12.00]Through the endless blue\n[00:14.00]♪\n" },
            "tlyric": { "lyric": "[by:someone]\n[00:10.00]向你呼唤\n[00:12.01]穿过无尽的蓝\n[00:14.00]//\n" },
        });
        let found = netease_lyrics(&page, 0).unwrap();
        assert_eq!(found.lines[0].translation.as_deref(), Some("向你呼唤"));
        assert_eq!(found.lines[1].translation.as_deref(), Some("穿过无尽的蓝"));
        assert_eq!(found.lines[2].translation, None, "the \"//\" placeholder is not a translation");
    }

    #[test]
    fn other_sources_borrow_translations_only_where_lines_agree() {
        let page = serde_json::json!({
            "lrc": { "lyric": "[00:10.00]Calling out to you\n[00:12.00]Through the endless blue\n[00:14.00]Can't leave what I drew\n[00:16.00]Across glaring eyes\n" },
            "tlyric": { "lyric": "[00:10.00]向你呼唤\n[00:12.00]穿过无尽的蓝\n[00:14.00]无法舍弃我画下的\n[00:16.00]越过刺眼的目光\n" },
        });
        // LRCLIB's timing is a little different; the texts agree.
        let mut lrclib = LyricsResult {
            source: Some(LyricsSource::Lrclib), synced: true, instrumental: false, attribution: Some("LRCLIB".into()),
            lines: vec![timed(10_300, "Calling out to you"), timed(12_400, "Through the endless blue"),
                        timed(14_200, "Can't leave what I drew"), timed(16_500, "Across glaring eyes")],
        };
        assert!(needs_translation(&lrclib));
        translate_from_netease(&mut lrclib, &page, 0);
        assert_eq!(lrclib.lines[1].translation.as_deref(), Some("穿过无尽的蓝"));
        assert_eq!(lrclib.attribution.as_deref(), Some("LRCLIB · 翻译：网易云音乐"));

        // A different song: nothing is borrowed.
        let mut other = LyricsResult {
            source: Some(LyricsSource::Lrclib), synced: true, instrumental: false, attribution: None,
            lines: vec![timed(10_000, "Something else entirely"), timed(12_000, "Nothing alike here"),
                        timed(14_000, "Words of another song"), timed(16_000, "Still not the same")],
        };
        translate_from_netease(&mut other, &page, 0);
        assert!(other.lines.iter().all(|line| line.translation.is_none()));
        assert_eq!(other.attribution, None);
    }

    #[test]
    fn chinese_lyrics_are_not_sent_for_translation() {
        let chinese = LyricsResult {
            source: Some(LyricsSource::Lrclib), synced: true, instrumental: false, attribution: None,
            lines: vec![timed(0, "直到大地变成一颗酸橙"), timed(2_000, "我们一起出发")],
        };
        assert!(!needs_translation(&chinese));
        let japanese = LyricsResult { lines: vec![timed(0, "また見惚れて ほんとバカみたい")], ..chinese.clone() };
        assert!(needs_translation(&japanese));
        let plain = LyricsResult { synced: false, ..japanese };
        assert!(!needs_translation(&plain), "untimed lyrics cannot be aligned");
    }

    #[tokio::test]
    async fn saved_lyrics_survive_a_restart_and_refresh_skips_them() {
        let dir = tempfile::tempdir().unwrap();
        let service = LyricsService::new().unwrap().with_saved_lyrics(dir.path().to_path_buf());
        let result = LyricsResult {
            source: Some(LyricsSource::Lrclib), synced: true, instrumental: false, attribution: Some("LRCLIB".into()),
            lines: vec![timed(0, "Saved line")],
        };
        service.save("abcdefghijk", &result).await;
        assert!(dir.path().join("abcdefghijk.json").is_file());
        let restarted = LyricsService::new().unwrap().with_saved_lyrics(dir.path().to_path_buf());
        let loaded = restarted.load_saved("abcdefghijk").await.expect("saved");
        assert_eq!(loaded.lines[0].text, "Saved line");
        // Names that could leave the folder are never used.
        assert!(saved_path(dir.path(), "../escape").is_none());
        // An empty answer is trusted only briefly.
        let stale = SavedLyrics { format: SAVED_FORMAT, saved_at: now_secs() - 4 * 86_400, result: empty() };
        std::fs::write(dir.path().join("emptyvideo1.json"), serde_json::to_vec(&stale).unwrap()).unwrap();
        assert!(restarted.load_saved("emptyvideo1").await.is_none());
    }

    #[test]
    fn long_upload_names_are_also_searched_by_their_short_title() {
        assert_eq!(
            netease_titles("ほめてよ、ほまれ - Praise me, Homare (feat. Homare Udagawa(CV:Miyu Tomita))"),
            vec!["ほめてよ、ほまれ - Praise me, Homare (feat. Homare Udagawa(CV:Miyu Tomita))".to_owned(), "ほめてよ、ほまれ".to_owned()]
        );
        assert_eq!(netease_titles("Catch Me If You Can"), vec!["Catch Me If You Can".to_owned()]);
        assert_eq!(netease_titles("Bet on yourself now! (feat. Someone)"), vec!["Bet on yourself now! (feat. Someone)".to_owned(), "Bet on yourself now!".to_owned()]);
    }
}
