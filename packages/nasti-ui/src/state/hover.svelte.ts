// The archive cassette under the mouse (reported by the 3D scene), for the hover hero card.
import type { PlaylistColumn, TrackItem } from "../ipc/backend";
import { library } from "./library.svelte";

export interface HoveredTrack {
  track: TrackItem;
  column: PlaylistColumn;
  index: number;
  /** Pointer position when the cassette came under it (window CSS pixels). */
  x: number;
  y: number;
}

class Hover {
  private raw = $state<{ playlistId: string; trackIndex: number; clientX: number; clientY: number } | null>(null);

  current = $derived.by<HoveredTrack | null>(() => {
    const raw = this.raw;
    if (!raw) return null;
    const column = library.columns.find(list => list.playlistId === raw.playlistId);
    const track = column?.tracks[raw.trackIndex];
    return column && track ? { track, column, index: raw.trackIndex, x: raw.clientX, y: raw.clientY } : null;
  });

  set(value: { playlistId: string; trackIndex: number; clientX: number; clientY: number } | null): void {
    this.raw = value;
  }
}

export const hover = new Hover();
