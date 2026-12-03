# AGENTS.md — `hosts/macos` (macOS desktop host)

Tauri 2 app that ships Nasti on macOS: commands for the interface, native playback, sign-in, updates.

## Contents

```
src-tauri/src/catalog_commands.rs   library, search, lyrics, Vault, preload commands
src-tauri/src/youtube_commands.rs   Google account and YouTube playlist commands
src-tauri/src/youtube_oauth.rs      desktop OAuth (system browser, loopback, PKCE)
src-tauri/src/playback.rs           bridge to the native player
src-tauri/native/playback.m         AVPlayer, Now Playing / Control Center, outputs
src-tauri/src/app_update*.rs        update check and install
src-tauri/tauri.conf.json           window, bundle (only the empty catalog), CSP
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
