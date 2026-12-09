// A host stand-in for state tests: every call is recorded, playback answers can be held back
// and released in any order, and anything a test does not set up fails loudly.
import { vi } from "vitest";
import { idlePlayback, type Backend, type PlaybackSnapshot, type TrackItem } from "../src/ipc/backend";
import { setBackend } from "../src/state/backend";

export interface Deferred<T> { promise: Promise<T>; resolve(value: T): void; reject(error: unknown): void }

export function deferred<T>(): Deferred<T> {
  let resolve!: (value: T) => void;
  let reject!: (error: unknown) => void;
  const promise = new Promise<T>((yes, no) => { resolve = yes; reject = no; });
  return { promise, resolve, reject };
}

export const snapshot = (videoId: string, extra: Partial<PlaybackSnapshot> = {}): PlaybackSnapshot =>
  ({ ...idlePlayback, videoId, status: "playing", durationMs: 200_000, positionMs: 1_000, ...extra });

export function track(videoId: string, extra: Partial<TrackItem> = {}): TrackItem {
  return {
    videoId, entryId: `entry-${videoId}`, title: `Title ${videoId}`, artists: [{ name: "Artist" }],
    album: null, durationSec: 200, thumbnailSquareUrl: "", ...extra,
  } as TrackItem;
}

export function fakeBackend() {
  const loads: Array<{ videoId: string; answer: Deferred<PlaybackSnapshot> }> = [];
  const playback = {
    tools: vi.fn(async () => ({ ytDlp: true, deno: true })),
    load: vi.fn(({ videoId }: { videoId: string }) => {
      const answer = deferred<PlaybackSnapshot>();
      loads.push({ videoId, answer });
      return answer.promise;
    }),
    state: vi.fn(async () => ({ ...idlePlayback })),
    setPlaying: vi.fn(async (playing: boolean) => snapshot("current", { status: playing ? "playing" : "paused" })),
    seek: vi.fn(async (positionMs: number) => snapshot("current", { positionMs })),
    setVolume: vi.fn(async (volume: number) => snapshot("current", { volume })),
    preload: vi.fn(async () => {}),
    fade: vi.fn(async () => snapshot("current")),
    setSound: vi.fn(async (_sound: { gains: number[]; widen: boolean; night: boolean }) => {}),
    prepare: vi.fn(async () => {}),
    cancelPreparation: vi.fn(async () => {}),
    crossfade: vi.fn(async (_switchId: number, _durationMs: number) => snapshot("next")),
  };
  const app = {
    version: vi.fn(async () => "0.2.1"),
    checkUpdate: vi.fn(async () => ({ currentVersion: "0.2.1", availableVersion: null as string | null })),
    installUpdate: vi.fn(async () => {}),
  };
  const lyrics = vi.fn(async () => ({ source: null, synced: false, instrumental: false, attribution: null, lines: [] }));
  const backend = new Proxy({ kind: "preview", playback, app, lyrics } as Record<string, unknown>, {
    get(target, key) {
      if (key in target) return target[key as string];
      if (key === "then") return undefined;
      throw new Error(`fake backend: ${String(key)} not set up`);
    },
  }) as unknown as Backend;
  setBackend(backend);
  return { backend, playback, app, lyrics, loads };
}

/** Let queued promise callbacks run. */
export const settle = () => new Promise(resolve => setTimeout(resolve, 0));
