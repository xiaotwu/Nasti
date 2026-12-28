//! The link between a phone and this computer on the same network (decision D36): the phone finds
//! the computer, is let in once, and from then on may see and steer what plays, or hand a song over.
//!
//! The computer listens and the phone connects. Every message is a big-endian `u32` length and that
//! many bytes. The first three are plain JSON and agree on keys (`wire.rs`); everything after them
//! is encrypted JSON. A phone that has not been here before is paired: both screens show the same
//! six digits, and a person says on both that they match.
//!
//! What goes over it, all with a `type`:
//!   to the phone    `state` (what plays, from `publish`), `paired` {key}, `refused`
//!   from the phone  `confirm` {ok} while pairing, then anything: passed on as `Event::Message`
#[cfg(target_os = "macos")]
mod bonjour;
mod devices;
pub mod wire;

use devices::Devices;
pub use devices::Device;
use serde_json::{json, Value};
use std::{io, path::PathBuf, sync::{Arc, Mutex}, time::Duration};
use tokio::{
    net::{TcpListener, TcpStream},
    sync::{mpsc, oneshot, watch, Semaphore},
    task::JoinHandle,
    time::timeout,
};
use wire::{Channel, Hello, Opening, Reply};

const HANDSHAKE_TIME: Duration = Duration::from_secs(10);
const PAIRING_TIME: Duration = Duration::from_secs(90);
/// More phones than anyone has; keeps strangers on the network from piling up connections.
const CONNECTIONS: usize = 8;

/// An ID of its own for a computer: 128 random bits.
pub fn new_id() -> String {
    wire::random()[..16].iter().map(|byte| format!("{byte:02x}")).collect()
}

pub struct Config {
    /// This computer, as phones remember it.
    pub id: String,
    pub name: String,
    /// Where the paired phones and their keys are kept.
    pub store: PathBuf,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    /// A phone wants in: show the code and ask. Answer with `Link::answer`.
    Pairing { name: String, code: String },
    /// That question is settled, or the phone went away.
    PairingOver,
    /// How many phones are connected now.
    Connected(usize),
    Message(Value),
}

struct Shared {
    config: Config,
    devices: Devices,
    events: mpsc::UnboundedSender<Event>,
    state: watch::Sender<Value>,
    /// The person's answer to the one pairing that may be going on.
    answer: Mutex<Option<oneshot::Sender<bool>>>,
    connected: Mutex<usize>,
}

/// Listening for as long as it is kept.
pub struct Link {
    shared: Arc<Shared>,
    port: u16,
    listening: JoinHandle<()>,
    #[cfg(target_os = "macos")]
    _announced: Option<bonjour::Announced>,
}

impl Link {
    pub async fn start(config: Config, events: mpsc::UnboundedSender<Event>) -> io::Result<Self> {
        let listener = TcpListener::bind(("0.0.0.0", 0)).await?;
        let port = listener.local_addr()?.port();
        #[cfg(target_os = "macos")]
        let announced = Some(bonjour::announce(&config.name, &config.id, port)?);
        let shared = Arc::new(Shared {
            devices: Devices::open(config.store.clone())?,
            config,
            events,
            state: watch::channel(json!({ "type": "state" })).0,
            answer: Mutex::default(),
            connected: Mutex::default(),
        });
        let serving = Arc::clone(&shared);
        let listening = tokio::spawn(async move {
            let room = Arc::new(Semaphore::new(CONNECTIONS));
            let mut phones = tokio::task::JoinSet::new();
            loop {
                let Ok((stream, _)) = listener.accept().await else {
                    tokio::time::sleep(Duration::from_millis(200)).await;
                    continue;
                };
                while phones.try_join_next().is_some() {}
                let Ok(place) = Arc::clone(&room).try_acquire_owned() else { continue };
                let shared = Arc::clone(&serving);
                phones.spawn(async move {
                    let _place = place;
                    let _ = shared.serve(stream).await;
                });
            }
        });
        Ok(Self { shared, port, listening, #[cfg(target_os = "macos")] _announced: announced })
    }

    pub fn port(&self) -> u16 {
        self.port
    }

    /// What plays now, for every phone that is or gets connected.
    pub fn publish(&self, mut state: Value) {
        state["type"] = json!("state");
        self.shared.state.send_replace(state);
    }

    /// Whether the codes match and the phone may come in.
    pub fn answer(&self, allow: bool) {
        if let Some(answer) = lock(&self.shared.answer).take() {
            let _ = answer.send(allow);
        }
    }

    pub fn devices(&self) -> Vec<Device> {
        self.shared.devices.list()
    }

    /// A connection it has now goes on until it ends; it is not let in again.
    pub fn forget(&self, id: &str) -> io::Result<()> {
        self.shared.devices.forget(id)
    }
}

impl Drop for Link {
    fn drop(&mut self) {
        self.listening.abort(); // and with it every connection
    }
}

fn lock<T>(value: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    value.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn broken(reason: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, reason.to_owned())
}

/// Counts a connected phone for as long as it is there.
struct Present<'a>(&'a Shared);

impl<'a> Present<'a> {
    fn new(shared: &'a Shared) -> Self {
        shared.count(1);
        Self(shared)
    }
}

impl Drop for Present<'_> {
    fn drop(&mut self) {
        self.0.count(-1);
    }
}

