//! Loopback Range transport and bounded offline copies for registered media.
#[path = "../../../contracts/ipc-models.rs"]
pub mod models;

mod archive_media;
mod mp4_duration;
mod pipe;
mod vault;
mod youtube_media;
mod youtube_music;

pub use archive_media::{ArchiveMedia, ArchiveMediaError};
pub use pipe::{MediaPipe, MediaSource, PlaybackSource};
pub use vault::{Vault, VaultError};
pub use youtube_media::{
    media_tools, set_extractor, youtube_id, youtube_id_from_vault_key, youtube_vault_key, Extractor, YoutubeSearchHit,
    YoutubePublicPlaylist, YoutubeSearchResults, PUBLIC_PLAYLIST_LIMIT,
};
