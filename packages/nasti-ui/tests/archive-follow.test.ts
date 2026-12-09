import { describe, expect, it, vi } from "vitest";
import type { PlaylistColumn, TrackItem } from "../src/ipc/backend";

// Decision D18: the archive's selection follows playback when it was resting on the playing track.
async function fresh() {
  vi.resetModules();
  localStorage.clear();
  const fake = await import("./fake-backend");
  const host = fake.fakeBackend();
  const { playback } = await import("../src/state/playback.svelte");
  const { library } = await import("../src/state/library.svelte");
  const { ui } = await import("../src/state/ui.svelte");
  const songs = ["aaaaaaaaaaa", "bbbbbbbbbbb", "ccccccccccc"].map(id => fake.track(id));
  library.columns = [column("PL-other", [fake.track("zzzzzzzzzzz")]), column("PL-liked", songs, 1)];
  library.column = 1;
  library.track = 0;
  return { ...fake, host, playback, library, ui, songs };
}

const column = (playlistId: string, tracks: TrackItem[], columnIndex = 0) =>
  ({ playlistId, title: playlistId, columnIndex, tracks, isEditable: true }) as unknown as PlaylistColumn;

describe("archive follows playback", () => {
  it("moves on when a track ends and the next one starts on its own", async () => {
    const { host, playback, library, songs, snapshot, settle } = await fresh();
    void playback.play(songs[0], songs);
    host.loads[0].answer.resolve(snapshot(songs[0].videoId));
    await settle();
    host.playback.state.mockResolvedValueOnce(snapshot(songs[0].videoId, { status: "ended", positionMs: 200_000 }));
    await playback.sync();
    expect(host.loads.map(load => load.videoId)).toEqual([songs[0].videoId, songs[1].videoId]);
    expect([library.column, library.track]).toEqual([1, 1]);
  });

  it("moves on with the player's previous / next (and media keys, which call the same)", async () => {
    const { host, playback, library, songs, snapshot, settle } = await fresh();
    void playback.play(songs[0], songs);
    host.loads[0].answer.resolve(snapshot(songs[0].videoId));
    await settle();
    void playback.next();
    expect(library.track).toBe(1);
    void playback.previous();
    expect(library.track).toBe(0);
  });

  it("stays put while you browse elsewhere in the archive", async () => {
    const { host, playback, library, songs, snapshot, settle } = await fresh();
    void playback.play(songs[0], songs);
    host.loads[0].answer.resolve(snapshot(songs[0].videoId));
    await settle();
    library.column = 0;
    library.track = 0;
    void playback.next();
    expect([library.column, library.track]).toEqual([0, 0]);
    library.column = 1;
    library.track = 2;
    void playback.next();
    expect([library.column, library.track]).toEqual([1, 2]);
  });

  it("stays put when the next track is not in the library", async () => {
    const { host, playback, library, songs, track, snapshot, settle } = await fresh();
    const loose = track("ddddddddddd", { entryId: undefined });
    void playback.play(songs[0], [songs[0], loose]);
    host.loads[0].answer.resolve(snapshot(songs[0].videoId));
    await settle();
    void playback.next();
    expect(playback.track?.videoId).toBe(loose.videoId);
    expect([library.column, library.track]).toEqual([1, 0]);
  });

  it("leaves the archive to the detail page while it is open", async () => {
    const { host, playback, library, ui, songs, snapshot, settle } = await fresh();
    void playback.play(songs[0], songs);
    host.loads[0].answer.resolve(snapshot(songs[0].videoId));
    await settle();
    ui.route = "detail";
    void playback.next();
    expect(library.track).toBe(0);
  });
});
