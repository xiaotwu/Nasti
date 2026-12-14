//! YouTube Music search through its web client API (InnerTube, `WEB_REMIX`).
//!
//! `yt-dlp --flat-playlist` lists search results quickly but drops the artist, album and
//! duration (rebuild gap B5). The web client's own search response carries them as structured
//! runs, so search reads that first and falls back to `yt-dlp` if the request fails.

use crate::youtube_media::{youtube_id, YoutubeSearchHit};
use serde_json::Value;

pub(crate) const SEARCH_URL: &str = "https://music.youtube.com/youtubei/v1/search?prettyPrint=false";
pub(crate) const NEXT_URL: &str = "https://music.youtube.com/youtubei/v1/next?prettyPrint=false";
pub(crate) const BROWSE_URL: &str = "https://music.youtube.com/youtubei/v1/browse?prettyPrint=false";
/// An artist's "Videos" list holds up to about 100 videos.
const MAX_ARTIST_VIDEOS: usize = 120;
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

fn context() -> Value {
    serde_json::json!({ "client": { "clientName": "WEB_REMIX", "clientVersion": CLIENT_VERSION, "hl": "en", "gl": "US" } })
}

pub(crate) fn search_body(query: &str, section: MusicSection) -> Vec<u8> {
    let query: String = query.trim().chars().take(256).collect();
    serde_json::to_vec(&serde_json::json!({
        "context": context(),
        "query": query,
        "params": match section { MusicSection::Songs => SONGS_PARAMS, MusicSection::Videos => VIDEOS_PARAMS },
    }))
    .expect("static JSON shape")
}

/// The player queue for one song: its first entry names the song's artist.
pub(crate) fn next_body(video_id: &str) -> Vec<u8> {
    serde_json::to_vec(&serde_json::json!({ "context": context(), "videoId": video_id, "isAudioOnly": true }))
        .expect("static JSON shape")
}

/// An artist page or a playlist.
pub(crate) fn browse_body(browse_id: &str) -> Vec<u8> {
    serde_json::to_vec(&serde_json::json!({ "context": context(), "browseId": browse_id })).expect("static JSON shape")
}

fn parse(body: &[u8]) -> Option<Value> {
    if body.len() > MAX_RESPONSE_BYTES {
        return None;
    }
    serde_json::from_slice(body).ok()
}

fn list_hits(root: &Value, limit: usize) -> Vec<YoutubeSearchHit> {
    let mut renderers = Vec::new();
    collect(root, "musicResponsiveListItemRenderer", &mut renderers);
    renderers.into_iter().filter_map(hit).take(limit).collect()
}

/// Parse a search response into hits. Unknown shapes yield fewer hits, never an error.
pub(crate) fn parse_search(body: &[u8]) -> Option<Vec<YoutubeSearchHit>> {
    Some(list_hits(&parse(body)?, MAX_RESULTS))
}

/// The songs or videos of a playlist page (an artist's "Videos" list).
pub(crate) fn parse_playlist(body: &[u8]) -> Option<Vec<YoutubeSearchHit>> {
    Some(list_hits(&parse(body)?, MAX_ARTIST_VIDEOS))
}

fn browse_id_of(run: &Value) -> Option<&str> {
    run.pointer("/navigationEndpoint/browseEndpoint/browseId").and_then(Value::as_str)
}

/// The artist channel (`UC…`) credited first on the song a `next` response plays.
pub(crate) fn parse_song_artist(body: &[u8]) -> Option<String> {
    let root = parse(body)?;
    let mut queue = Vec::new();
    collect(&root, "playlistPanelVideoRenderer", &mut queue);
    let byline = queue.first()?.pointer("/longBylineText/runs").and_then(Value::as_array)?;
    byline
        .iter()
        .filter(|run| page_type(run) == Some("MUSIC_PAGE_TYPE_ARTIST"))
        .find_map(browse_id_of)
        .filter(|id| id.starts_with("UC"))
        .map(str::to_owned)
}

