//! Live lyrics sources (decision D7). Ignored by default: needs the internet.
use nasti_library::models::{LyricsLookup, LyricsSource};
use nasti_library::LyricsService;

fn lookup(video_id: &str, title: &str, artist: &str, album: Option<&str>, duration_sec: u32) -> LyricsLookup {
    LyricsLookup {
        video_id: video_id.into(),
        title: title.into(),
        artist: artist.into(),
        album: album.map(Into::into),
        duration_sec,
        refresh: false,
    }
}

#[tokio::test]
#[ignore = "requires internet access to lrclib.net and music.youtube.com"]
async fn lrclib_synced_instrumental_and_youtube_music_fallback() {
    let service = LyricsService::new().unwrap();

    let synced = service
        .lookup(&lookup("BSTsnWoslP4", "Bohemian Rhapsody (Official Video Remastered)", "Queen - Topic", Some("A Night at the Opera"), 355))
        .await
        .unwrap();
    assert_eq!(synced.source, Some(LyricsSource::Lrclib));
    assert!(synced.synced && synced.lines.len() > 20);
    assert!(synced.lines.windows(2).all(|pair| pair[0].start_ms <= pair[1].start_ms));

    let instrumental = service
        .lookup(&lookup("X-Xxqt6Xdio", "Clair de lune", "Debussy", Some("Suite Bergamasque"), 317))
        .await
        .unwrap();
    assert!(instrumental.instrumental, "LRCLIB marks Clair de lune as instrumental");

    // A title LRCLIB will not match: only YouTube Music can answer for this video ID.
    // (A fresh service: results are cached per video ID.)
    let fallback = LyricsService::new()
        .unwrap()
        .lookup(&lookup("BSTsnWoslP4", "zz-no-such-title-zz", "zz-nobody-zz", None, 0))
        .await
        .unwrap();
    println!("fallback: {:?} {} lines, {:?}", fallback.source, fallback.lines.len(), fallback.attribution);
    assert_eq!(fallback.source, Some(LyricsSource::YoutubeMusic));
    // YouTube Music answers with its timed lyrics where it has them, else plain text.
    assert!(fallback.lines.len() > 20);
}

#[tokio::test]
#[ignore = "requires internet access to lrclib.net and music.youtube.com"]
async fn youtube_music_timed_lyrics_when_lrclib_has_none() {
    // LRCLIB has nothing for this song; YouTube Music serves its timed lyrics.
    let found = LyricsService::new()
        .unwrap()
        .lookup(&lookup("jPIYdPSPnJ8", "ほめてよ、ほまれ", "MARUMOCHI from HoneyWorks", None, 0))
        .await
        .unwrap();
    assert_eq!(found.source, Some(LyricsSource::YoutubeMusic));
    assert!(found.synced, "timed, not plain");
    assert!(found.lines.len() > 20);
    assert!(found.lines.windows(2).all(|pair| pair[0].start_ms <= pair[1].start_ms));
}

#[tokio::test]
#[ignore = "requires internet access to lrclib.net, music.youtube.com and music.163.com"]
async fn netease_fills_what_lrclib_and_youtube_music_lack() {
    // Neither LRCLIB nor YouTube Music has these game-soundtrack lyrics; NetEase does.
    let found = LyricsService::new()
        .unwrap()
        .lookup(&lookup("91UkWokuc_o", "酸橙色信箋", "Monster Siren Records - Topic", None, 0))
        .await
        .unwrap();
    assert_eq!(found.source, Some(LyricsSource::Netease));
    assert!(found.synced);
    assert!(found.lines.len() > 10);
    assert!(!found.lines[0].text.contains("作词"), "credit lines are dropped");
}
