// Shared wire contract for the desktop host and browser preview.

export type ThemeVariant = "light" | "dark";
export type AtelierDisplayMode = "diamond-companion" | "wand-minimal" | "hidden";
export type CassetteStatusBadge = "song" | "mv" | "vault";
export type MediaMode = "audio" | "video";
export type PlaybackStatus = "idle" | "loading" | "ready" | "playing" | "paused" | "ended" | "error";

export interface ArtistRef {
  name: string;
  browseId?: string | null;
}

export interface AlbumRef {
  name: string;
  browseId?: string | null;
}

export interface TrackItem {
  videoId: string; // Stable media ID in the authorized catalog.
  mvVideoId?: string | null;
  mvTimelineAligned?: boolean;
  entryId?: string | null; // Identifies one occurrence within a playlist.
  title: string;
  artists: ArtistRef[];
  album?: AlbumRef | null;
  durationSec: number;
  thumbnailSquareUrl: string;
  thumbnailWideUrl?: string | null;
  isVaultDownloaded: boolean;
  isVaultVideoDownloaded?: boolean;
  loudnessDb?: number | null;
  trackNumber?: number | null;
  sourceName?: string | null;
  sourceUrl?: string | null;
  license?: string | null;
  licenseUrl?: string | null;
  audioUrl?: string | null;
  mvUrl?: string | null;
}

export interface PlaylistColumn {
  playlistId: string;
  columnIndex: number; // Physical column index, 0..8.
  codeName: string;
  title: string;
  subtitle?: string | null;
  isEditable: boolean;
  tracks: TrackItem[];
}

export interface WordTiming {
  word: string;
  startMs: number;
  endMs: number;
}

export interface LyricLine {
  startMs: number;
  endMs: number;
  text: string;
  translation?: string | null;
  words?: WordTiming[] | null;
  isBackgroundVocal?: boolean | null;
  duetSide?: "left" | "right" | null;
}

/** Where a track's lyrics came from (decision D7: LRCLIB first, YouTube Music as fallback). */
export type LyricsSource = "catalog" | "lrclib" | "netease" | "youtube-music";

export interface LyricsLookup {
  videoId: string;
  title: string;
  artist: string;
  album?: string | null;
  durationSec: number;
  /** Ask the sources again, ignoring saved results. */
  refresh?: boolean;
}

export interface LyricsResult {
  /** `null` when no source had lyrics for this track. */
  source: LyricsSource | null;
  /** Lines carry real timings; otherwise every line has startMs = endMs = 0 and is shown as plain text. */
  synced: boolean;
  /** The source knows this track has no vocals (e.g. most classical pieces). */
  instrumental: boolean;
  /** Credit line to show with the lyrics, e.g. "LRCLIB" or "Source: Musixmatch". */
  attribution?: string | null;
  lines: LyricLine[];
}

export interface PlaybackSpectrum {
  rms: number;
  subBass: number;
  midRange: number;
  highPresence: number;
  bars32: number[];
}

export interface PlaybackSnapshot {
  videoId: string | null;
  mode: MediaMode;
  status: PlaybackStatus;
  positionMs: number;
  durationMs: number;
  volume: number;
  error: string | null;
  spectrum: PlaybackSpectrum | null;
  /** Windows: the video item's picture, drawn by the interface (macOS draws it natively). */
  videoUrl?: string | null;
}

export interface PlaybackVideoFrame {
  x: number;
  y: number;
  width: number;
  height: number;
}

export interface PreparedPlayback {
  playback: PlaybackSnapshot;
  previous: PlaybackSnapshot;
}

export interface PlaybackOutput {
  id: string;
  name: string;
  kind: "builtin" | "headphones" | "display" | "speaker" | "other";
}

/** yt-dlp resolves YouTube streams; deno solves YouTube's player challenges for it. */
export interface MediaToolsStatus {
  ytDlp: boolean;
  deno: boolean;
}

export interface PlaybackOutputs {
  supported: boolean;
  selectedDeviceId: string | null;
  defaultDeviceId: string | null;
  devices: PlaybackOutput[];
}

export interface PlaybackController {
  /** `fadeOutMs` fades the current item before the new one starts; `fadeInMs` fades the new one in (decision D20). */
  playback_load(args: { videoId: string; mode: MediaMode; positionMs?: number; autoplay?: boolean; title?: string; artist?: string; fadeOutMs?: number; fadeInMs?: number }): Promise<PlaybackSnapshot>;
  playback_get_state(): Promise<PlaybackSnapshot>;
  playback_set_playing(args: { playing: boolean; fadeMs?: number }): Promise<PlaybackSnapshot>;
  /** Ramp the current item's level (0–1 of the set volume) over `durationMs`: an end-of-track fade. */
  playback_fade(args: { gain: number; durationMs: number }): Promise<PlaybackSnapshot>;
  /** Start a prepared audio item over the current one, fading one in and the other out (D20). */
  playback_crossfade(args: { switchId: number; durationMs: number }): Promise<PlaybackSnapshot>;
  /** Sound effects for everything played (D21): ten equaliser bands in dB (32 Hz … 16 kHz, ±12), wider stereo, night mode. */
  playback_set_sound(args: { gains: number[]; widen: boolean; night: boolean }): Promise<void>;
  playback_seek(args: { positionMs: number }): Promise<PlaybackSnapshot>;
  playback_set_volume(args: { volume: number }): Promise<PlaybackSnapshot>;
  playback_set_video_frame(args: { frame: PlaybackVideoFrame | null }): Promise<void>;
  playback_prepare(args: { switchId: number; videoId: string; mode: MediaMode; title?: string; artist?: string }): Promise<void>;
  playback_commit(args: { switchId: number; alignTime: boolean; positionMs: number; autoplay?: boolean }): Promise<PreparedPlayback>;
  playback_cancel_preparation(args: { switchId: number }): Promise<void>;
  /** Resolve a track ahead of time (the next in the queue), so it starts at once. Best effort. */
  playback_preload(args: { videoId: string }): Promise<void>;
  app_update_check(): Promise<AppUpdateStatus>;
  app_update_install(args: AppUpdateInstallArgs): Promise<void>;
  media_tools_status(): Promise<MediaToolsStatus>;
}

