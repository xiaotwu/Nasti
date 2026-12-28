import type {
  AppUpdateStatus, LyricsLookup, LyricsResult, MediaMode, MediaToolsStatus, PlaybackOutputs, PlaybackSnapshot, PlaybackVideoFrame, PlaylistColumn,
  PreparedPlayback, SearchResults, StorageStats, TrackItem, VaultItem, YoutubeStatus,
} from "../../../../contracts/ipc-commands";

export type {
  LyricLine, LyricsResult, MediaToolsStatus, PlaybackVideoFrame, StorageStats, VaultItem, PlaybackOutput, PlaybackOutputs, PlaybackSnapshot, PlaylistColumn, SearchResults, TrackItem, YoutubeStatus,
} from "../../../../contracts/ipc-commands";

/**
 * Everything the UI needs from the host. Two implementations share this shape:
 * `desktop` (Tauri commands) and `preview` (browser, mock YouTube library).
 */
export interface PhoneDevice { id: string; name: string }

export type LinkEvent =
  | { kind: "pairing"; name: string; code: string }
  | { kind: "pairingOver" }
  | { kind: "connected"; count: number }
  | { kind: "message"; message: Record<string, unknown> };

/** The iPhone's link to this Mac (decision D36). */
export interface LinkBackend {
  setEnabled(enabled: boolean): Promise<void>;
  /** What plays, for every connected phone. */
  publish(state: object): Promise<void>;
  /** Whether the codes match and the phone may come in. */
  answer(allow: boolean): Promise<void>;
  devices(): Promise<PhoneDevice[]>;
  forget(id: string): Promise<void>;
  onEvent(handler: (event: LinkEvent) => void): Promise<() => void>;
}

export interface Backend {
  readonly kind: "desktop" | "preview";
  app: {
    /** The installed app's version (the bundle's, not this interface package's). */
    version(): Promise<string>;
    /** A newer signed release on GitHub, if any (`availableVersion`). */
    checkUpdate(): Promise<AppUpdateStatus>;
    /** Download, verify and install `version` in place, then restart. */
    installUpdate(version: string): Promise<void>;
  };
  account: {
    status(): Promise<YoutubeStatus>;
    connect(): Promise<void>;
    /** Fallback for builds without the publisher client (decision D9): use your own OAuth client JSON. */
    configure(json: string): Promise<void>;
    disconnect(): Promise<void>;
    /** Open Nasti's privacy policy or terms on the website, in the system browser. */
    openPolicy(page: "privacy" | "nastiTerms"): Promise<void>;
  };
  library: {
    /** Owned YouTube playlists and public subscriptions, one archive column each (decision D2). */
    columns(): Promise<PlaylistColumn[]>;
    /** Read a public playlist from a link or ID without saving it. No sign-in needed. */
    previewPlaylist(reference: string): Promise<PlaylistColumn>;
    /** Save a public playlist as a read-only subscription column. Requires sign-in. */
    subscribe(reference: string): Promise<void>;
    /** Re-read owned playlists and subscriptions from YouTube. */
    sync(): Promise<void>;
    /** Drop a subscription from this library; the playlist itself is untouched. */
    unsubscribe(playlistId: string): Promise<void>;
    /** A new private playlist on the account; resolves to its ID. */
    create(title: string): Promise<string>;
    rename(playlistId: string, title: string): Promise<void>;
    /** Deletes the playlist on YouTube. */
    remove(playlistId: string): Promise<void>;
    /** Appends to the end; resolves to the new entry's ID. */
    addTrack(playlistId: string, videoId: string): Promise<string>;
    removeEntry(playlistId: string, entryId: string): Promise<void>;
    /** Zero-based position within the playlist. */
    moveEntry(playlistId: string, entryId: string, position: number): Promise<void>;
  };
  /** Null where there is none (Windows, the browser preview). */
  link: LinkBackend | null;
  search(query: string, filter: "all" | "songs" | "videos" | "playlists"): Promise<SearchResults>;
  /** Offline copies kept by Nasti (design §13). Sizes are bytes of managed media files. */
  vault: {
    stats(): Promise<StorageStats>;
    list(): Promise<VaultItem[]>;
    /** Save the track's audio (and its music video when `withVideo`). Rejects when over the limit. */
    download(videoId: string, withVideo: boolean): Promise<TrackItem>;
    /** Remove the offline copy only; playlists keep the track. */
    remove(videoId: string): Promise<void>;
    /** Rejected when below what is already stored. */
    setLimit(bytes: number): Promise<void>;
  };
  /** The video to show for a track (decision D8): itself if it is a video, else a strict official-MV match. */
  musicVideo(track: TrackItem): Promise<string | null>;
  /** Lyrics for a track (decision D7). Rejects only when no source could be reached. */
  lyrics(lookup: LyricsLookup): Promise<LyricsResult>;
  playback: {
    /** Whether yt-dlp and deno, which YouTube playback needs, are installed. */
    tools(): Promise<MediaToolsStatus>;
    /** Decision D20: `fadeOutMs` fades the current item before the new one starts, `fadeInMs` the new one in. */
    load(args: { videoId: string; title?: string; artist?: string; positionMs?: number; autoplay?: boolean; fadeOutMs?: number; fadeInMs?: number }): Promise<PlaybackSnapshot>;
    state(): Promise<PlaybackSnapshot>;
    /** `fadeMs`: fade out before pausing, or in after resuming. */
    setPlaying(playing: boolean, fadeMs?: number): Promise<PlaybackSnapshot>;
    /** Ramp the current item to `gain` (0–1 of the volume) over `durationMs`: an end-of-track fade. */
    fade(gain: number, durationMs: number): Promise<PlaybackSnapshot>;
    /** Start the prepared audio item over the current one, crossfading the two. */
    crossfade(switchId: number, durationMs: number): Promise<PlaybackSnapshot>;
    /** Decision D21: sound effects for everything played. `gains`: ten bands in dB (32 Hz … 16 kHz). */
    setSound(sound: { gains: number[]; widen: boolean; night: boolean }): Promise<void>;
    seek(positionMs: number): Promise<PlaybackSnapshot>;
    setVolume(volume: number): Promise<PlaybackSnapshot>;
    /** Media switch (audio ⇄ music video): prepare off-screen, then commit to swap. */
    prepare(args: { switchId: number; videoId: string; mode: MediaMode; title?: string; artist?: string }): Promise<void>;
    commit(args: { switchId: number; alignTime: boolean; positionMs: number; autoplay: boolean }): Promise<PreparedPlayback>;
    cancelPreparation(switchId: number): Promise<void>;
    /** Resolve a track ahead of time (the next in the queue). Best effort. */
    preload(videoId: string): Promise<void>;
    /** Where the native video surface sits, in window CSS pixels; `null` hides it. */
    setVideoFrame(frame: PlaybackVideoFrame | null): Promise<void>;
    outputs(): Promise<PlaybackOutputs>;
    /** `null` follows the system output. */
    setOutput(deviceId: string | null): Promise<PlaybackOutputs>;
    /** Previous / next from Control Center, media keys or headphones. Returns an unsubscribe. */
    onRemoteSkip(handler: (direction: "next" | "previous") => void): Promise<() => void>;
  };
}

export const idlePlayback: PlaybackSnapshot = {
  videoId: null, mode: "audio", status: "idle", positionMs: 0, durationMs: 0, volume: 1, error: null, spectrum: null,
};
