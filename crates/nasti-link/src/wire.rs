//! Agreeing on keys, and messages under them. The iPhone app is the other side.
//!
//! X25519 with a fresh key each time, so that a recording stays unreadable. The phone sends a hash
//! of its nonce before it learns ours: someone in the middle would have to guess the six digits
//! that both screens will show, with one try. Phones that have been paired share a secret, which
//! goes into the keys: whoever does not have it cannot read or say anything.
use base64::{engine::general_purpose::STANDARD, Engine};
use chacha20poly1305::{aead::Aead, ChaCha20Poly1305, KeyInit, Nonce};
use hkdf::Hkdf;
use rand_core::{OsRng, RngCore};
use serde::{de::DeserializeOwned, Deserialize, Deserializer, Serialize, Serializer};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::io;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use x25519_dalek::{EphemeralSecret, PublicKey};

pub const VERSION: u32 = 1;
const LARGEST: u32 = 256 * 1024;

/// Thirty-two bytes, written as base64.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Bytes(pub [u8; 32]);

impl Serialize for Bytes {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&text(&self.0))
    }
}

impl<'de> Deserialize<'de> for Bytes {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        parse(&String::deserialize(deserializer)?).map(Bytes).ok_or_else(|| serde::de::Error::custom("not 32 bytes"))
    }
}

pub fn text(bytes: &[u8; 32]) -> String {
    STANDARD.encode(bytes)
}

pub fn parse(text: &str) -> Option<[u8; 32]> {
    STANDARD.decode(text).ok()?.try_into().ok()
}

pub fn random() -> [u8; 32] {
    let mut bytes = [0; 32];
    OsRng.fill_bytes(&mut bytes);
    bytes
}

/// 1, from the phone.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Hello {
    pub v: u32,
    pub id: String,
    pub name: String,
    pub key: Bytes,
    /// SHA-256 of the key and the nonce that `Reveal` will bring.
    pub commit: Bytes,
}

/// 2, from the computer.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Reply {
    pub id: String,
    pub name: String,
    pub key: Bytes,
    pub nonce: Bytes,
    /// It remembers this phone.
    pub paired: bool,
}

/// 3, from the phone.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Reveal {
    pub nonce: Bytes,
    /// The phone remembers this computer.
    pub knows: bool,
}

pub fn commitment(key: &Bytes, nonce: &Bytes) -> Bytes {
    Bytes(Sha256::new().chain_update(key.0).chain_update(nonce.0).finalize().into())
}

impl Hello {
    pub fn committed_to(&self, nonce: &Bytes) -> bool {
        self.commit == commitment(&self.key, nonce)
    }
}

/// One side's part in one conversation.
pub struct Opening {
    secret: EphemeralSecret,
    nonce: [u8; 32],
}

pub struct Agreed {
    pub channel: Channel,
    /// What both screens show while pairing.
    pub code: String,
}

impl Default for Opening {
    fn default() -> Self {
        Self::new()
    }
}

impl Opening {
    pub fn new() -> Self {
        Self { secret: EphemeralSecret::random_from_rng(OsRng), nonce: random() }
    }

    pub fn public(&self) -> Bytes {
        Bytes(PublicKey::from(&self.secret).to_bytes())
    }

    pub fn nonce(&self) -> Bytes {
        Bytes(self.nonce)
    }

    /// The computer's end.
    pub fn agree(self, hello: &Hello, reply: &Reply, reveal: &Reveal, pairing: Option<&[u8]>) -> io::Result<Agreed> {
        let (to_phone, to_computer, code) = self.derive(&hello.key, hello, reply, reveal, pairing)?;
        Ok(Agreed { channel: Channel::new(to_phone, to_computer), code })
    }

    /// The phone's end; here for the tests, which play the phone.
    pub fn agree_as_phone(self, hello: &Hello, reply: &Reply, reveal: &Reveal, pairing: Option<&[u8]>) -> io::Result<Agreed> {
        let (to_phone, to_computer, code) = self.derive(&reply.key, hello, reply, reveal, pairing)?;
        Ok(Agreed { channel: Channel::new(to_computer, to_phone), code })
    }