export interface AuthorizedCatalog {
  tracks: TrackItem[];
  playlists: { id: string; title: string; subtitle?: string; videoIds: string[] }[];
  lyrics: Record<string, LyricLine[]>;
}

export interface SearchResults {
  songs: TrackItem[];
  videos: TrackItem[];
  playlists: PlaylistColumn[];
}

export interface ArchiveSearchResult {
  title: string;
  artist: string;
  license: string;
  licenseUrl: string;
  sourceUrl: string;
  trackCount: number;
  matchingTrack: { videoId: string; title: string; artist: string } | null;
}

export interface StorageStats {
  usedBytes: number;
  limitBytes: number;
  trackCount: number;
}

export interface VaultItem {
  track: TrackItem;
  bytes: number;
}

export interface PlaylistImportPreview {
  sourceId: string;
  title: string;
  tracks: { sourceIndex: number; track: TrackItem; imported: boolean }[];
}

export interface PlaylistRemoval {
  playlistId: string;
  entries: {
    entryId: string;
    videoId: string;
    sourceIndex: number | null;
    index: number;
    previousId: string | null;
    nextId: string | null;
  }[];
}

export interface NastiIpcContract extends PlaybackController {
  playback_list_outputs(): Promise<PlaybackOutputs>;
  playback_set_output(args: { deviceId: string | null }): Promise<PlaybackOutputs>;
  catalog_fetch_columns(): Promise<PlaylistColumn[]>;
  catalog_import_playlist_url(args: { urlOrId: string; targetColumn?: number }): Promise<PlaylistColumn>;
  catalog_preview_playlist(args: { urlOrId: string }): Promise<PlaylistImportPreview>;
  catalog_apply_playlist_import(args: { sourceId: string; sourceIndex?: number }): Promise<PlaylistImportPreview>;
  catalog_search(args: { query: string; filter: "all" | "songs" | "videos" | "playlists" }): Promise<SearchResults>;
  catalog_search_archive(args: { query: string }): Promise<ArchiveSearchResult[]>;
  playlist_add_track(args: { playlistId: string; videoId: string }): Promise<{ entryId: string }>;
  playlist_remove_track(args: { playlistId: string; entryId: string }): Promise<boolean>;
  playlist_remove_entries(args: { playlistId: string; entryIds: string[] }): Promise<PlaylistRemoval>;
  playlist_restore_entries(args: { removal: PlaylistRemoval }): Promise<void>;
  vault_download_track(args: { videoId: string; downloadMv: boolean }): Promise<TrackItem>;
  vault_remove_track(args: { videoId: string }): Promise<boolean>;
  vault_get_storage_stats(): Promise<StorageStats>;
  vault_list_tracks(): Promise<VaultItem[]>;
  vault_set_storage_limit(args: { limitBytes: number }): Promise<void>;
  lyrics_lookup(args: LyricsLookup): Promise<LyricsResult>;
}

export interface AppUpdateStatus {
  currentVersion: string;
  availableVersion?: string | null;
}

export interface AppUpdateInstallArgs {
  version: string;
}

export type YoutubePrivacy = "private" | "public" | "unlisted";

export interface YoutubeStatus {
  canConnect: boolean;
  connected: boolean;
  channelId?: string | null;
  /** The signed-in channel's name and avatar, once known. */
  channelTitle?: string | null;
  avatarUrl?: string | null;
}

export interface YoutubePlaylistSummary {
  id: string;
  title: string;
  description: string;
  privacy: YoutubePrivacy;
  canEdit: boolean;
}

export interface YoutubePlaylistItem {
  entryId: string;
  videoId: string;
  title: string;
  artist: string;
  position: number;
}

export interface YoutubePlaylist extends YoutubePlaylistSummary {
  items: YoutubePlaylistItem[];
  importedAt?: number | null;
}

export type YoutubeRequest =
  | { action: "status" }
  | { action: "configure"; json: string }
  | { action: "sync" }
  | { action: "cached"; playlistId: string }
  | { action: "connect" }
  | { action: "openPolicy"; page: "privacy" | "nastiTerms" | "youtubeTerms" | "googlePermissions" }
  | { action: "disconnect" }
  | { action: "mine" }
  | { action: "imported" }
  | { action: "import"; reference: string }
  | { action: "load"; playlistId: string }
  | { action: "forget"; playlistId: string }
  | { action: "create"; title: string; description: string; privacy: YoutubePrivacy }
  | { action: "update"; playlistId: string; title: string; description: string; privacy: YoutubePrivacy }
  | { action: "add"; playlistId: string; reference: string }
  | { action: "remove"; playlistId: string; entryId: string }
  | { action: "move"; playlistId: string; entryId: string; position: number }
  | { action: "delete"; playlistId: string };

export type YoutubeReply =
  | { kind: "status"; value: YoutubeStatus }
  | { kind: "lists"; value: YoutubePlaylistSummary[] }
  | { kind: "playlist"; value: YoutubePlaylist }
  | { kind: "done" };
