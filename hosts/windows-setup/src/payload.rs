//! The app the installer carries (packed by build.rs) and how it is written to disk.

use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

static PAYLOAD: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/payload.bin"));
const MAGIC: &[u8; 8] = b"NASTIPK1";
const HEADER: usize = 8 + 8 + 4;
/// Suffixes of files left from an interrupted or locked replacement.
pub const NEW_SUFFIX: &str = ".nasti-new";
pub const OLD_SUFFIX: &str = ".nasti-old";

pub struct Summary {
    /// Uncompressed size of all files.
    pub bytes: u64,
    pub files: u32,
}

pub fn summary() -> Summary {
    if PAYLOAD.len() < HEADER || &PAYLOAD[..8] != MAGIC {
        return Summary { bytes: 0, files: 0 };
    }
    Summary {
        bytes: u64::from_le_bytes(PAYLOAD[8..16].try_into().unwrap()),
        files: u32::from_le_bytes(PAYLOAD[16..20].try_into().unwrap()),
    }
}

/// The installed paths (relative, `/`-separated), in payload order.
pub fn names() -> Result<Vec<String>, String> {
    let mut names = Vec::new();
    walk(|name, reader, size| {
        names.push(name.to_owned());
        io::copy(&mut reader.take(size), &mut io::sink()).map(|_| ())
    })?;
    Ok(names)
}

/// Write every file into `dir`, replacing what is there. `progress` receives the bytes written
/// so far. A file in use (such as a running nasti.exe) is moved aside first and removed later.
pub fn extract(dir: &Path, mut progress: impl FnMut(u64)) -> Result<Vec<PathBuf>, String> {
    let mut written = 0u64;
    let mut set_aside = Vec::new();
    walk(|name, reader, size| {
        let target = safe_join(dir, name)?;
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)?;
        }
        let fresh = with_suffix(&target, NEW_SUFFIX);
        {
            let mut file = File::create(&fresh)?;
            let mut remaining = size;
            let mut buffer = vec![0u8; 256 * 1024];
            while remaining > 0 {
                let chunk = remaining.min(buffer.len() as u64) as usize;
                reader.read_exact(&mut buffer[..chunk])?;
                file.write_all(&buffer[..chunk])?;
                remaining -= chunk as u64;
                written += chunk as u64;
                progress(written);
            }
            file.sync_all()?;
        }
        if let Some(old) = replace(&fresh, &target)? {
            set_aside.push(old);
        }
        Ok(())
    })?;
    Ok(set_aside)
}

/// Move `fresh` over `target`. When `target` cannot be overwritten (in use) it is renamed
/// first, which Windows allows for a running executable; that old copy is returned.
pub fn replace(fresh: &Path, target: &Path) -> io::Result<Option<PathBuf>> {
    if fs::rename(fresh, target).is_ok() {
        return Ok(None);
    }
    let mut old = with_suffix(target, OLD_SUFFIX);
    for n in 1.. {
        if !old.exists() || fs::remove_file(&old).is_ok() {
            break;
        }
        old = with_suffix(target, &format!("{OLD_SUFFIX}{n}"));
    }
    fs::rename(target, &old)?;
    fs::rename(fresh, target)?;
    Ok(Some(old))
}

pub fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(suffix);
    PathBuf::from(name)
}

fn safe_join(dir: &Path, name: &str) -> io::Result<PathBuf> {
    let mut path = dir.to_path_buf();
    for part in name.split('/') {
        if part.is_empty() || part == "." || part == ".." || part.contains(['\\', ':']) {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "bad path in payload"));
        }
        path.push(part);
    }
    Ok(path)
}

fn walk(mut each: impl FnMut(&str, &mut dyn Read, u64) -> io::Result<()>) -> Result<(), String> {
    let summary = summary();
    if summary.files == 0 {
        return Err("此安装程序不含 Nasti（开发构建）|This installer does not contain Nasti (development build)".into());
    }
    let corrupt = |_| "安装程序已损坏，请重新下载|The installer is damaged. Download it again".to_owned();
    let mut reader = brotli_decompressor::Decompressor::new(&PAYLOAD[HEADER..], 256 * 1024);
    for _ in 0..summary.files {
        let mut length = [0u8; 4];
        reader.read_exact(&mut length).map_err(corrupt)?;
        let mut name = vec![0u8; u32::from_le_bytes(length) as usize];
        reader.read_exact(&mut name).map_err(corrupt)?;
        let name = String::from_utf8(name).map_err(|_| corrupt(io::Error::from(io::ErrorKind::InvalidData)))?;
        let mut size = [0u8; 8];
        reader.read_exact(&mut size).map_err(corrupt)?;
        each(&name, &mut reader, u64::from_le_bytes(size)).map_err(|error| {
            if error.kind() == io::ErrorKind::InvalidData || error.kind() == io::ErrorKind::UnexpectedEof {
                corrupt(error)
            } else {
                format!("无法写入 {name}：{error}|Could not write {name}: {error}")
            }
        })?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn payload_paths_stay_inside_the_install_folder() {
        let dir = Path::new(r"C:\Nasti");
        assert_eq!(safe_join(dir, "authorized-media/catalog.json").unwrap(), dir.join(r"authorized-media\catalog.json"));
        for bad in ["../evil.exe", "a/../../b", "", "C:/x", r"a\b", "a//b"] {
            assert!(safe_join(dir, bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn replaces_a_file_that_is_in_use() {
        let dir = std::env::temp_dir().join(format!("nasti-setup-test-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let target = dir.join("app.bin");
        fs::write(&target, b"old").unwrap();
        // Hold the file open without sharing delete, as a running executable is.
        let held = File::open(&target).unwrap();
        let fresh = with_suffix(&target, NEW_SUFFIX);
        fs::write(&fresh, b"new").unwrap();
        let old = replace(&fresh, &target).unwrap();
        assert_eq!(fs::read(&target).unwrap(), b"new");
        drop(held);
        if let Some(old) = old {
            assert_eq!(fs::read(&old).unwrap(), b"old");
        }
        let _ = fs::remove_dir_all(&dir);
    }
}
