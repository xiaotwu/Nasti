import { beforeEach, describe, expect, it, vi } from "vitest";

// Each test gets fresh state modules wired to a fresh fake host.
async function fresh() {
  vi.resetModules();
  localStorage.clear();
  const fake = await import("./fake-backend");
  const host = fake.fakeBackend();
  const { playback } = await import("../src/state/playback.svelte");
  const { ui } = await import("../src/state/ui.svelte");
  return { ...fake, host, playback, ui };
}

describe("playback", () => {
  beforeEach(() => { vi.useRealTimers(); });

  it("seeks in whole milliseconds, within the track", async () => {
    const { host, playback, track, snapshot, settle } = await fresh();
    const song = track("aaaaaaaaaaa");
    void playback.play(song);
    host.loads[0].answer.resolve(snapshot(song.videoId, { durationMs: 200_000 }));
    await settle();
    await playback.seek(1 / 3);
    expect(host.playback.seek).toHaveBeenLastCalledWith(66_667);
    await playback.seek(1.5);
    expect(host.playback.seek).toHaveBeenLastCalledWith(200_000);
    await playback.seek(-1);
    expect(host.playback.seek).toHaveBeenLastCalledWith(0);
  });

  it("ignores a load that a newer skip has replaced", async () => {
    const { host, playback, track, snapshot, settle } = await fresh();
    const [one, two] = [track("aaaaaaaaaaa"), track("bbbbbbbbbbb")];
    void playback.play(one, [one, two]);
    void playback.next();
    expect(host.loads.map(load => load.videoId)).toEqual([one.videoId, two.videoId]);
    // The newer one answers first; the older one then fails as superseded.
    host.loads[1].answer.resolve(snapshot(two.videoId));
    host.loads[0].answer.reject(new Error("已切换到另一首曲目"));
    await settle();
    expect(playback.track?.videoId).toBe(two.videoId);
    expect(playback.snapshot.status).toBe("playing");
    expect(playback.snapshot.videoId).toBe(two.videoId);
  });

  it("ignores an older load that succeeds after a newer one", async () => {
    const { host, playback, track, snapshot, settle } = await fresh();
    const [one, two] = [track("aaaaaaaaaaa"), track("bbbbbbbbbbb")];
    void playback.play(one, [one, two]);
    void playback.next();
    host.loads[1].answer.resolve(snapshot(two.videoId));
    await settle();
    host.loads[0].answer.resolve(snapshot(one.videoId));
    await settle();
    expect(playback.snapshot.videoId).toBe(two.videoId);
    expect(playback.track?.videoId).toBe(two.videoId);
  });

  it("shows the new track as loading and does not show the old one's state meanwhile", async () => {
    const { host, playback, track, snapshot, settle } = await fresh();
    const [one, two] = [track("aaaaaaaaaaa"), track("bbbbbbbbbbb")];
    void playback.play(one, [one, two]);
    host.loads[0].answer.resolve(snapshot(one.videoId));
    await settle();
    void playback.next();
    expect(playback.track?.videoId).toBe(two.videoId);
    expect(playback.snapshot).toMatchObject({ videoId: two.videoId, status: "loading" });
    playback.adopt(snapshot(one.videoId, { status: "paused" }));
    expect(playback.snapshot.videoId).toBe(two.videoId);
  });

  it("shows an error when the only load fails", async () => {
    const { host, playback, track, settle } = await fresh();
    const song = track("aaaaaaaaaaa");
    void playback.play(song);
    host.loads[0].answer.reject(new Error("YouTube 请求超时"));
    await settle();
    expect(playback.snapshot.status).toBe("error");
    expect(playback.snapshot.error).toContain("YouTube 请求超时");
  });

  it("keeps a failed track's error when the host still reports the previous one", async () => {
    const { host, playback, track, snapshot, settle } = await fresh();
    const [one, two] = [track("aaaaaaaaaaa"), track("bbbbbbbbbbb")];
    void playback.play(one, [one, two]);
    host.loads[0].answer.resolve(snapshot(one.videoId));
    await settle();
    void playback.next();
    host.loads[1].answer.reject(new Error("YouTube 视频解析失败"));
    await settle();
    host.playback.state.mockResolvedValueOnce(snapshot(one.videoId, { status: "paused" }));
    await playback.sync();
    expect(playback.snapshot).toMatchObject({ videoId: two.videoId, status: "error" });
    // Playing it again takes over as usual.
    void playback.toggle();
    host.loads[2].answer.resolve(snapshot(two.videoId));
    await settle();
    expect(playback.snapshot).toMatchObject({ videoId: two.videoId, status: "playing" });
  });

  it("moves the detail page along when it showed the playing track", async () => {
    const { host, playback, ui, track, snapshot, settle } = await fresh();
    const [one, two, three] = [track("aaaaaaaaaaa"), track("bbbbbbbbbbb"), track("ccccccccccc")];
    void playback.play(one, [one, two, three]);
    host.loads[0].answer.resolve(snapshot(one.videoId));
    await settle();
    ui.detailTrack = one;
    void playback.next();
    expect(ui.detailTrack?.videoId).toBe(two.videoId);
    // A row picked by hand (not the playing one) stays put.
    ui.detailTrack = one;
    void playback.next();
    expect(ui.detailTrack?.videoId).toBe(one.videoId);
  });

  it("preloads the next, the previous, then the one after next, one at a time", async () => {
    const { host, playback, track, snapshot, settle } = await fresh();
    const songs = ["aaaaaaaaaaa", "bbbbbbbbbbb", "ccccccccccc", "ddddddddddd"].map(id => track(id));
    void playback.play(songs[1], songs);
    host.loads[0].answer.resolve(snapshot(songs[1].videoId));
    await settle();
    await settle();
    expect(host.playback.preload.mock.calls.map(call => call[0])).toEqual(["ccccccccccc", "aaaaaaaaaaa", "ddddddddddd"]);
  });
});
