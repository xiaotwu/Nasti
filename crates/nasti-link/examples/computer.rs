//! A computer to try the phone against: lets every phone in, plays a made-up song, prints what it is
//! told, and does what it says. `cargo run -p nasti-link --example computer`
use nasti_link::{Config, Event, Link};
use serde_json::json;

#[tokio::main]
async fn main() -> std::io::Result<()> {
    let (events, mut heard) = tokio::sync::mpsc::unbounded_channel();
    let store = std::env::temp_dir().join("nasti-link-example.json");
    let link = Link::start(Config { id: "example-computer".into(), name: "Example Mac".into(), store }, events).await?;
    println!("listening on {}", link.port());
    let mut playing = true;
    let mut position = 61_000;
    let publish = |playing: bool, position: u64| link.publish(json!({
        "song": { "videoId": "SJKoWAd5ySo", "title": "晴天", "artists": ["周杰倫"], "album": null, "durationSec": 269, "thumbnailSquareUrl": "https://i.ytimg.com/vi/SJKoWAd5ySo/hqdefault.jpg" },
        "playing": playing, "positionMs": position, "durationMs": 269_000,
    }));
    publish(playing, position);
    while let Some(event) = heard.recv().await {
        println!("{event:?}");
        match event {
            Event::Pairing { .. } => link.answer(true),
            Event::Message(message) => {
                match message["action"].as_str() {
                    Some("toggle") => playing = !playing,
                    Some("pause") => playing = false,
                    Some("seek") => position = message["positionMs"].as_u64().unwrap_or(0),
                    _ => {}
                }
                publish(playing, position);
            }
            _ => {}
        }
    }
    Ok(())
}
