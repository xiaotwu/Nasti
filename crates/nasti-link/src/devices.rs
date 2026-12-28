//! The phones that were let in, and the secret shared with each, in a file only this user can read.
use crate::{lock, wire::{parse, text}};
use serde::{Deserialize, Serialize};
use std::{fs, io::{self, Write}, path::PathBuf, sync::Mutex};

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Device {
    pub id: String,
    pub name: String,
}

#[derive(Clone, Serialize, Deserialize)]
struct Paired {
    id: String,
    name: String,
    key: String,
}

pub(crate) struct Devices {
    file: PathBuf,
    paired: Mutex<Vec<Paired>>,
}

impl Devices {
    pub(crate) fn open(file: PathBuf) -> io::Result<Self> {
        let paired = match fs::read(&file) {
            // A file that cannot be read any more costs pairing again, not the whole link.
            Ok(saved) => serde_json::from_slice(&saved).unwrap_or_default(),
            Err(error) if error.kind() == io::ErrorKind::NotFound => vec![],
            Err(error) => return Err(error),
        };
        Ok(Self { file, paired: Mutex::new(paired) })
    }

    pub(crate) fn list(&self) -> Vec<Device> {
        lock(&self.paired).iter().map(|phone| Device { id: phone.id.clone(), name: phone.name.clone() }).collect()
    }

    pub(crate) fn key(&self, id: &str) -> Option<Vec<u8>> {
        lock(&self.paired).iter().find(|phone| phone.id == id).and_then(|phone| parse(&phone.key)).map(Vec::from)
    }

    pub(crate) fn remember(&self, id: &str, name: &str, key: &[u8; 32]) -> io::Result<()> {
        self.change(|paired| {
            paired.retain(|phone| phone.id != id);
            paired.push(Paired { id: id.into(), name: name.into(), key: text(key) });
        })
    }

    pub(crate) fn forget(&self, id: &str) -> io::Result<()> {
        self.change(|paired| paired.retain(|phone| phone.id != id))
    }

    fn change(&self, edit: impl FnOnce(&mut Vec<Paired>)) -> io::Result<()> {
        let mut paired = lock(&self.paired);
        let mut next = paired.clone();
        edit(&mut next);
        let pending = self.file.with_extension("pending");
        let mut options = fs::OpenOptions::new();
        options.write(true).create(true).truncate(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        let mut file = options.open(&pending)?;
        file.write_all(&serde_json::to_vec(&next)?)?;
        file.sync_all()?;
        fs::rename(&pending, &self.file)?;
        *paired = next;
        Ok(())
    }
}