/// The playlist (`VL…`) behind the "Videos" shelf of an artist page. The shelf is found by the
/// page it opens and by its title in the English interface the requests ask for.
pub(crate) fn parse_artist_videos_list(body: &[u8]) -> Option<String> {
    let root = parse(body)?;
    let mut headers = Vec::new();
    collect(&root, "musicCarouselShelfBasicHeaderRenderer", &mut headers);
    headers.into_iter().find_map(|header| {
        let title = header.pointer("/title/runs/0")?;
        let opens_playlist = title
            .pointer("/navigationEndpoint/browseEndpoint/browseEndpointContextSupportedConfigs/browseEndpointContextMusicConfig/pageType")
            .and_then(Value::as_str)
            == Some("MUSIC_PAGE_TYPE_PLAYLIST");
        let id = browse_id_of(title)?;
        (title.get("text").and_then(Value::as_str) == Some("Videos") && opens_playlist && id.starts_with("VL"))
            .then(|| id.to_owned())
    })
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

/// The song's video among its artist's own videos (decision D22). Every video there is the
/// artist's, so only the title has to match: the video's title must contain the song's. Ranked by
/// official video before other kinds, studio before live, then an exact title before one that
/// starts with the song's ("アイドル - Idol") before one that merely contains it; the list's
/// order breaks ties.
pub(crate) fn artist_video_match(videos: &[YoutubeSearchHit], title: &str) -> Option<String> {
    let song = normalise(title);
    if song.is_empty() {
        return None;
    }
    let song_is_live = has_word(title, "live");
    videos
        .iter()
        .enumerate()
        .filter_map(|(order, video)| {
            let raw = video.title.as_deref().unwrap_or_default();
            let name = normalise(raw);
            let fit = if name == song {
                0
            } else if name.starts_with(&song) {
                1
            } else if name.contains(&song) {
                2
            } else {
                return None;
            };
            let official = video.video_type.as_deref() == Some("MUSIC_VIDEO_TYPE_OMV");
            let live = !song_is_live && has_word(raw, "live");
            Some(((!official, live, fit, order), video.id.clone()))
        })
        .min_by_key(|(rank, _)| *rank)
        .map(|(_, id)| id)
}

/// Whether `text` has `word` as a whole word, ignoring case.
fn has_word(text: &str, word: &str) -> bool {
    text.to_lowercase().split(|c: char| !c.is_alphanumeric()).any(|part| part == word)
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

    fn link(text: &str, browse_id: &str, page: &str) -> Value {
        serde_json::json!({ "text": text, "navigationEndpoint": { "browseEndpoint": { "browseId": browse_id,
            "browseEndpointContextSupportedConfigs": { "browseEndpointContextMusicConfig": { "pageType": page } } } } })
    }

    #[test]
    fn finds_the_songs_artist_and_the_artists_videos_list() {
        let queue = serde_json::json!({ "contents": { "playlistPanelRenderer": { "contents": [
            { "playlistPanelVideoRenderer": { "videoId": "3NNhrqHZqlI", "longBylineText": { "runs": [
                link("Kenshi Yonezu", "UCC_OGcKdYY-aWFvVMFVGbzw", "MUSIC_PAGE_TYPE_ARTIST"), run(" • ", None),
                link("Lemon", "MPREb_maDtpR4n7BF", "MUSIC_PAGE_TYPE_ALBUM"), run(" • ", None), run("2018", None),
            ] } } },
        ] } } });
        assert_eq!(parse_song_artist(&serde_json::to_vec(&queue).unwrap()).as_deref(), Some("UCC_OGcKdYY-aWFvVMFVGbzw"));
        let uploader = serde_json::json!({ "playlistPanelVideoRenderer": { "longBylineText": { "runs": [
            link("Someone", "UCxxxxxxxxxxxxxxxxxxxxxx", "MUSIC_PAGE_TYPE_USER_CHANNEL"),
        ] } } });
        assert_eq!(parse_song_artist(&serde_json::to_vec(&uploader).unwrap()), None);

        let shelf = |title: Value| serde_json::json!({ "musicCarouselShelfRenderer": {
            "header": { "musicCarouselShelfBasicHeaderRenderer": { "title": { "runs": [title] } } }, "contents": [] } });
        let page = serde_json::json!({ "contents": [
            shelf(run("Albums", None)),
            shelf(link("Singles & EPs", "MPADUCC_OGcKdYY-aWFvVMFVGbzw", "MUSIC_PAGE_TYPE_ARTIST_DISCOGRAPHY")),
            shelf(link("Videos", "VLOLAK5uy_kUXLXDCrCZQVyc0h_UyGgDHMNGB82JEZ4", "MUSIC_PAGE_TYPE_PLAYLIST")),
        ] });
        assert_eq!(
            parse_artist_videos_list(&serde_json::to_vec(&page).unwrap()).as_deref(),
            Some("VLOLAK5uy_kUXLXDCrCZQVyc0h_UyGgDHMNGB82JEZ4")
        );
        assert_eq!(parse_artist_videos_list(b"{}"), None);
    }

    #[test]
    fn artist_videos_prefer_the_official_studio_video_with_the_closest_title() {
        let video = |id: &str, title: &str, kind: &str| YoutubeSearchHit {
            id: id.into(), title: Some(title.into()), channel: None, duration: None, url: None,
            artists: vec![], album: None, thumbnail: None, video_type: Some(kind.into()),
        };
        let lemon = [
            video("Hn0IiJlBV8Y", "Lemon (Live)", "MUSIC_VIDEO_TYPE_OMV"),
            video("ugc00000000", "Lemon", "MUSIC_VIDEO_TYPE_UGC"),
            video("SX_ViT4Ra7k", "Lemon", "MUSIC_VIDEO_TYPE_OMV"),
            video("LmZD-TU96q4", "IRIS OUT", "MUSIC_VIDEO_TYPE_OMV"),
        ];
        assert_eq!(artist_video_match(&lemon, "Lemon").as_deref(), Some("SX_ViT4Ra7k"));
        assert_eq!(artist_video_match(&lemon, "Lemon (Live)").as_deref(), Some("Hn0IiJlBV8Y"), "a live song keeps its live video");
        assert_eq!(artist_video_match(&lemon[..1], "Lemon").as_deref(), Some("Hn0IiJlBV8Y"), "live rather than none");
        assert_eq!(artist_video_match(&lemon, "Lemonade"), None, "the video must contain the song's title");
        assert_eq!(artist_video_match(&lemon, ""), None);

        let idol = [
            video("RzXTe-QfWTw", "アイドル (Live) - Idol (Live)", "MUSIC_VIDEO_TYPE_OMV"),
            video("c9kyYxSfS-A", "Idol - アイドル (English)", "MUSIC_VIDEO_TYPE_OMV"),
            video("ZRtdQ81jPUQ", "アイドル - Idol", "MUSIC_VIDEO_TYPE_OMV"),
        ];
        assert_eq!(artist_video_match(&idol, "アイドル").as_deref(), Some("ZRtdQ81jPUQ"));
        assert_eq!(artist_video_match(&idol, "Live Forever"), None);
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
