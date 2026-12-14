# AGENTS.md — `nasti-media` (playback media, Vault, YouTube Music)

Rust crate that turns a track into something the native player can open.

## Contents

```
src/pipe.rs           local Range proxy (127.0.0.1, /media/<token>/<session>): Vault copy first,
                      else the YouTube stream; renews expired or failed addresses mid-play
src/youtube_media.rs  yt-dlp extraction, stream cache and preload, public playlist preview
src/youtube_music.rs  YouTube Music search (InnerTube WEB_REMIX) and official-MV lookup (artist videos D22, search D8)
src/vault.rs          offline copies, storage limit, atomic downloads
src/archive_media.rs  Internet Archive media
```

## Rules

- A local Vault copy always plays before any network source.
- yt-dlp runs with `--ignore-config`; new stream addresses may open only after a few seconds
  (`available_at`), so probes wait rather than fail.

## Verify

```bash
cargo test -p nasti-media
cargo test -p nasti-media -- --ignored   # live YouTube checks
```
