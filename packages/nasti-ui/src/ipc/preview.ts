// Browser preview backend: mock YouTube library and a clock-driven player (no audio).
import type { PlaybackOutputs, PlaybackSnapshot, PlaylistColumn, TrackItem } from "../../../../contracts/ipc-commands";
import { onlinePlaylists, onlineSongs, onlineVideos, previewChannel, previewColumns } from "../../fixtures/library";
import { playlistReference } from "../state/links";
import { previewLyrics } from "../../fixtures/lyrics";
import { idlePlayback, type Backend } from "./backend";
import pkg from "../../package.json";

const signedInKey = "nasti.preview.signedIn";
const subscriptionsKey = "nasti.preview.subscriptions";
const columnsKey = "nasti.preview.columns";
// A generated avatar for the mock account (fixtures stay free of real images).
const previewAvatar = "data:image/svg+xml," + encodeURIComponent(
  '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64"><defs><linearGradient id="g" x1="0" y1="0" x2="1" y2="1">'
  + '<stop offset="0" stop-color="#c9a25e"/><stop offset="1" stop-color="#6c8c7c"/></linearGradient></defs>'
  + '<rect width="64" height="64" fill="url(#g)"/><text x="32" y="41" font-family="sans-serif" font-size="26" font-weight="600" fill="#fff" text-anchor="middle">N</text></svg>');

class ClockPlayer {
  private snapshot: PlaybackSnapshot = { ...idlePlayback };
  private startedAt = 0;      // performance.now() when playback last resumed
  private startedFrom = 0;    // positionMs at that moment

  constructor(private readonly tracks: Map<string, TrackItem>) {}

  state(): PlaybackSnapshot {
    if (this.snapshot.status === "playing") {
      const position = this.startedFrom + (performance.now() - this.startedAt);
      if (position >= this.snapshot.durationMs) {
        this.snapshot = { ...this.snapshot, status: "ended", positionMs: this.snapshot.durationMs };
      } else this.snapshot = { ...this.snapshot, positionMs: position };
    }
    return { ...this.snapshot };
  }

  load(videoId: string, positionMs = 0, autoplay = true, mode: "audio" | "video" = "audio"): PlaybackSnapshot {
    // Preview music videos are "<videoId>-mv" and run a little longer than the song.
    const base = this.tracks.get(videoId.replace(/-mv$/, ""));
    if (!base) throw new Error(`Unknown preview track ${videoId}`);
    const durationSec = videoId.endsWith("-mv") ? base.durationSec + 15 : base.durationSec;
    this.snapshot = {
      ...this.snapshot, videoId, mode, status: autoplay ? "playing" : "paused",
      positionMs, durationMs: durationSec * 1000, error: null,
    };
    this.startedAt = performance.now();
    this.startedFrom = positionMs;
    return this.state();
  }

  setPlaying(playing: boolean): PlaybackSnapshot {
    const current = this.state();
    if (!current.videoId) return current;
    if (playing) {
      const from = current.status === "ended" ? 0 : current.positionMs;
      this.startedAt = performance.now();
      this.startedFrom = from;
      this.snapshot = { ...current, status: "playing", positionMs: from };
    } else this.snapshot = { ...current, status: "paused" };
    return this.state();
  }

  seek(positionMs: number): PlaybackSnapshot {
    // Like the desktop host (a u64), take only whole milliseconds.
    if (!Number.isInteger(positionMs) || positionMs < 0) throw new Error("播放位置无效");
    const current = this.state();
    const clamped = Math.max(0, Math.min(positionMs, current.durationMs));
    this.startedAt = performance.now();
    this.startedFrom = clamped;
    this.snapshot = { ...current, positionMs: clamped, status: current.status === "ended" ? "paused" : current.status };
    return this.state();
  }

  setVolume(volume: number): PlaybackSnapshot {
    this.snapshot = { ...this.state(), volume: Math.max(0, Math.min(1, volume)) };
    return this.state();
  }
}

