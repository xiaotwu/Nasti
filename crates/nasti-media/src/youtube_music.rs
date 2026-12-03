//! YouTube Music search through its web client API (InnerTube, `WEB_REMIX`).
//!
//! `yt-dlp --flat-playlist` lists search results quickly but drops the artist, album and
//! duration (rebuild gap B5). The web client's own search response carries them as structured
//! runs, so search reads that first and falls back to `yt-dlp` if the request fails.

use crate::youtube_media::{youtube_id, YoutubeSearchHit};
use serde_json::Value;

pub(crate) const SEARCH_URL: &str = "https://music.youtube.com/youtubei/v1/search?prettyPrint=false";
const CLIENT_VERSION: &str = "1.20241127.01.00";
/// Search filters of the web client ("Songs", "Videos").
const SONGS_PARAMS: &str = "EgWKAQIIAWoKEAkQBRAKEAMQBA==";
const VIDEOS_PARAMS: &str = "EgWKAQIQAWoKEAkQChAFEAMQBA==";
const MAX_RESULTS: usize = 20;
pub(crate) const MAX_RESPONSE_BYTES: usize = 4 * 1024 * 1024;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum MusicSection {
    Songs,
    Videos,
}

pub(crate) fn search_body(query: &str, section: MusicSection) -> Vec<u8> {
    let query: String = query.trim().chars().take(256).collect();
    serde_json::to_vec(&serde_json::json!({
        "context": { "client": { "clientName": "WEB_REMIX", "clientVersion": CLIENT_VERSION, "hl": "en", "gl": "US" } },
        "query": query,
        "params": match section { MusicSection::Songs => SONGS_PARAMS, MusicSection::Videos => VIDEOS_PARAMS },
    }))
    .expect("static JSON shape")
}

/// Parse a search response into hits. Unknown shapes yield fewer hits, never an error.
pub(crate) fn parse_search(body: &[u8]) -> Option<Vec<YoutubeSearchHit>> {
    if body.len() > MAX_RESPONSE_BYTES {
        return None;
    }
    let root: Value = serde_json::from_slice(body).ok()?;
    let mut renderers = Vec::new();
    collect(&root, "musicResponsiveListItemRenderer", &mut renderers);
    Some(renderers.into_iter().filter_map(hit).take(MAX_RESULTS).collect())
}

fn collect<'a>(value: &'a Value, key: &str, out: &mut Vec<&'a Value>) {
    match value {
        Value::Object(map) => {
            for (name, child) in map {
                if name == key {
                    out.push(child);
                } else {
                    collect(child, key, out);
                }
            }
        }
        Value::Array(items) => items.iter().for_each(|item| collect(item, key, out)),
        _ => {}
    }
}

fn runs(item: &Value, column: usize) -> &[Value] {
    item.pointer(&format!(
        "/flexColumns/{column}/musicResponsiveListItemFlexColumnRenderer/text/runs"
    ))
    .and_then(Value::as_array)
    .map(Vec::as_slice)
    .unwrap_or(&[])
}

fn page_type(run: &Value) -> Option<&str> {
    run.pointer("/navigationEndpoint/browseEndpoint/browseEndpointContextSupportedConfigs/browseEndpointContextMusicConfig/pageType")
        .and_then(Value::as_str)
}