/// Takes the question off the screen however the pairing ends.
struct Asking<'a>(&'a Shared);

impl Drop for Asking<'_> {
    fn drop(&mut self) {
        lock(&self.0.answer).take();
        let _ = self.0.events.send(Event::PairingOver);
    }
}

impl Shared {
    fn count(&self, change: isize) {
        let mut connected = lock(&self.connected);
        *connected = connected.saturating_add_signed(change);
        let _ = self.events.send(Event::Connected(*connected));
    }

    async fn serve(&self, mut stream: TcpStream) -> io::Result<()> {
        stream.set_nodelay(true)?;
        let (mut channel, phone, code, paired) = timeout(HANDSHAKE_TIME, self.greet(&mut stream)).await??;
        if !paired {
            self.pair(&mut stream, &mut channel, &phone, code).await?;
        }
        let _present = Present::new(self);
        let (reading, mut writing) = stream.into_split();
        let (mut opener, mut sealer) = channel.split();
        let (heard, mut messages) = mpsc::channel(16);
        // Reading a message must not be cut off half-way, so it has a task of its own.
        let mut listening = tokio::task::JoinSet::new();
        listening.spawn(async move {
            let mut reading = reading;
            while let Ok(body) = wire::read(&mut reading).await {
                let Some(message) = opener.open(&body) else { break };
                if heard.send(message).await.is_err() { break }
            }
        });
        let mut state = self.state.subscribe();
        state.mark_changed();
        loop {
            tokio::select! {
                message = messages.recv() => match message {
                    Some(message) => { let _ = self.events.send(Event::Message(message)); }
                    None => return Ok(()),
                },
                changed = state.changed() => {
                    if changed.is_err() { return Ok(()) }
                    let now = state.borrow_and_update().clone();
                    wire::write(&mut writing, &sealer.seal(&now)).await?;
                }
            }
        }
    }

    /// The three plain messages: keys, with the phone bound to its nonce before it sees ours.
    async fn greet(&self, stream: &mut TcpStream) -> io::Result<(Channel, Hello, String, bool)> {
        let hello: Hello = wire::read_json(stream).await?;
        if hello.v != wire::VERSION || hello.id.is_empty() || hello.id.len() > 64 {
            return Err(broken("another version"));
        }
        let known = self.devices.key(&hello.id);
        let opening = Opening::new();
        let reply = Reply { id: self.config.id.clone(), name: self.config.name.clone(), key: opening.public(), nonce: opening.nonce(), paired: known.is_some() };
        wire::write_json(stream, &reply).await?;
        let reveal: wire::Reveal = wire::read_json(stream).await?;
        if !hello.committed_to(&reveal.nonce) {
            return Err(broken("not what it promised"));
        }
        let paired = known.is_some() && reveal.knows;
        let agreed = opening.agree(&hello, &reply, &reveal, known.filter(|_| paired).as_deref())?;
        Ok((agreed.channel, hello, agreed.code, paired))
    }

    async fn pair(&self, stream: &mut TcpStream, channel: &mut Channel, phone: &Hello, code: String) -> io::Result<()> {
        let (answer, mut answered) = oneshot::channel();
        {
            let mut asking = lock(&self.answer);
            if asking.is_some() {
                return Err(broken("one at a time"));
            }
            *asking = Some(answer);
        }
        let _asking = Asking(self);
        let name: String = phone.name.chars().filter(|c| !c.is_control()).take(60).collect();
        let _ = self.events.send(Event::Pairing { name: name.clone(), code });
        let (mut here, mut there) = (false, false);
        let agreed = timeout(PAIRING_TIME, async {
            while !(here && there) {
                tokio::select! {
                    said = &mut answered, if !here => {
                        here = said.unwrap_or(false);
                        if !here { return Ok(false) }
                    }
                    // Nothing else is read until this is settled, and dropping it ends the connection.
                    body = wire::read(stream), if !there => {
                        let message = channel.open(&body?).ok_or_else(|| broken("not for us"))?;
                        there = message["type"] == "confirm" && message["ok"] == true;
                        if !there { return Ok(false) }
                    }
                }
            }
            Ok::<_, io::Error>(true)
        }).await.unwrap_or(Ok(false))?;
        if !agreed {
            let _ = wire::write(stream, &channel.seal(&json!({ "type": "refused" }))).await;
            return Err(broken("refused"));
        }
        let key = wire::random();
        self.devices.remember(&phone.id, &name, &key)?;
        wire::write(stream, &channel.seal(&json!({ "type": "paired", "key": wire::text(&key) }))).await
    }
}