    fn derive(self, theirs: &Bytes, hello: &Hello, reply: &Reply, reveal: &Reveal, pairing: Option<&[u8]>) -> io::Result<([u8; 32], [u8; 32], String)> {
        let shared = self.secret.diffie_hellman(&PublicKey::from(theirs.0));
        if !shared.was_contributory() {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "a key that is no key"));
        }
        let mut said = Sha256::new();
        said.update(b"nasti-link-1");
        for id in [&hello.id, &reply.id] {
            said.update((id.len() as u32).to_be_bytes());
            said.update(id.as_bytes());
        }
        for part in [&hello.key, &reply.key, &reveal.nonce, &reply.nonce] {
            said.update(part.0);
        }
        let mut material = shared.as_bytes().to_vec();
        material.extend_from_slice(pairing.unwrap_or_default());
        let keys = Hkdf::<Sha256>::new(Some(&said.finalize()), &material);
        let (mut to_phone, mut to_computer, mut code) = ([0; 32], [0; 32], [0; 4]);
        keys.expand(b"to phone", &mut to_phone).expect("a short key");
        keys.expand(b"to computer", &mut to_computer).expect("a short key");
        keys.expand(b"code", &mut code).expect("a short code");
        Ok((to_phone, to_computer, format!("{:06}", u32::from_be_bytes(code) % 1_000_000)))
    }
}

/// Encrypts one direction. Messages are numbered: none can be left out, repeated or moved.
pub struct Sealer {
    cipher: ChaCha20Poly1305,
    number: u64,
}

pub struct Opener(Sealer);

pub struct Channel {
    sealer: Sealer,
    opener: Opener,
}

impl Sealer {
    fn new(key: [u8; 32]) -> Self {
        Self { cipher: ChaCha20Poly1305::new(&key.into()), number: 0 }
    }

    fn nonce(&mut self) -> Nonce {
        let mut nonce = [0; 12];
        nonce[4..].copy_from_slice(&self.number.to_le_bytes());
        self.number += 1;
        nonce.into()
    }

    pub fn seal(&mut self, message: &Value) -> Vec<u8> {
        let nonce = self.nonce();
        self.cipher.encrypt(&nonce, message.to_string().as_bytes()).expect("a message of ordinary size")
    }
}

impl Opener {
    pub fn open(&mut self, body: &[u8]) -> Option<Value> {
        let nonce = self.0.nonce();
        serde_json::from_slice(&self.0.cipher.decrypt(&nonce, body).ok()?).ok()
    }
}

impl Channel {
    fn new(out: [u8; 32], back: [u8; 32]) -> Self {
        Self { sealer: Sealer::new(out), opener: Opener(Sealer::new(back)) }
    }
    pub fn seal(&mut self, message: &Value) -> Vec<u8> {
        self.sealer.seal(message)
    }
    pub fn open(&mut self, body: &[u8]) -> Option<Value> {
        self.opener.open(body)
    }
    pub fn split(self) -> (Opener, Sealer) {
        (self.opener, self.sealer)
    }
}

pub async fn read(stream: &mut (impl AsyncRead + Unpin)) -> io::Result<Vec<u8>> {
    let length = stream.read_u32().await?;
    if length > LARGEST {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "too long"));
    }
    let mut body = vec![0; length as usize];
    stream.read_exact(&mut body).await?;
    Ok(body)
}

pub async fn write(stream: &mut (impl AsyncWrite + Unpin), body: &[u8]) -> io::Result<()> {
    let mut message = (body.len() as u32).to_be_bytes().to_vec();
    message.extend_from_slice(body);
    stream.write_all(&message).await
}

pub async fn read_json<T: DeserializeOwned>(stream: &mut (impl AsyncRead + Unpin)) -> io::Result<T> {
    Ok(serde_json::from_slice(&read(stream).await?)?)
}

pub async fn write_json(stream: &mut (impl AsyncWrite + Unpin), value: &impl Serialize) -> io::Result<()> {
    write(stream, &serde_json::to_vec(value)?).await
}
