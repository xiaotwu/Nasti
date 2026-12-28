// The iPhone's link to this Mac (decision D36), off by default. A phone on the same network, once
// paired, sees what plays here, steers it, and can hand a song over. The host carries the messages
// (crates/nasti-link says what is in them); this decides what they do.
import type { LinkEvent, PhoneDevice, TrackItem } from "../ipc/backend";
import { t } from "../i18n";
import { backend } from "./backend";
import { library } from "./library.svelte";
import { playback } from "./playback.svelte";
import { ui } from "./ui.svelte";

const key = "nasti.phoneLink";
const text = (value: unknown, most = 500): string => (typeof value === "string" ? value.slice(0, most) : "");

/** A song as the phone describes it, or null if it is not one. */
export function songFrom(value: unknown): TrackItem | null {
  const song = value as Record<string, unknown> | null;
  const videoId = text(song?.videoId);
  if (!song || !/^[\w-]{11}$/.test(videoId)) return null;
  const artists = Array.isArray(song.artists) ? song.artists.map(name => text(name)).filter(Boolean) : [];
  const cover = text(song.thumbnailSquareUrl, 2000);
  const length = Number(song.durationSec);
  return {
    videoId, title: text(song.title) || videoId, artists: artists.map(name => ({ name, browseId: null })),
    album: text(song.album) ? { name: text(song.album), browseId: null } : null,
    durationSec: Number.isFinite(length) ? Math.max(0, Math.round(length)) : 0,
    thumbnailSquareUrl: cover.startsWith("https://") ? cover : `https://i.ytimg.com/vi/${videoId}/hqdefault.jpg`,
    isVaultDownloaded: false,
  } as TrackItem;
}

class PhoneLink {
  /** This computer can be linked at all. */
  available = $state(false);
  enabled = $state(false);
  /** A phone asks to be let in; its screen shows the same code. */
  asking = $state<{ name: string; code: string } | null>(null);
  answered = $state(false);
  connected = $state(0);
  devices = $state<PhoneDevice[]>([]);

  /** At launch: as it was left. */
  async restore(): Promise<void> {
    const link = backend().link;
    if (!link) return;
    this.available = true;
    await link.onEvent(event => this.hear(event));
    this.watch();
    if (localStorage.getItem(key) === "on") await this.set(true);
  }

  async set(on: boolean): Promise<void> {
    const link = backend().link;
    if (!link) return;
    try {
      await link.setEnabled(on);
      this.enabled = on;
      localStorage.setItem(key, on ? "on" : "off");
      if (!on) { this.asking = null; this.connected = 0; }
      else { this.publish(); await this.refresh(); }
    } catch (error) {
      ui.notice(String(error).replace(/^Error: /, ""), "error");
    }
  }

  async answer(allow: boolean): Promise<void> {
    this.answered = allow; // until the phone has said so too
    if (!allow) this.asking = null;
    await backend().link?.answer(allow);
  }

  async forget(id: string): Promise<void> {
    await backend().link?.forget(id);
    await this.refresh();
  }

  private async refresh(): Promise<void> { this.devices = await backend().link?.devices() ?? []; }

  private hear(event: LinkEvent): void {
    if (event.kind === "pairing") { this.asking = { name: event.name, code: event.code }; this.answered = false; }
    else if (event.kind === "pairingOver") { this.asking = null; void this.refresh(); }
    else if (event.kind === "connected") this.connected = event.count;
    else void this.obey(event.message);
  }

  async obey(message: Record<string, unknown>): Promise<void> {
    const at = Number(message.positionMs);
    const positionMs = Number.isFinite(at) ? Math.max(0, at) : 0;
    if (message.type === "take") {
      const song = songFrom(message.song);
      if (song) await this.take(song, text(message.playlistId), positionMs);
    } else if (message.type === "command") {
      if (message.action === "toggle") await playback.toggle();
      else if (message.action === "pause") { if (playback.playing) await playback.toggle(); }
      else if (message.action === "next") await playback.next();
      else if (message.action === "previous") await playback.previous();
      else if (message.action === "seek" && playback.snapshot.durationMs > 0) await playback.seek(positionMs / playback.snapshot.durationMs);
    }
  }

  /** Go on with the phone's song where it was: in the same playlist, if that is here too. */
  private async take(song: TrackItem, playlistId: string, positionMs: number): Promise<void> {
    const list = library.columns.find(column => column.playlistId === playlistId)?.tracks ?? [];
    const own = list.find(track => track.videoId === song.videoId);
    if (playback.playing) await playback.pauseHere().catch(() => {});
    playback.resume(own ?? song, own ? list : [song], positionMs, song.durationSec * 1000);
    await playback.toggle();
    ui.notice(t(`从 iPhone 继续播放《${song.title}》`, `Continuing “${song.title}” from the iPhone`));
  }

  private publish(): void {
    if (!this.enabled) return;
    const track = playback.track;
    const { positionMs, durationMs } = playback.snapshot;
    const list = track?.entryId ? library.columns.find(column => column.tracks.some(item => item.entryId === track.entryId)) : null;
    void backend().link?.publish({
      song: track && {
        videoId: track.videoId, title: track.title, artists: track.artists.map(artist => artist.name), album: track.album?.name ?? null,
        durationSec: track.durationSec, thumbnailSquareUrl: track.thumbnailSquareUrl,
      },
      playlistId: list?.playlistId ?? null, playing: playback.playing, positionMs: Math.round(positionMs), durationMs: Math.round(durationMs),
    }).catch(() => {});
  }

  /** The phone counts on by itself; it hears of a new song, a pause, a jump, and now and then the time. */
  private watch(): void {
    let last = "", from = 0, at = 0;
    $effect.root(() => {
      $effect(() => {
        const now = performance.now();
        const { positionMs, durationMs } = playback.snapshot;
        const state = `${playback.track?.entryId ?? playback.track?.videoId}|${playback.playing}|${durationMs}|${this.enabled}|${this.connected}`;
        const expected = from + (playback.playing ? now - at : 0);
        if (state === last && Math.abs(positionMs - expected) < 1500 && now - at < 10_000) return;
        [last, from, at] = [state, positionMs, now];
        this.publish();
      });
    });
  }
}

export const phoneLink = new PhoneLink();