export function previewBackend(): Backend {
  const allTracks = [
    ...previewColumns.flatMap(column => column.tracks), ...onlineSongs, ...onlineVideos,
    ...onlinePlaylists.flatMap(list => list.tracks),
  ];
  const tracks = new Map(allTracks.map(track => [track.videoId, track]));
  const player = new ClockPlayer(tracks);
  const signedIn = () => localStorage.getItem(signedInKey) === "1";
  let outputs: PlaybackOutputs = {
    supported: true, selectedDeviceId: null, defaultDeviceId: "builtin",
    devices: [
      { id: "builtin", name: "MacBook Pro 扬声器", kind: "builtin" },
      { id: "airpods", name: "AirPods Pro", kind: "headphones" },
      { id: "display", name: "Studio Display", kind: "display" },
    ],
  };
  const failedOnce = new Set<string>();
  type VaultState = { limit: number; items: Record<string, { audio: number; video: number }> };
  const vaultState = (): VaultState => JSON.parse(localStorage.getItem("nasti.preview.vault") ?? "null")
    ?? { limit: 256 * 1024 ** 2, items: {} };
  const saveVault = (state: VaultState) => localStorage.setItem("nasti.preview.vault", JSON.stringify(state));
  const used = (state: VaultState) => Object.values(state.items).reduce((sum, item) => sum + item.audio + item.video, 0);
  let candidate: { switchId: number; videoId: string; mode: "audio" | "video" } | null = null;
  const subscribed = (): string[] => JSON.parse(localStorage.getItem(subscriptionsKey) ?? "[]");
  // The fixture library, as edited in this browser (playlist edits, step 7b).
  const ownColumns = (): PlaylistColumn[] => JSON.parse(localStorage.getItem(columnsKey) ?? "null") ?? structuredClone(previewColumns);
  const saveColumns = (columns: PlaylistColumn[]) => localStorage.setItem(columnsKey, JSON.stringify(columns));
  const editList = (playlistId: string, edit: (list: TrackItem[]) => TrackItem[]): PlaylistColumn[] => ownColumns().map(list => {
    if (list.playlistId !== playlistId) return list;
    if (!list.isEditable) throw new Error("只能编辑自己的歌单");
    return { ...list, tracks: edit(list.tracks) };
  });
  const delay = <T>(value: T, ms = 120) => new Promise<T>(resolve => setTimeout(() => resolve(value), ms));
  const matches = (track: TrackItem, needle: string) =>
    `${track.title} ${track.artists.map(a => a.name).join(" ")} ${track.album?.name ?? ""}`.toLowerCase().includes(needle);
  const findPlaylist = (reference: string) => {
    const id = playlistReference(reference);
    if (!id) throw new Error("NOT_A_PLAYLIST");
    // Any well-formed link resolves in the preview; known IDs resolve to their own list.
    return onlinePlaylists.find(list => list.playlistId === id) ?? onlinePlaylists[0];
  };

  return {
    kind: "preview",
    app: {
      version: async () => pkg.version,
      checkUpdate: () => delay({ currentVersion: pkg.version, availableVersion: null }, 600),
      async installUpdate() { await delay(null); },
    },
    account: {
      status: () => delay({
        canConnect: true, connected: signedIn(), channelId: signedIn() ? previewChannel.channelId : null,
        channelTitle: signedIn() ? previewChannel.title : null, avatarUrl: signedIn() ? previewAvatar : null,
      }),
      async connect() { localStorage.setItem(signedInKey, "1"); await delay(null, 400); },
      async configure() { await delay(null); },
      async disconnect() { localStorage.removeItem(signedInKey); await delay(null); },
      async openPolicy(page) {
        window.open(`https://xiaotwu.github.io/Nasti/${page === "privacy" ? "privacy" : "terms"}.html`, "_blank", "noopener");
      },
    },
    library: {
      columns: () => delay(signedIn()
        ? structuredClone([...ownColumns(), ...onlinePlaylists.filter(list => subscribed().includes(list.playlistId))])
        : []),
      async sync() { await delay(null, 900); },
      async unsubscribe(playlistId) {
        localStorage.setItem(subscriptionsKey, JSON.stringify(subscribed().filter(id => id !== playlistId)));
        saveColumns(ownColumns().filter(list => list.playlistId !== playlistId));
        await delay(null, 300);
      },
      async create(title) {
        const columns = ownColumns();
        const index = Math.max(...columns.map(list => list.columnIndex), 9) + 1;
        const playlistId = `preview-list-${Date.now().toString(36)}`;
        // New playlists go after your own and before subscriptions, as YouTube lists them.
        const at = columns.findIndex(list => !list.isEditable);
        columns.splice(at < 0 ? columns.length : at, 0, {
          playlistId, columnIndex: index, codeName: `PL-${String(index + 1).padStart(2, "0")}`,
          title, subtitle: previewChannel.title, isEditable: true, tracks: [],
        });
        saveColumns(columns);
        return delay(playlistId, 500);
      },
      async rename(playlistId, title) {
        await delay(null, 400);
        saveColumns(ownColumns().map(list => (list.playlistId === playlistId ? { ...list, title } : list)));
      },
      async remove(playlistId) {
        await delay(null, 500);
        saveColumns(ownColumns().filter(list => list.playlistId !== playlistId));
      },
      async addTrack(playlistId, videoId) {
        const track = tracks.get(videoId);
        if (!track) throw new Error("无效的曲目 ID");
        const entryId = `entry-${Date.now().toString(36)}-${Math.random().toString(36).slice(2, 6)}`;
        await delay(null, 500);
        saveColumns(editList(playlistId, list => [...list, { ...track, entryId }]));
        return entryId;
      },
      async removeEntry(playlistId, entryId) {
        await delay(null, 350);
        saveColumns(editList(playlistId, list => {
          if (!list.some(track => track.entryId === entryId)) throw new Error("该条目已不在歌单中");
          return list.filter(track => track.entryId !== entryId);
        }));
      },
      async moveEntry(playlistId, entryId, position) {
        await delay(null, 250);
        saveColumns(editList(playlistId, list => {
          const from = list.findIndex(track => track.entryId === entryId);
          if (from < 0) throw new Error("该条目已不在歌单中");
          const next = [...list];
          const [moved] = next.splice(from, 1);
          next.splice(Math.max(0, Math.min(position, next.length)), 0, moved);
          return next;
        }));
      },
      previewPlaylist: async reference => delay(structuredClone(findPlaylist(reference)), 700),
      async subscribe(reference) {
        if (!signedIn()) throw new Error("SIGN_IN_REQUIRED");
        const id = findPlaylist(reference).playlistId;
        localStorage.setItem(subscriptionsKey, JSON.stringify([...new Set([...subscribed(), id])]));
        await delay(null, 500);
      },
    },
    vault: {
      async stats() {
        const state = vaultState();
        return delay({ usedBytes: used(state), limitBytes: state.limit, trackCount: Object.keys(state.items).length });
      },
      async list() {
        const state = vaultState();
        return delay(Object.entries(state.items).flatMap(([videoId, item]) => {
          const track = tracks.get(videoId);
          return track ? [{ track: { ...track, isVaultDownloaded: true, isVaultVideoDownloaded: item.video > 0 }, bytes: item.audio + item.video }] : [];
        }));
      },
      async download(videoId, withVideo) {
        const track = tracks.get(videoId);
        if (!track) throw new Error("无效的曲目 ID");
        const state = vaultState();
        const audio = track.durationSec * 16_000;            // ~128 kbps
        const video = withVideo ? track.durationSec * 80_000 : 0; // ~640 kbps
        const already = state.items[videoId];
        const extra = audio + video - (already ? already.audio + already.video : 0);
        await delay(null, 1600);
        if (used(state) + Math.max(0, extra) > state.limit) throw new Error("Vault 已达存储上限。可移除下载，或在设置中提高上限");
        state.items[videoId] = { audio, video: Math.max(video, already?.video ?? 0) };
        saveVault(state);
        return { ...track, isVaultDownloaded: true, isVaultVideoDownloaded: state.items[videoId].video > 0 };
      },
      async remove(videoId) {
        const state = vaultState();
        delete state.items[videoId];
        saveVault(state);
        await delay(null, 300);
      },
      async setLimit(bytes) {
        const state = vaultState();
        if (bytes > 2048 * 1024 ** 2) throw new Error("存储上限不得超过 2 GiB");
        if (bytes < used(state)) throw new Error("存储上限不得小于已下载大小");
        state.limit = bytes;
        saveVault(state);
        await delay(null, 200);
      },
    },
    async musicVideo(track) {
      if (track.mvVideoId) return track.mvVideoId;
      if (onlineVideos.some(video => video.videoId === track.videoId)) return track.videoId;
      return delay(["友谊地久天长", "欢乐颂", "绿袖子"].includes(track.title) ? `${track.videoId}-mv` : null, 700);
    },
    async lyrics({ videoId }) {
      const title = tracks.get(videoId)?.title ?? "";
      const result = previewLyrics(title);
      // The failure fixture fails once, so "retry" can be seen to work.
      if (result === "error" && !failedOnce.has(videoId)) {
        failedOnce.add(videoId);
        await delay(null, 600);
        throw new Error("LYRICS_UNREACHABLE");
      }
      return delay(result === "error" ? previewLyrics("") as Exclude<ReturnType<typeof previewLyrics>, "error"> : structuredClone(result), 500);
    },
    link: null,
    async search(query) {
      const needle = query.trim().toLowerCase();
      if (needle === "error") throw new Error("NETWORK");   // preview hook for the failure state
      const songs = [...new Map([...previewColumns.flatMap(c => c.tracks), ...onlineSongs]
        .filter(track => matches(track, needle)).map(track => [track.videoId, track])).values()];
      const videos = onlineVideos.filter(track => matches(track, needle));
      const playlists = onlinePlaylists.filter(list =>
        list.title.toLowerCase().includes(needle) || list.tracks.some(track => matches(track, needle)));
      return delay(structuredClone({ songs, videos, playlists }), 900);
    },
    playback: {
      tools: async () => ({ ytDlp: true, deno: true }),
      load: async ({ videoId, positionMs, autoplay }) => player.load(videoId, positionMs, autoplay),
      state: async () => player.state(),
      setPlaying: async playing => player.setPlaying(playing),
      // The browser preview plays nothing: fades are instant, a crossfade simply starts the next.
      fade: async () => player.state(),
      setSound: async () => {},
      async crossfade(switchId) {
        if (candidate?.switchId !== switchId) throw new Error("NO_PREPARATION");
        const playback = player.load(candidate.videoId, 0, true, candidate.mode);
        candidate = null;
        return playback;
      },
      seek: async positionMs => player.seek(positionMs),
      setVolume: async volume => player.setVolume(volume),
      async prepare({ switchId, videoId, mode }) {
        candidate = { switchId, videoId, mode };
        await delay(null, 1200);
        if (candidate?.switchId !== switchId) throw new Error("CANCELLED");
        if (tracks.get(videoId.replace(/-mv$/, ""))?.title === "绿袖子" && mode === "video") throw new Error("MV_UNAVAILABLE");
      },
      async commit({ switchId, positionMs, autoplay }) {
        if (candidate?.switchId !== switchId) throw new Error("NO_PREPARATION");
        const previous = player.state();
        const playback = player.load(candidate.videoId, positionMs, autoplay, candidate.mode);
        candidate = null;
        return { playback, previous };
      },
      async cancelPreparation(switchId) { if (candidate?.switchId === switchId) candidate = null; },
      async setVideoFrame() {},
      async preload() {},
      outputs: async () => ({ ...outputs }),
      async setOutput(deviceId) { outputs = { ...outputs, selectedDeviceId: deviceId }; return delay({ ...outputs }); },
      onRemoteSkip: async () => () => {},   // the browser has no Control Center
    },
  };
}
