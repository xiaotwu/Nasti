// Bridge to the 3D archive (contracts/scene-bridge.ts). When the scene is mounted it owns the
// selection and reports it back through `library`; without it, `library` steps on its own.
import type { ArchiveScene } from "@nasti/nasti-scene";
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
