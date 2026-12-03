// User-level actions shared by the top bar, player, archive and keyboard shortcuts.
import { library } from "../state/library.svelte";
import { playback } from "../state/playback.svelte";
import { ui } from "../state/ui.svelte";
import type { TrackItem } from "../ipc/backend";

/** Play the selected track of the current column, with that playlist as the queue. */
export async function playSelected(): Promise<void> {
  if (library.selected && library.current) await playback.play(library.selected, library.current.tracks);
}

export async function skip(delta: 1 | -1): Promise<void> {
  await (delta > 0 ? playback.next() : playback.previous());
}

/** Open the detail page for `track`; by default the playing track, else the archive selection. */
export function openDetail(track: TrackItem | null = playback.track ?? library.selected): void {
  if (!track) return;
  ui.detailTrack = track;
  ui.go("detail");
}

export function back(): void {
  ui.go("home");
}