fn hit(item: &Value) -> Option<YoutubeSearchHit> {
    let id = item
        .pointer("/playlistItemData/videoId")
        .or_else(|| runs(item, 0).first()?.pointer("/navigationEndpoint/watchEndpoint/videoId"))
        .and_then(Value::as_str)
        .filter(|id| youtube_id(id))?
        .to_owned();
    let title = runs(item, 0)
        .iter()
        .filter_map(|run| run.get("text").and_then(Value::as_str))
        .collect::<String>();
    if title.trim().is_empty() {
        return None;
    }

    // Second column: "Artist[, Artist] • Album • 3:12" for songs, "Channel • 1.2M views • 4:05" for videos.
    let details = runs(item, 1);
    let mut artists = Vec::new();
    let mut album = None;
    let mut segments: Vec<String> = vec![String::new()];
    for run in details {
        let text = run.get("text").and_then(Value::as_str).unwrap_or_default();
        if text.trim() == "•" {
            segments.push(String::new());
            continue;
        }
        segments.last_mut().expect("starts non-empty").push_str(text);
        match page_type(run) {
            Some("MUSIC_PAGE_TYPE_ARTIST" | "MUSIC_PAGE_TYPE_USER_CHANNEL") => artists.push(text.to_owned()),
            Some("MUSIC_PAGE_TYPE_ALBUM") => album = Some(text.to_owned()),
            _ => {}
        }
    }
    // Artists without a link (e.g. "Various Artists") are the first segment.
    if artists.is_empty() {
        if let Some(first) = segments.first().map(|s| s.trim()).filter(|s| !s.is_empty() && duration(s).is_none()) {
            artists.push(first.to_owned());
        }
    }
    let duration = segments.iter().rev().find_map(|segment| duration(segment.trim()));
    let thumbnail = item
        .pointer("/thumbnail/musicThumbnailRenderer/thumbnail/thumbnails")
        .and_then(Value::as_array)
        .and_then(|list| list.last())
        .and_then(|thumb| thumb.get("url"))
        .and_then(Value::as_str)
        .filter(|url| url.starts_with("https://"))
        .map(larger_thumbnail);

    let mut types = Vec::new();
    collect(item, "musicVideoType", &mut types);
    let video_type = types.into_iter().find_map(Value::as_str).map(str::to_owned);

    Some(YoutubeSearchHit {
        video_type,
        url: Some(format!("https://music.youtube.com/watch?v={id}")),
        id,
        title: Some(title),
        channel: (!artists.is_empty()).then(|| artists.join(", ")),
        duration: duration.map(f64::from),
        artists,
        album,
        thumbnail,
    })
}

/// Strict official-video match for a song (decision D8): an OMV by the same artist whose title
/// contains the song title (or the reverse), ignoring case, punctuation and bracketed notes.
pub(crate) fn official_video_match(hits: &[YoutubeSearchHit], title: &str, artist: &str) -> Option<String> {
    let song = normalise(title);
    let singer = normalise(artist.split([',', '&', '、']).next().unwrap_or(artist).trim_end_matches(" - Topic"));
    if song.is_empty() || singer.is_empty() {
        return None;
    }
    hits.iter()
        .filter(|hit| hit.video_type.as_deref() == Some("MUSIC_VIDEO_TYPE_OMV"))
        .filter(|hit| hit.artists.iter().any(|name| normalise(name) == singer))
        .find(|hit| {
            let video = normalise(hit.title.as_deref().unwrap_or_default());
            !video.is_empty() && (video.contains(&song) || song.contains(&video))
        })
        .map(|hit| hit.id.clone())
}

/// Lowercase, drop bracketed notes ("(Official Video)", "[MV]") and keep letters and digits only.
fn normalise(text: &str) -> String {
    let mut out = String::new();
    let mut depth = 0u32;
    for c in text.chars() {
        match c {
            '(' | '[' | '（' | '【' => depth += 1,
            ')' | ']' | '）' | '】' => depth = depth.saturating_sub(1),
            _ if depth == 0 && c.is_alphanumeric() => out.extend(c.to_lowercase()),
            _ => {}
        }
    }
    out
}

/// "3:12" / "1:02:03" → seconds.
fn duration(text: &str) -> Option<u32> {
    let parts: Vec<&str> = text.split(':').collect();
    if !(2..=3).contains(&parts.len()) || parts.iter().any(|p| p.is_empty() || !p.bytes().all(|b| b.is_ascii_digit())) {
        return None;
    }
    parts.iter().try_fold(0u32, |total, part| Some(total.checked_mul(60)? + part.parse::<u32>().ok()?))
}

