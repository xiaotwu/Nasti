//! The phone's link to this Mac (decision D36), off until it is turned on in Settings. The interface
//! keeps the queue, so it answers what the phone asks for and says what plays; this only carries both.
use crate::host_messages::HostError;
use nasti_link::{Config, Device, Event, Link};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Emitter, Manager, State};
use tokio::sync::{mpsc, Mutex};

const EVENT: &str = "phone-link";

pub(crate) struct PhoneLink {
    folder: PathBuf,
    running: Mutex<Option<Link>>,
}

/// `Event` as the interface gets it.
#[derive(Clone, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
enum Told {
    Pairing { name: String, code: String },
    PairingOver,
    Connected { count: usize },
    Message { message: Value },
}

impl From<Event> for Told {
    fn from(event: Event) -> Self {
        match event {
            Event::Pairing { name, code } => Self::Pairing { name, code },
            Event::PairingOver => Self::PairingOver,
            Event::Connected(count) => Self::Connected { count },
            Event::Message(message) => Self::Message { message },
        }
    }
}

#[derive(Deserialize)]
pub struct EnableArgs {
    enabled: bool,
}

#[derive(Deserialize)]
pub struct AnswerArgs {
    allow: bool,
}

#[derive(Deserialize)]
pub struct ForgetArgs {
    id: String,
}

pub(crate) fn setup(app: &AppHandle, data: &Path) {
    app.manage(PhoneLink { folder: data.to_owned(), running: Mutex::default() });
}

/// This Mac as phones remember it, made up once.
fn identity(folder: &Path) -> std::io::Result<String> {
    let file = folder.join("link-id");
    match std::fs::read_to_string(&file) {
        Ok(id) if !id.trim().is_empty() => Ok(id.trim().to_owned()),
        _ => {
            let id = nasti_link::new_id();
            std::fs::write(file, &id)?;
            Ok(id)
        }
    }
}

/// The name in System Settings → General → Sharing.
fn computer_name() -> String {
    std::process::Command::new("/usr/sbin/scutil")
        .args(["--get", "ComputerName"])
        .output()
        .ok()
        .and_then(|output| String::from_utf8(output.stdout).ok())
        .map(|name| name.trim().to_owned())
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| "Mac".into())
}

#[tauri::command]
pub(crate) async fn link_set_enabled(args: EnableArgs, app: AppHandle, link: State<'_, PhoneLink>) -> Result<(), HostError> {
    let mut running = link.running.lock().await;
    if !args.enabled {
        *running = None;
        return Ok(());
    }
    if running.is_some() {
        return Ok(());
    }
    let start = async {
        let config = Config { id: identity(&link.folder)?, name: computer_name(), store: link.folder.join("link-phones.json") };
        let (events, mut heard) = mpsc::unbounded_channel();
        let started = Link::start(config, events).await?;
        tauri::async_runtime::spawn(async move {
            while let Some(event) = heard.recv().await {
                let _ = app.emit(EVENT, Told::from(event));
            }
        });
        Ok::<_, std::io::Error>(started)
    };
    *running = Some(start.await.map_err(|error| format!("无法开启 iPhone 连接：{error}"))?);
    Ok(())
}

#[tauri::command]
pub(crate) async fn link_publish(args: Value, link: State<'_, PhoneLink>) -> Result<(), HostError> {
    if let (Some(link), true) = (link.running.lock().await.as_ref(), args.is_object()) {
        link.publish(args);
    }
    Ok(())
}

#[tauri::command]
pub(crate) async fn link_answer(args: AnswerArgs, link: State<'_, PhoneLink>) -> Result<(), HostError> {
    if let Some(link) = link.running.lock().await.as_ref() {
        link.answer(args.allow);
    }
    Ok(())
}

#[tauri::command]
pub(crate) async fn link_devices(link: State<'_, PhoneLink>) -> Result<Vec<Device>, HostError> {
    Ok(link.running.lock().await.as_ref().map(Link::devices).unwrap_or_default())
}

#[tauri::command]
pub(crate) async fn link_forget(args: ForgetArgs, link: State<'_, PhoneLink>) -> Result<(), HostError> {
    if let Some(link) = link.running.lock().await.as_ref() {
        link.forget(&args.id).map_err(|error| error.to_string())?;
    }
    Ok(())
}
