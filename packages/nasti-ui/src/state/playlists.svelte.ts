// Playlist edits (design §15, §16 and step 7b): add, remove with undo, create, rename, delete,
// unsubscribe and refresh. Every call goes to YouTube through the backend, then the library
// re-reads its columns so the archive, overview and detail page all show the result.
import type { PlaylistColumn, TrackItem } from "../ipc/backend";
import { t } from "../i18n";
import { backend } from "./backend";
import { library } from "./library.svelte";
import { ui } from "./ui.svelte";
import { authFix, authProblem } from "./auth-problems";

/** One removed entry and where it sat, so undo can put it back (design §16). */
interface Removed {
  entryId: string;
  track: TrackItem;
  index: number;
  previousId: string | null;
  nextId: string | null;
}

export interface Removal {
  playlistId: string;
  title: string;
  entries: Removed[];
}

const UNDO_MS = 8000;

function reason(error: unknown): string {
  return error instanceof Error ? error.message : String(error);
}

class Playlists {
  /** Playlist IDs with a write in flight. */
  busy = $state<string[]>([]);
  /** The last removal, while it can still be undone. */
  undoable = $state<Removal | null>(null);
  private undoTimer: ReturnType<typeof setTimeout> | undefined;

  /** Your own playlists: the targets for "add to playlist". */
  editable = $derived<PlaylistColumn[]>(library.columns.filter(list => list.isEditable));

  isBusy(playlistId: string): boolean { return this.busy.includes(playlistId); }

  private async run<T>(playlistId: string, work: () => Promise<T>, failure: string): Promise<T | null> {
    this.busy = [...this.busy, playlistId];
    try {
      return await work();
    } catch (error) {
      const message = reason(error);
      // Sign-in problems come with their fix (update Nasti, or connect again and sync).
      const problem = authProblem(message);
      ui.notice(`${failure}：${message}`, "error", problem ? [authFix(problem, () => void this.sync())] : undefined);
      return null;
    } finally {
      this.busy = this.busy.filter(id => id !== playlistId);
      await library.refresh().catch(() => {});
    }
  }

  /** Design §15: append the track to the end of one of your playlists. */
  async add(list: PlaylistColumn, track: TrackItem): Promise<boolean> {
    const done = await this.run(list.playlistId, () => backend().library.addTrack(list.playlistId, track.videoId),
      t("加入歌单失败", "Couldn’t add to playlist"));
    if (done !== null) ui.notice(t(`已加入「${list.title}」`, `Added to “${list.title}”`));
    return done !== null;
  }

  /** Design §16: remove specific entries (one, or a batch); undo is offered for a short while. */
  async remove(list: PlaylistColumn, entryIds: string[]): Promise<boolean> {
    const order = list.tracks.map(track => track.entryId ?? "");
    const removing = new Set(entryIds);
    const entries: Removed[] = list.tracks.flatMap((track, index) => track.entryId && removing.has(track.entryId)
      ? [{ entryId: track.entryId, track, index, previousId: order[index - 1] || null, nextId: order[index + 1] || null }]
      : []);
    if (!entries.length) return false;
    const api = backend().library;
    const removed: Removed[] = [];
    await this.run(list.playlistId, async () => {
      for (const entry of entries) {
        await api.removeEntry(list.playlistId, entry.entryId);
        removed.push(entry);
      }
    }, t("移除失败", "Couldn’t remove"));
    if (!removed.length) return false;
    this.offerUndo({ playlistId: list.playlistId, title: list.title, entries: removed });
    return removed.length === entries.length;
  }

  private offerUndo(removal: Removal): void {
    clearTimeout(this.undoTimer);
    this.undoable = removal;
    this.undoTimer = setTimeout(() => { this.undoable = null; }, UNDO_MS);
  }

  dismissUndo(): void {
    clearTimeout(this.undoTimer);
    this.undoable = null;
  }

  /**
   * Put the removed entries back in their original relative order (design §16): between the
   * neighbours they had; next to the one neighbour still there; or, with both gone, at the
   * nearest position to the old index. Re-added entries get new IDs, so neighbours that were
   * themselves restored are followed through that mapping.
   */
  async undo(): Promise<void> {
    const removal = this.undoable;
    if (!removal) return;
    this.dismissUndo();
    const api = backend().library;
    await this.run(removal.playlistId, async () => {
      const renamed = new Map<string, string>();
      for (const entry of removal.entries) {
        const current = (await fetchColumns()).find(list => list.playlistId === removal.playlistId);
        if (!current) throw new Error(t("歌单已不存在", "The playlist no longer exists"));
        const ids = current.tracks.map(track => track.entryId);
        const at = (id: string | null) => (id ? ids.indexOf(renamed.get(id) ?? id) : -1);
        const before = at(entry.previousId);
        const after = at(entry.nextId);
        const position = before >= 0 ? before + 1 : after >= 0 ? after : Math.min(entry.index, ids.length);
        const added = await api.addTrack(removal.playlistId, entry.track.videoId);
        renamed.set(entry.entryId, added);
        if (position < ids.length) await api.moveEntry(removal.playlistId, added, position);
      }
    }, t("撤销失败", "Couldn’t undo"));
  }

  /** Create a private playlist; resolves to its ID. */
  async create(title: string): Promise<string | null> {
    const name = title.trim();
    if (!name) return null;
    return this.run("new", () => backend().library.create(name), t("新建歌单失败", "Couldn’t create the playlist"));
  }

  async rename(list: PlaylistColumn, title: string): Promise<boolean> {
    const name = title.trim();
    if (!name || name === list.title) return false;
    const done = await this.run(list.playlistId, () => backend().library.rename(list.playlistId, name),
      t("重命名失败", "Couldn’t rename"));
    return done !== null;
  }

  async delete(list: PlaylistColumn): Promise<boolean> {
    const done = await this.run(list.playlistId, () => backend().library.remove(list.playlistId),
      t("删除歌单失败", "Couldn’t delete the playlist"));
    if (done !== null) ui.notice(t(`已删除「${list.title}」`, `Deleted “${list.title}”`));
    return done !== null;
  }

  async unsubscribe(list: PlaylistColumn): Promise<boolean> {
    const done = await this.run(list.playlistId, () => backend().library.unsubscribe(list.playlistId),
      t("取消订阅失败", "Couldn’t unsubscribe"));
    if (done !== null) ui.notice(t(`已取消订阅「${list.title}」`, `Unsubscribed from “${list.title}”`));
    return done !== null;
  }

  /** Re-read everything from YouTube (owned playlists and subscriptions). */
  async sync({ quiet = false } = {}): Promise<void> {
    if (this.isBusy("sync")) return;
    const done = await this.run("sync", () => backend().library.sync(), t("同步失败", "Couldn’t sync"));
    if (done !== null && !quiet) ui.notice(t("歌单已与 YouTube 同步", "Playlists are up to date with YouTube"));
  }
}

/** The playlist as the backend has it now (undo works against fresh positions, not the UI copy). */
function fetchColumns(): Promise<PlaylistColumn[]> {
  return backend().library.columns();
}

export const playlists = new Playlists();
