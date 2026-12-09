// Bridge to the 3D archive (contracts/scene-bridge.ts). When the scene is mounted it owns the
// selection and reports it back through `library`; without it, `library` steps on its own.
import type { ArchiveScene } from "@nasti/nasti-scene";
import type { TrackItem } from "../ipc/backend";
import { library } from "./library.svelte";
import { settings } from "./settings.svelte";

let scene: ArchiveScene | null = null;

export function attachScene(instance: ArchiveScene | null): void { scene = instance; }
export function activeScene(): ArchiveScene | null { return scene; }

export function stepArchive(playlists: number, tracks: number): void {
  if (scene) scene.stepArchive(playlists, tracks);
  else {
    if (playlists) library.stepColumn(playlists, settings.wrapPlaylists);
    if (tracks) library.stepTrack(tracks, settings.wrapTracks);
  }
}

export function focusArchive(column: number, track: number): void {
  const target = library.columns[column];
  if (scene && target) scene.focusTrack(target.columnIndex, track);
  else { library.column = column; library.track = track; }
}

/** A selection asked for before the scene showed these columns (e.g. the last session at
 *  launch); the scene host applies it once it has the columns. */
let pendingFocus: { playlistId: string; track: number } | null = null;

/** Rest the archive on `track` of a playlist, now or as soon as the scene has the columns. */
export function focusArchiveOn(playlistId: string, track: number): void {
  const column = library.indexOf(playlistId);
  if (column < 0) return;
  library.column = column;
  library.track = track;
  pendingFocus = { playlistId, track };
}

export function takePendingFocus(): { playlistId: string; track: number } | null {
  const focus = pendingFocus;
  pendingFocus = null;
  return focus;
}

/** Rest the archive on this exact entry (the playlist shown first, then any other). Returns
 *  false, leaving the archive alone, when the library does not hold it (e.g. a search result). */
export function focusArchiveOnEntry(track: TrackItem): boolean {
  const key = track.entryId ?? track.videoId;
  for (const column of [library.column, ...library.columns.keys()]) {
    const index = library.columns[column]?.tracks.findIndex(item => (item.entryId ?? item.videoId) === key) ?? -1;
    if (index >= 0) { focusArchive(column, index); return true; }
  }
  return false;
}
