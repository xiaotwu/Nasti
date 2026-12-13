//! Packs the built app into the installer and gives the executable its icon, version and manifest.
//!
//! `NASTI_SETUP_STAGE` names the directory to install (nasti.exe and its resources, laid out as
//! they are installed); `script/build_and_run.ps1` fills it. Without it the installer is built
//! with an empty payload, which it reports instead of installing (for `cargo check` and tests).
//! The version is the app's, read from `tauri.conf.json`.

fn main() {
    #[cfg(windows)]
    windows::main();
}

#[cfg(windows)]
mod windows {
    use std::fs::{self, File};
    use std::io::{BufWriter, Read, Write};
    use std::path::{Path, PathBuf};

    pub(super) const MAGIC: &[u8; 8] = b"NASTIPK1";

    pub(super) fn main() {
        println!("cargo:rerun-if-env-changed=NASTI_SETUP_STAGE");
        let manifest_dir = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
        let host = manifest_dir.join("../macos/src-tauri");
        let config = host.join("tauri.conf.json");
        println!("cargo:rerun-if-changed={}", config.display());
        let config: serde_json::Value =
            serde_json::from_slice(&fs::read(&config).expect("tauri.conf.json")).expect("tauri.conf.json is JSON");
        let version = config["version"].as_str().expect("tauri.conf.json version").to_owned();
        println!("cargo:rustc-env=NASTI_APP_VERSION={version}");

        let out = PathBuf::from(std::env::var("OUT_DIR").unwrap()).join("payload.bin");
        let stage = std::env::var_os("NASTI_SETUP_STAGE").map(PathBuf::from);
        pack(stage.as_deref(), &out);

        resources(&host.join("icons/icon.ico"), &version);
    }

    /// `MAGIC`, total uncompressed bytes (u64), file count (u32), then one Brotli stream of
    /// entries: path length (u32), UTF-8 path with `/` separators, size (u64), contents.
    fn pack(stage: Option<&Path>, out: &Path) {
        let mut files = Vec::new();
        if let Some(stage) = stage {
            println!("cargo:rerun-if-changed={}", stage.display());
            collect(stage, stage, &mut files);
            assert!(
                files.iter().any(|(name, _)| name == "nasti.exe"),
                "NASTI_SETUP_STAGE has no nasti.exe: {}",
                stage.display()
            );
        }
        files.sort();
        let total: u64 = files.iter().map(|(_, path)| fs::metadata(path).unwrap().len()).sum();
        let mut raw = Vec::with_capacity(total as usize + files.len() * 64);
        for (name, path) in &files {
            println!("cargo:rerun-if-changed={}", path.display());
            let mut contents = Vec::new();
            File::open(path).unwrap().read_to_end(&mut contents).unwrap();
            raw.extend_from_slice(&(name.len() as u32).to_le_bytes());
            raw.extend_from_slice(name.as_bytes());
            raw.extend_from_slice(&(contents.len() as u64).to_le_bytes());
            raw.extend_from_slice(&contents);
        }
        let mut writer = BufWriter::new(File::create(out).unwrap());
        writer.write_all(MAGIC).unwrap();
        writer.write_all(&total.to_le_bytes()).unwrap();
        writer.write_all(&(files.len() as u32).to_le_bytes()).unwrap();
        let release = std::env::var("PROFILE").as_deref() == Ok("release");
        let params = brotli::enc::BrotliEncoderParams {
            quality: if release { 11 } else { 5 },
            lgwin: 24,
            size_hint: raw.len(),
            ..Default::default()
        };
        brotli::BrotliCompress(&mut raw.as_slice(), &mut writer, &params).unwrap();
        writer.flush().unwrap();
    }

    fn collect(root: &Path, dir: &Path, files: &mut Vec<(String, PathBuf)>) {
        for entry in fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                collect(root, &path, files);
            } else {
                let name = path.strip_prefix(root).unwrap().to_str().expect("UTF-8 file names").replace('\\', "/");
                files.push((name, path));
            }
        }
    }

    fn resources(icon: &Path, version: &str) {
        println!("cargo:rerun-if-changed={}", icon.display());
        let numbers: Vec<u64> = version
            .split(['.', '-', '+'])
            .take(3)
            .map(|part| part.parse().unwrap_or(0))
            .collect();
        let packed = (numbers[0] << 48) | (numbers[1] << 32) | (numbers[2] << 16);
        let mut res = tauri_winres::WindowsResource::new();
        res.set_icon(icon.to_str().unwrap())
            .set("ProductName", "Nasti")
            .set("FileDescription", "Nasti Setup")
            .set("CompanyName", "Nasti")
            .set("LegalCopyright", "GPL-3.0-or-later")
            .set("OriginalFilename", "Nasti-x64-setup.exe")
            .set("ProductVersion", version)
            .set("FileVersion", version)
            .set_version_info(tauri_winres::VersionInfo::PRODUCTVERSION, packed)
            .set_version_info(tauri_winres::VersionInfo::FILEVERSION, packed)
            .set_manifest(MANIFEST);
        res.compile().expect("compile the installer resources");
    }

    const MANIFEST: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <assemblyIdentity type="win32" name="Nasti.Setup" version="1.0.0.0" processorArchitecture="amd64"/>
  <trustInfo xmlns="urn:schemas-microsoft-com:asm.v3">
    <security><requestedPrivileges><requestedExecutionLevel level="asInvoker" uiAccess="false"/></requestedPrivileges></security>
  </trustInfo>
  <compatibility xmlns="urn:schemas-microsoft-com:compatibility.v1">
    <application><supportedOS Id="{8e0f7a12-bfb3-4fe8-b9a5-48fd50a15a9a}"/></application>
  </compatibility>
  <application xmlns="urn:schemas-microsoft-com:asm.v3">
    <windowsSettings>
      <dpiAwareness xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">PerMonitorV2</dpiAwareness>
      <activeCodePage xmlns="http://schemas.microsoft.com/SMI/2019/WindowsSettings">UTF-8</activeCodePage>
    </windowsSettings>
  </application>
  <dependency>
    <dependentAssembly>
      <assemblyIdentity type="win32" name="Microsoft.Windows.Common-Controls" version="6.0.0.0" processorArchitecture="*" publicKeyToken="6595b64144ccf1df" language="*"/>
    </dependentAssembly>
  </dependency>
</assembly>
"#;
}
