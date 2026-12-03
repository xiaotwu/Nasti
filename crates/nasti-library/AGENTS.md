# AGENTS.md — `nasti-library` (library data and services)

Rust crate behind the desktop host: what is in the library and the services that describe tracks.

## Contents

```
src/catalog.rs        bundled catalog (assets/authorized-media/catalog.json; empty in releases)
src/archive.rs        Internet Archive recordings
src/library.rs        SQLite library: playlists, entries, YouTube media records (schema: contracts/schema.sql)
src/youtube.rs        YouTube Data API client: playlists, edits, search fallback
src/youtube_store.rs  saved YouTube playlist snapshots per account
src/lyrics.rs         lyrics lookup: LRCLIB, then YouTube Music, then NetEase Cloud Music (D7, D13)
```

## Rules

- Wire types come from `contracts/ipc-models.rs`; storage follows `contracts/schema.sql`.
- Only titles, artists, album and duration leave the machine for lyrics matching; never account data.

## Verify

```bash
cargo test -p nasti-library
```
