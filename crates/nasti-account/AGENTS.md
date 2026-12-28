# AGENTS.md — `nasti-account` (Google account and YouTube playlists)

Rust crate shared by the desktop and iOS hosts.

```
src/oauth.rs     Google sign-in and the saved grant. Desktop: system browser, loopback. Apps: `begin_sign_in`
                 gives the page for the host's own browser window, `finish_sign_in` takes its last address
src/service.rs   reading, syncing and editing the account's playlists
src/language.rs  the interface language, for messages and the sign-in page
```

- The publisher's client comes from the build environment (`NASTI_APP_YOUTUBE_CLIENT_ID/SECRET`); never commit or print it.
- The `test-server` feature replaces Google for tests; never enable it in a release.
- Every Chinese message needs an English version in `hosts/macos/src-tauri/src/host_messages.rs`; its tests check this crate too.

Verify with `cargo test -p nasti-account -p nasti`.