/// Album art comes as a 120 px `=w120-h120…` URL; ask the same host for a 544 px square.
fn larger_thumbnail(url: &str) -> String {
    match url.rfind("=w") {
        Some(at) if url.contains("googleusercontent.com") => format!("{}=w544-h544-l90-rj", &url[..at]),
        _ => url.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(text: &str, page: Option<&str>) -> Value {
        match page {
            Some(page) => serde_json::json!({ "text": text, "navigationEndpoint": { "browseEndpoint": {
                "browseEndpointContextSupportedConfigs": { "browseEndpointContextMusicConfig": { "pageType": page } } } } }),
            None => serde_json::json!({ "text": text }),
        }
    }

    fn item(id: &str, title: &str, details: Vec<Value>, thumb: &str) -> Value {
        serde_json::json!({ "musicResponsiveListItemRenderer": {
            "playlistItemData": { "videoId": id },
            "thumbnail": { "musicThumbnailRenderer": { "thumbnail": { "thumbnails": [ { "url": thumb } ] } } },
            "flexColumns": [
                { "musicResponsiveListItemFlexColumnRenderer": { "text": { "runs": [ { "text": title } ] } } },
                { "musicResponsiveListItemFlexColumnRenderer": { "text": { "runs": details } } }
            ]
        } })
    }

    #[test]
    fn reads_artist_album_duration_and_large_cover() {
        let body = serde_json::json!({ "contents": { "tabs": [ { "items": [
            item("X-Xxqt6Xdio", "Clair de Lune", vec![
                run("Claude Debussy", Some("MUSIC_PAGE_TYPE_ARTIST")), run(" & ", None),
                run("Pianist", Some("MUSIC_PAGE_TYPE_ARTIST")), run(" • ", None),
                run("Suite bergamasque", Some("MUSIC_PAGE_TYPE_ALBUM")), run(" • ", None), run("5:12", None),
            ], "https://lh3.googleusercontent.com/abc=w120-h120-l90-rj"),
            item("Fu5E0xcKQzg", "Live", vec![
                run("Some Channel", Some("MUSIC_PAGE_TYPE_USER_CHANNEL")), run(" • ", None),
                run("2.5M views", None), run(" • ", None), run("1:02:03", None),
            ], "https://i.ytimg.com/vi/Fu5E0xcKQzg/hqdefault.jpg"),
            item("not-an-id", "Broken", vec![], "https://example.com/x.jpg"),
        ] } ] } });
        let hits = parse_search(&serde_json::to_vec(&body).unwrap()).unwrap();
        assert_eq!(hits.len(), 2);
        assert_eq!(hits[0].artists, ["Claude Debussy", "Pianist"]);
        assert_eq!(hits[0].channel.as_deref(), Some("Claude Debussy, Pianist"));
        assert_eq!(hits[0].album.as_deref(), Some("Suite bergamasque"));
        assert_eq!(hits[0].duration, Some(312.0));
        assert_eq!(hits[0].thumbnail.as_deref(), Some("https://lh3.googleusercontent.com/abc=w544-h544-l90-rj"));
        assert_eq!(hits[1].album, None);
        assert_eq!(hits[1].duration, Some(3723.0));
        assert_eq!(hits[1].thumbnail.as_deref(), Some("https://i.ytimg.com/vi/Fu5E0xcKQzg/hqdefault.jpg"));
    }

    #[test]
    fn official_video_needs_omv_same_artist_and_title() {
        let video = |id: &str, title: &str, artist: &str, kind: &str| YoutubeSearchHit {
            id: id.into(), title: Some(title.into()), channel: None, duration: None, url: None,
            artists: vec![artist.into()], album: None, thumbnail: None, video_type: Some(kind.into()),
        };
        let hits = [
            video("ugc00000000", "Bohemian Rhapsody (Lyrics)", "Queen", "MUSIC_VIDEO_TYPE_UGC"),
            video("other000000", "Another One Bites the Dust", "Queen", "MUSIC_VIDEO_TYPE_OMV"),
            video("cover000000", "Bohemian Rhapsody", "Some Band", "MUSIC_VIDEO_TYPE_OMV"),
            video("fJ9rUzIMcZQ", "Bohemian Rhapsody (Digital Remaster)", "Queen", "MUSIC_VIDEO_TYPE_OMV"),
        ];
        assert_eq!(official_video_match(&hits, "Bohemian Rhapsody", "Queen - Topic").as_deref(), Some("fJ9rUzIMcZQ"));
        assert_eq!(official_video_match(&hits, "Don't Stop Me Now", "Queen"), None);
        assert_eq!(official_video_match(&hits, "", "Queen"), None);
    }

    #[test]
    fn tolerates_unlinked_artists_and_bad_input() {
        let body = serde_json::json!([ item("dQw4w9WgXcQ", "Song", vec![
            run("Various Artists", None), run(" • ", None), run("3:05", None),
        ], "http://insecure/thumb.jpg") ]);
        let hits = parse_search(&serde_json::to_vec(&body).unwrap()).unwrap();
        assert_eq!(hits[0].artists, ["Various Artists"]);
        assert_eq!(hits[0].thumbnail, None);
        assert!(parse_search(b"not json").is_none());
        assert_eq!(duration("12:3x"), None);
        assert_eq!(duration("views"), None);
    }
}
