import { describe, expect, it, vi } from "vitest";

// Decision D20: transitions between tracks.
async function fresh(transition?: "off" | "fade" | "crossfade") {
  vi.resetModules();
  localStorage.clear();
  if (transition) localStorage.setItem("nasti.transition", transition);
  const fake = await import("./fake-backend");
  const host = fake.fakeBackend();
  const { playback } = await import("../src/state/playback.svelte");
  const { settings } = await import("../src/state/settings.svelte");
  const songs = ["aaaaaaaaaaa", "bbbbbbbbbbb", "ccccccccccc"].map(id => fake.track(id));
  return { ...fake, host, playback, settings, songs };
}

/** Play the first song and let it start. */
async function started(context: Awaited<ReturnType<typeof fresh>>) {
  const { host, playback, songs, snapshot, settle } = context;
  void playback.play(songs[0], songs);
  host.loads[0].answer.resolve(snapshot(songs[0].videoId));
  await settle();
}

/** The host reports the first song this far from its end (200 s long). */
async function at(context: Awaited<ReturnType<typeof fresh>>, remainingMs: number) {
  const { host, playback, songs, snapshot, settle } = context;
  host.playback.state.mockResolvedValueOnce(snapshot(songs[0].videoId, { positionMs: 200_000 - remainingMs }));
  await playback.sync();
  await settle();
}

describe("transitions", () => {
  it("defaults to a 4 second crossfade", async () => {
    const { settings } = await fresh();
    expect([settings.transition, settings.transitionSec]).toEqual(["crossfade", 4]);
  });

  it("fades quickly around a skip by hand, and not at all when switched off", async () => {
    const context = await fresh();
    await started(context);
    void context.playback.next();
    expect(context.host.playback.load).toHaveBeenLastCalledWith(expect.objectContaining({ fadeOutMs: 300, fadeInMs: 300 }));

    const off = await fresh("off");
    await started(off);
    void off.playback.next();
    const args = off.host.playback.load.mock.lastCall![0] as Record<string, unknown>;
    expect(args.fadeOutMs).toBeUndefined();
    expect(args.fadeInMs).toBeUndefined();
  });

  it("fades out before a pause", async () => {
    const context = await fresh();
    await started(context);
    await context.playback.toggle();
    expect(context.host.playback.setPlaying).toHaveBeenLastCalledWith(false, 200);
  });

  it("prepares the next track near the end and crossfades into it without loading", async () => {
    const context = await fresh();
    await started(context);
    await at(context, 20_000);
    expect(context.host.playback.prepare).not.toHaveBeenCalled();
    await at(context, 6_000);
    expect(context.host.playback.prepare).toHaveBeenCalledWith(expect.objectContaining({ videoId: context.songs[1].videoId, mode: "audio" }));
    await at(context, 3_500);
    const switchId = context.host.playback.prepare.mock.lastCall![0].switchId;
    expect(context.host.playback.crossfade).toHaveBeenCalledWith(switchId, 3_500);
    expect(context.playback.track?.videoId).toBe(context.songs[1].videoId);
    expect(context.host.loads).toHaveLength(1);
  });

  it("fades out instead when the next track was not ready, then fades it in", async () => {
    const context = await fresh();
    context.host.playback.prepare.mockRejectedValueOnce(new Error("slow"));
    await started(context);
    await at(context, 6_000);
    await at(context, 3_000);
    expect(context.host.playback.fade).toHaveBeenCalledWith(0, 2_850);
    expect(context.host.playback.crossfade).not.toHaveBeenCalled();
    context.host.playback.state.mockResolvedValueOnce(context.snapshot(context.songs[0].videoId, { status: "ended", positionMs: 200_000 }));
    await context.playback.sync();
    expect(context.host.playback.load).toHaveBeenLastCalledWith(expect.objectContaining({ videoId: context.songs[1].videoId, fadeInMs: 4_000 }));
  });

  it("only fades out and in when set to fade", async () => {
    const context = await fresh("fade");
    await started(context);
    await at(context, 6_000);
    expect(context.host.playback.prepare).not.toHaveBeenCalled();
    await at(context, 4_000);
    expect(context.host.playback.fade).toHaveBeenCalledWith(0, 3_850);
  });

  it("leaves the end alone with repeat-one, and when playback stops on the current track", async () => {
    const one = await fresh();
    await started(one);
    one.playback.cycleRepeat();
    one.playback.cycleRepeat();
    await at(one, 3_000);
    expect(one.host.playback.prepare).not.toHaveBeenCalled();
    expect(one.host.playback.fade).not.toHaveBeenCalled();

    const stop = await fresh();
    stop.settings.setAfterEnd("stop");
    await started(stop);
    await at(stop, 3_000);
    expect(stop.host.playback.prepare).not.toHaveBeenCalled();
    expect(stop.host.playback.fade).not.toHaveBeenCalled();
  });

  it("cancels a prepared crossfade when you drag back from the end", async () => {
    const context = await fresh();
    await started(context);
    await at(context, 6_000);
    const switchId = context.host.playback.prepare.mock.lastCall![0].switchId;
    await context.playback.seek(0.1);
    expect(context.host.playback.cancelPreparation).toHaveBeenCalledWith(switchId);
  });
});
