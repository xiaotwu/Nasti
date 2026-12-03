// Lyrics per track, cached for the session. One request at a time per track; a failed lookup
// stays failed until `retry` (the detail page shows the retry button).
import type { LyricsResult, TrackItem } from "../ipc/backend";
import { backend } from "./backend";
import { playback } from "./playback.svelte";

export type LyricsState =
  | { status: "loading" }
  | { status: "error" }
  | { status: "done"; result: LyricsResult };

class Lyrics {
  private entries = $state<Record<string, LyricsState>>({});

  for(track: TrackItem | null): LyricsState | null {
    if (!track) return null;
    const entry = this.entries[track.videoId];
    if (!entry) queueMicrotask(() => void this.load(track));
    return entry ?? { status: "loading" };
  }

  /** Ask the sources again, ignoring saved lyrics (a failed lookup, or wrong or missing lyrics). */
  retry(track: TrackItem): void {
    void this.load(track, true);
  }

  private playingLength(track: TrackItem): number {
    const snapshot = playback.snapshot;
    return snapshot.videoId === track.videoId && snapshot.durationMs > 0 ? Math.round(snapshot.durationMs / 1000) : 0;
  }

  private async load(track: TrackItem, force = false): Promise<void> {
    const current = this.entries[track.videoId];
    if (current && (current.status === "loading" || (current.status === "done" && !force))) return;
    this.entries[track.videoId] = { status: "loading" };
    try {
      const result = await backend().lyrics({
        videoId: track.videoId,
        title: track.title,
        artist: track.artists.map(artist => artist.name).join(", "),
        album: track.album?.name ?? null,
        // Playlist entries often lack a length; the player knows it once the track is loaded,
        // and a known length lets the search-based sources tell recordings apart.
        durationSec: track.durationSec || this.playingLength(track),
        refresh: force,
      });
      this.entries[track.videoId] = { status: "done", result };
    } catch {
      this.entries[track.videoId] = { status: "error" };
    }
  }
}

export const lyrics = new Lyrics();
