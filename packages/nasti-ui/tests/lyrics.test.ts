import { describe, expect, it, vi } from "vitest";

async function fresh() {
  vi.resetModules();
  localStorage.clear();
  const fake = await import("./fake-backend");
  const host = fake.fakeBackend();
  const { lyrics } = await import("../src/state/lyrics.svelte");
  const { playback } = await import("../src/state/playback.svelte");
  return { ...fake, host, lyrics, playback };
}

describe("lyrics", () => {
  it("asks the sources again, ignoring saved lyrics, on search again", async () => {
    const { host, lyrics, track, settle } = await fresh();
    const song = track("aaaaaaaaaaa");
    lyrics.for(song);
    await settle();
    expect(host.lyrics).toHaveBeenLastCalledWith(expect.objectContaining({ videoId: song.videoId, refresh: false }));
    lyrics.retry(song);
    await settle();
    expect(host.lyrics).toHaveBeenLastCalledWith(expect.objectContaining({ refresh: true }));
  });

  it("uses the player's length when the playlist entry has none", async () => {
    const { host, lyrics, playback, track, snapshot, settle } = await fresh();
    const song = track("aaaaaaaaaaa", { durationSec: 0 });
    playback.adopt(snapshot(song.videoId, { durationMs: 245_400 }));
    lyrics.for(song);
    await settle();
    expect(host.lyrics).toHaveBeenLastCalledWith(expect.objectContaining({ durationSec: 245 }));
  });
});
