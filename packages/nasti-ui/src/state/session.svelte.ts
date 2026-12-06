// Decision D17: the listening session survives a restart. What was playing (which entry of which
// playlist, or a search result), and how far in, is saved while you listen; at the next launch the
// archive rests on it and the player shows it paused at that point. Nothing loads until you play.
import type { TrackItem } from "../ipc/backend";
import { focusArchiveOn } from "./archive";
import { library } from "./library.svelte";
import { playback } from "./playback.svelte";

const key = "nasti.session";
const saveEveryMs = 5000;

interface Saved {
  track: TrackItem;
  /** The playlist the entry belongs to; null for a track from search. */
  playlistId: string | null;
  positionMs: number;
  /** The length the player last reported (tracks from a playlist may not carry one). */
  durationMs?: number;
}

const entry = (track: TrackItem) => track.entryId ?? track.videoId;

function read(): Saved | null {
  try {
    const saved = JSON.parse(localStorage.getItem(key) ?? "null") as Saved | null;
    if (!saved?.track?.videoId || !Array.isArray(saved.track.artists)) return null;
    return {
      track: saved.track, playlistId: saved.playlistId ?? null,
      positionMs: Math.max(0, Number(saved.positionMs) || 0), durationMs: Math.max(0, Number(saved.durationMs) || 0),
    };
  } catch {
    return null;
  }
}

/** The playlist holding this exact entry (entries are unique to one playlist). */
function playlistOf(track: TrackItem): string | null {
  if (!track.entryId) return null;
  return library.columns.find(list => list.tracks.some(item => item.entryId === track.entryId))?.playlistId ?? null;
}

let lastSaved = 0;
let lastKey = "";
let savedPosition: number | null = null;

function save(track: TrackItem, positionMs: number, durationMs: number): void {
  const saved: Saved = { track: $state.snapshot(track), playlistId: playlistOf(track), positionMs, durationMs };
  localStorage.setItem(key, JSON.stringify(saved));
}

/** Saves the session as it changes: at once on a new track, a pause or a seek, otherwise every few seconds. */
export function watchSession(): void {
  $effect.root(() => {
    $effect(() => {
      const track = playback.track;
      const { status, positionMs, durationMs } = playback.snapshot;
      if (!track || status === "idle") return;
      // A finished track starts from the top next time; while loading, keep the position it will start at.
      const position = status === "ended" ? 0 : positionMs;
      const now = Date.now();
      const changeKey = `${entry(track)}|${status}`;
      const jumped = Math.abs(position - (savedPosition ?? position)) > saveEveryMs + 2000;
      if (changeKey !== lastKey || jumped || now - lastSaved >= saveEveryMs) {
        lastKey = changeKey;
        lastSaved = now;
        savedPosition = position;
        save(track, position, durationMs);
      }
    });
  });
}
let restored = false;

/** Once per launch, after the library first loads: put the last session back (paused). */
export function restoreSession(): void {
  if (restored) return;
  restored = true;
  if (playback.track) return; // something was already started
  const saved = read();
  if (!saved) return;
  if (saved.playlistId) {
    const column = library.columns.find(list => list.playlistId === saved.playlistId);
    const index = column?.tracks.findIndex(item => entry(item) === entry(saved.track)) ?? -1;
    // Removed from the playlist (or signed out): start fresh on the archive.
    if (!column || index < 0) return;
    playback.resume(column.tracks[index], column.tracks, saved.positionMs, saved.durationMs);
    focusArchiveOn(column.playlistId, index);
  } else {
    playback.resume(saved.track, [saved.track], saved.positionMs, saved.durationMs);
  }
}

/** Tests only: forget that this launch already restored. */
export function resetSessionForTest(): void {
  restored = false;
  lastSaved = 0;
  lastKey = "";
  savedPosition = null;
}
