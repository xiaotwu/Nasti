# AGENTS.md — `hosts/macos` (desktop host: macOS and Windows 11)

Tauri 2 app that ships Nasti on macOS and on Windows 11 or later (x64): commands for the interface,
native playback, sign-in, updates. The directory keeps its name; platform code sits behind
`cfg(target_os)`.

## Contents

```
src-tauri/src/catalog_commands.rs   library, search, lyrics, Vault, preload commands
src-tauri/src/youtube_commands.rs   Google account and YouTube playlist commands
src-tauri/src/youtube_oauth.rs      desktop OAuth (system browser, loopback, PKCE)
src-tauri/src/playback.rs           bridge to the native player
src-tauri/native/playback.m         AVPlayer, Now Playing / Control Center, outputs
src-tauri/src/playback_windows/     Windows player: Symphonia decode, WASAPI output, sound, spectrum, SMTC
src-tauri/src/app_update*.rs        update check and install
src-tauri/tauri.conf.json           window, bundle (only the empty catalog), CSP
src-tauri/tauri.windows.conf.json   Windows overrides: frameless window, CSP, passive updates; no bundling
                                    (the installer is hosts/windows-setup)
```

## Rules

- Commands match `contracts/ipc-commands.ts`.
- The publisher OAuth client comes from the build environment
  (`NASTI_APP_YOUTUBE_CLIENT_ID/SECRET`); never commit or print it.
- Packaging, signing and releases follow `docs/RELEASE_FIDELITY_SPEC.md`.

## Verify

```bash
cargo test -p nasti
./script/build_and_run.sh --build
```

On Windows:

```powershell
cargo test -p nasti
.\script\build_and_run.ps1 -Build
```
