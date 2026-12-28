//! A phone's side of the conversation against the real listener.
use nasti_link::{wire::{self, commitment, Channel, Hello, Opening, Reply, Reveal}, Config, Event, Link};
use serde_json::{json, Value};
use tokio::{net::TcpStream, sync::mpsc};

struct Phone {
    stream: TcpStream,
    channel: Channel,
    code: String,
    paired: bool,
}

impl Phone {
    async fn call(port: u16, id: &str, key: Option<&[u8]>) -> std::io::Result<Self> {
        let mut stream = TcpStream::connect(("127.0.0.1", port)).await?;
        let opening = Opening::new();
        let hello = Hello { v: 1, id: id.into(), name: "iPhone".into(), key: opening.public(), commit: commitment(&opening.public(), &opening.nonce()) };
        wire::write_json(&mut stream, &hello).await?;
        let reply: Reply = wire::read_json(&mut stream).await?;
        let reveal = Reveal { nonce: opening.nonce(), knows: key.is_some() };
        wire::write_json(&mut stream, &reveal).await?;
        let paired = reply.paired && key.is_some();
        let agreed = opening.agree_as_phone(&hello, &reply, &reveal, key.filter(|_| paired))?;
        Ok(Self { stream, channel: agreed.channel, code: agreed.code, paired })
    }
    async fn say(&mut self, message: Value) {
        let sealed = self.channel.seal(&message);
        wire::write(&mut self.stream, &sealed).await.unwrap();
    }
    async fn hear(&mut self) -> Option<Value> {
        let body = wire::read(&mut self.stream).await.ok()?;
        self.channel.open(&body)
    }
}

async fn start(folder: &std::path::Path) -> (Link, mpsc::UnboundedReceiver<Event>) {
    let (events, heard) = mpsc::unbounded_channel();
    let config = Config { id: "mac".into(), name: "Test Mac".into(), store: folder.join("phones.json") };
    (Link::start(config, events).await.unwrap(), heard)
}

#[tokio::test]
async fn pairs_once_then_talks_both_ways() {
    let folder = tempfile::tempdir().unwrap();
    let (link, mut events) = start(folder.path()).await;
    let mut phone = Phone::call(link.port(), "phone", None).await.unwrap();
    let Some(Event::Pairing { name, code }) = events.recv().await else { panic!("no question") };
    assert_eq!((name.as_str(), &code), ("iPhone", &phone.code), "both screens show the same digits");
    phone.say(json!({ "type": "confirm", "ok": true })).await;
    link.answer(true);
    let paired = phone.hear().await.unwrap();
    let key = wire::parse(paired["key"].as_str().unwrap()).unwrap();
    assert_eq!(events.recv().await, Some(Event::PairingOver));
    assert_eq!(events.recv().await, Some(Event::Connected(1)));
    assert_eq!(phone.hear().await.unwrap()["type"], "state");
    link.publish(json!({ "playing": true }));
    assert_eq!(phone.hear().await.unwrap()["playing"], true);
    phone.say(json!({ "type": "command", "action": "next" })).await;
    assert_eq!(events.recv().await, Some(Event::Message(json!({ "type": "command", "action": "next" }))));
    drop(phone);
    assert_eq!(events.recv().await, Some(Event::Connected(0)));
    drop(link);

    // Known from now on, also after a restart.
    let (link, mut events) = start(folder.path()).await;
    assert_eq!(link.devices()[0].name, "iPhone");
    let mut phone = Phone::call(link.port(), "phone", Some(&key)).await.unwrap();
    assert!(phone.paired);
    assert_eq!(phone.hear().await.unwrap()["type"], "state");
    assert_eq!(events.recv().await, Some(Event::Connected(1)));
    link.forget("phone").unwrap();
    assert!(!Phone::call(link.port(), "phone", Some(&key)).await.unwrap().paired);
}

#[tokio::test]
async fn nobody_comes_in_without_a_yes_on_both_sides() {
    let folder = tempfile::tempdir().unwrap();
    let (link, mut events) = start(folder.path()).await;
    for (there, here) in [(true, false), (false, true)] {
        let mut phone = Phone::call(link.port(), "phone", None).await.unwrap();
        assert!(matches!(events.recv().await, Some(Event::Pairing { .. })));
        if there { link.answer(here) } else { phone.say(json!({ "type": "confirm", "ok": false })).await }
        assert_eq!(phone.hear().await.unwrap()["type"], "refused");
        assert_eq!(events.recv().await, Some(Event::PairingOver));
    }
    assert!(link.devices().is_empty());
}

#[tokio::test]
async fn a_stranger_with_a_known_name_is_not_heard() {
    let folder = tempfile::tempdir().unwrap();
    std::fs::write(folder.path().join("phones.json"), json!([{ "id": "phone", "name": "iPhone", "key": wire::text(&[7; 32]) }]).to_string()).unwrap();
    let (link, mut events) = start(folder.path()).await;
    let mut stranger = Phone::call(link.port(), "phone", Some(&[8; 32])).await.unwrap();
    assert!(stranger.hear().await.is_none(), "it cannot read what is sent");
    stranger.say(json!({ "type": "command", "action": "next" })).await;
    assert_eq!(events.recv().await, Some(Event::Connected(1)));
    assert_eq!(events.recv().await, Some(Event::Connected(0)), "and what it says ends the connection");
}

#[tokio::test]
async fn a_nonce_other_than_the_promised_one_ends_it() {
    let folder = tempfile::tempdir().unwrap();
    let (link, _events) = start(folder.path()).await;
    let mut stream = TcpStream::connect(("127.0.0.1", link.port())).await.unwrap();
    let opening = Opening::new();
    let hello = Hello { v: 1, id: "phone".into(), name: "x".into(), key: opening.public(), commit: commitment(&opening.public(), &opening.nonce()) };
    wire::write_json(&mut stream, &hello).await.unwrap();
    let _: Reply = wire::read_json(&mut stream).await.unwrap();
    wire::write_json(&mut stream, &Reveal { nonce: wire::Bytes([1; 32]), knows: false }).await.unwrap();
    assert!(wire::read(&mut stream).await.is_err());
}
