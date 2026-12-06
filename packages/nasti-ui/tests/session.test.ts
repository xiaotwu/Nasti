import { describe, expect, it, vi } from "vitest";
import type { PlaylistColumn, TrackItem } from "../src/ipc/backend";

// Decision D17: volume and the listening session come back after a restart.
async function fresh() {
  vi.resetModules();
  localStorage.clear();
  const fake = await import("./fake-backend");
  const host = fake.fakeBackend();
  const { playback } = await import("../src/state/playback.svelte");
  const { library } = await import("../src/state/library.svelte");
  const session = await import("../src/state/session.svelte");
  const archive = await import("../src/state/archive");
  return { ...fake, host, playback, library, session, archive };
}

const column = (playlistId: string, tracks: TrackItem[], columnIndex = 0) =>
  ({ playlistId, title: playlistId, columnIndex, tracks, isEditable: true }) as unknown as PlaylistColumn;

const save = (value: unknown) => localStorage.setItem("nasti.session", JSON.stringify(value));

describe("session", () => {
  it("shows the last track paused where it was, and loads it from there only when played", async () => {
    const { host, playback, library, session, archive, track, snapshot, settle } = await fresh();
    const songs = [track("aaaaaaaaaaa"), track("bbbbbbbbbbb"), track("ccccccccccc")];
    library.columns = [column("PL-other", [track("zzzzzzzzzzz")]), column("PL-liked", songs, 1)];
    save({ track: songs[1], playlistId: "PL-liked", positionMs: 83_000 });

    session.restoreSession();
    expect(playback.track?.videoId).toBe("bbbbbbbbbbb");
    expect(playback.snapshot).toMatchObject({ status: "paused", positionMs: 83_000, durationMs: 200_000 });
    expect(playback.playing).toBe(false);
    expect(host.playback.load).not.toHaveBeenCalled();
    // The archive rests on it (applied by the scene host once it has the columns).
    expect([library.column, library.track]).toEqual([1, 1]);
    expect(archive.takePendingFocus()).toEqual({ playlistId: "PL-liked", track: 1 });

    void playback.toggle();
    expect(host.playback.load).toHaveBeenCalledWith(expect.objectContaining({ videoId: "bbbbbbbbbbb", positionMs: 83_000 }));
    host.loads[0].answer.resolve(snapshot("bbbbbbbbbbb", { positionMs: 83_000 }));
    await settle();
    expect(playback.snapshot.status).toBe("playing");
    // Next still steps through the same playlist.
    void playback.next();
    expect(host.loads[1].videoId).toBe("ccccccccccc");
  });

  it("moves the resume point when seeking before playing", async () => {
    const { host, playback, session, library, track } = await fresh();
    const song = track("aaaaaaaaaaa");
    library.columns = [column("PL", [song])];
    save({ track: song, playlistId: "PL", positionMs: 10_000 });
    session.restoreSession();
    await playback.seek(0.5);
    expect(playback.snapshot.positionMs).toBe(100_000);
    expect(host.playback.seek).not.toHaveBeenCalled();
    await playback.previous(); // past 3 s: back to the start, still nothing loaded
    expect(playback.snapshot.positionMs).toBe(0);
    expect(host.playback.load).not.toHaveBeenCalled();
  });

  it("starts fresh when the entry was removed from its playlist", async () => {
    const { playback, session, library, track } = await fresh();
    library.columns = [column("PL", [track("aaaaaaaaaaa")])];
    save({ track: track("bbbbbbbbbbb"), playlistId: "PL", positionMs: 5_000 });
    session.restoreSession();
    expect(playback.track).toBeNull();
  });

  it("brings back a track from search on its own", async () => {
    const { playback, session, track } = await fresh();
    const found = track("sssssssssss", { entryId: null });
    save({ track: found, playlistId: null, positionMs: 1_500 });
    session.restoreSession();
    expect(playback.track?.videoId).toBe("sssssssssss");
    expect(playback.queue).toHaveLength(1);
    expect(playback.snapshot.positionMs).toBe(1_500);
  });

  it("uses the length saved with the session when the track carries none", async () => {
    const { playback, session, library, track } = await fresh();
    const song = track("aaaaaaaaaaa", { durationSec: 0 });
    library.columns = [column("PL", [song])];
    save({ track: song, playlistId: "PL", positionMs: 60_000, durationMs: 240_000 });
    session.restoreSession();
    expect(playback.snapshot).toMatchObject({ positionMs: 60_000, durationMs: 240_000 });
    expect(playback.progress).toBe(0.25);
  });

  it("ignores a damaged saved session", async () => {
    const { playback, session } = await fresh();
    localStorage.setItem("nasti.session", "{oops");
    session.restoreSession();
    expect(playback.track).toBeNull();
  });

  it("saves what is playing and how far in", async () => {
    const { host, playback, session, library, track, snapshot, settle } = await fresh();
    const song = track("aaaaaaaaaaa");
    library.columns = [column("PL", [song])];
    session.watchSession();
    void playback.play(song, [song]);
    host.loads[0].answer.resolve(snapshot(song.videoId, { positionMs: 42_000 }));
    await settle();
    const saved = JSON.parse(localStorage.getItem("nasti.session")!);
    expect(saved).toMatchObject({ playlistId: "PL", positionMs: 42_000, durationMs: 200_000, track: { videoId: "aaaaaaaaaaa" } });
  });

  it("restores the volume and the level a mute returns to", async () => {
    const { host, playback } = await fresh();
    localStorage.setItem("nasti.volume", "0");
    localStorage.setItem("nasti.volumeAudible", "0.35");
    await playback.restoreVolume();
    expect(host.playback.setVolume).toHaveBeenLastCalledWith(0);
    await playback.toggleMute();
    expect(host.playback.setVolume).toHaveBeenLastCalledWith(0.35);
    expect(localStorage.getItem("nasti.volume")).toBe("0.35");
  });
});
