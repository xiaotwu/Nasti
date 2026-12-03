import { untrack } from "svelte";
import type { PlaylistColumn, TrackItem } from "../ipc/backend";
import { backend } from "./backend";

class Library {
  columns = $state<PlaylistColumn[]>([]);
  loaded = $state(false);
  /** Index of the playlist column in the centre of the archive. */
  column = $state(0);
  /** Index of the selected (warm gold) track within that column. */
  track = $state(0);

  current = $derived<PlaylistColumn | null>(this.columns[this.column] ?? null);
  selected = $derived<TrackItem | null>(this.current?.tracks[this.track] ?? null);

  async refresh(): Promise<void> {
    // After an edit the archive stays on the same playlist and, where it can, the same track.
    // Untracked: an effect that calls refresh() must not come to depend on the columns it
    // replaces, or every refresh would schedule another.
    const { keepList, keepTrack } = untrack(() => ({
      keepList: this.current?.playlistId,
      keepTrack: this.selected ? (this.selected.entryId ?? this.selected.videoId) : null,
    }));
    this.columns = await backend().library.columns();
    this.loaded = true;
    const column = keepList ? this.columns.findIndex(list => list.playlistId === keepList) : -1;
    this.column = column >= 0 ? column : Math.min(this.column, Math.max(0, this.columns.length - 1));
    const track = column >= 0 && keepTrack
      ? (this.current?.tracks.findIndex(item => (item.entryId ?? item.videoId) === keepTrack) ?? -1) : -1;
    this.track = Math.max(0, track);
  }

  /** Index of a playlist by ID, or -1. */
  indexOf(playlistId: string): number {
    return this.columns.findIndex(list => list.playlistId === playlistId);
  }

  /** Each playlist remembers where its selection was, so switching away and back keeps your place. */
  private positions = new Map<string, number>();

  stepColumn(delta: number, wrap = true): void {
    const count = this.columns.length;
    if (!count) return;
    if (this.current) this.positions.set(this.current.playlistId, this.track);
    const next = this.column + delta;
    this.column = wrap ? (next + count) % count : Math.max(0, Math.min(count - 1, next));
    this.track = this.positions.get(this.columns[this.column].playlistId) ?? 0;
  }

  stepTrack(delta: number, wrap = true): void {
    const count = this.current?.tracks.length ?? 0;
    if (!count) return;
    const next = this.track + delta;
    this.track = wrap ? (next + count) % count : Math.max(0, Math.min(count - 1, next));
  }

  find(videoId: string): TrackItem | null {
    for (const column of this.columns) {
      const hit = column.tracks.find(track => track.videoId === videoId);
      if (hit) return hit;
    }
    return null;
  }
}

export const library = new Library();
