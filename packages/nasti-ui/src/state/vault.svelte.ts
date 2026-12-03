// Offline Vault (design §13). The list and usage come from the host; "downloaded" for any track
// is answered from here so every page agrees right after a download or removal.
import type { StorageStats, TrackItem, VaultItem } from "../ipc/backend";
import { backend } from "./backend";
import { ui } from "./ui.svelte";
import { t } from "../i18n";

export const MIB = 1024 ** 2;
export const MAX_LIMIT = 2048 * MIB;

class Vault {
  stats = $state<StorageStats | null>(null);
  items = $state<VaultItem[]>([]);
  /** videoId → "audio" | "video" while a download runs. */
  downloading = $state<Record<string, "audio" | "video">>({});
  error = $state<string | null>(null);

  private ids = $derived(new Set(this.items.map(item => item.track.videoId)));
  private withVideo = $derived(new Set(this.items.filter(item => item.track.isVaultVideoDownloaded).map(item => item.track.videoId)));

  has(track: TrackItem | null): boolean { return Boolean(track && this.ids.has(track.videoId)); }
  hasVideo(track: TrackItem | null): boolean { return Boolean(track && this.withVideo.has(track.videoId)); }

  async refresh(): Promise<void> {
    try {
      const [stats, items] = await Promise.all([backend().vault.stats(), backend().vault.list()]);
      this.stats = stats;
      this.items = items;
    } catch (error) {
      this.error = String(error).replace(/^Error: /, "");
    }
  }

  async download(track: TrackItem, withVideo: boolean): Promise<void> {
    if (this.downloading[track.videoId]) return;
    this.error = null;
    this.downloading = { ...this.downloading, [track.videoId]: withVideo ? "video" : "audio" };
    try {
      await backend().vault.download(track.videoId, withVideo);
      ui.notice(t(`已下载《${track.title}》，可离线播放`, `“${track.title}” is downloaded for offline play`));
    } catch (error) {
      this.error = String(error).replace(/^Error: /, "");
      ui.notice(t(`《${track.title}》下载失败：${this.error}`, `Couldn’t download “${track.title}”: ${this.error}`), "error");
    } finally {
      const { [track.videoId]: _, ...rest } = this.downloading;
      this.downloading = rest;
      await this.refresh();
    }
  }

  /** Removes the offline copy only; playlists keep the track (and current playback continues). */
  async remove(videoId: string): Promise<void> {
    this.error = null;
    try { await backend().vault.remove(videoId); }
    catch (error) {
      this.error = String(error).replace(/^Error: /, "");
      ui.notice(this.error, "error");
    }
    await this.refresh();
  }

  /** Returns an error message when the host refuses (e.g. below what is stored). */
  async setLimit(bytes: number): Promise<string | null> {
    try {
      await backend().vault.setLimit(bytes);
      await this.refresh();
      return null;
    } catch (error) {
      return String(error).replace(/^Error: /, "");
    }
  }
}

export const vault = new Vault();

export function mib(bytes: number): string {
  const value = bytes / MIB;
  return value >= 100 ? value.toFixed(0) : value.toFixed(1);
}
