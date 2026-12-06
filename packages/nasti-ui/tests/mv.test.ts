import { describe, expect, it, vi } from "vitest";

// The video tab's lookup: "no music video" is remembered, a failed lookup is not.
async function fresh() {
  vi.resetModules();
  localStorage.clear();
  const fake = await import("./fake-backend");
  const host = fake.fakeBackend();
  const musicVideo = vi.fn(async (): Promise<string | null> => null);
  Object.assign(host.backend as object, { musicVideo });
  const { mv } = await import("../src/state/mv.svelte");
  return { ...fake, musicVideo, mv };
}

describe("music video lookup", () => {
  it("remembers that a track has no music video", async () => {
    const { mv, musicVideo, track } = await fresh();
    const song = track("aaaaaaaaaaa", { mvVideoId: null });
    await mv.enter(song);
    expect(mv.phase).toBe("none");
    await mv.leave();
    mv.track = null;
    await mv.enter(song);
    expect(mv.phase).toBe("none");
    expect(musicVideo).toHaveBeenCalledTimes(1);
  });

  it("does not remember a failed lookup and can search again", async () => {
    const { mv, musicVideo, track } = await fresh();
    const song = track("aaaaaaaaaaa", { mvVideoId: null });
    musicVideo.mockRejectedValueOnce(new Error("暂时无法查找 MV"));
    await mv.enter(song);
    expect(mv.phase).toBe("unknown");
    musicVideo.mockResolvedValueOnce("x8VYWazR5mE");
    await mv.retryLookup();
    expect(mv.phase).toBe("ready");
    expect(mv.videoId).toBe("x8VYWazR5mE");
  });

  it("asks again on the next visit after a failure", async () => {
    const { mv, musicVideo, track } = await fresh();
    const song = track("aaaaaaaaaaa", { mvVideoId: null });
    musicVideo.mockRejectedValueOnce(new Error("offline"));
    await mv.enter(song);
    mv.track = null;
    musicVideo.mockResolvedValueOnce("x8VYWazR5mE");
    await mv.enter(song);
    expect(mv.phase).toBe("ready");
    expect(musicVideo).toHaveBeenCalledTimes(2);
  });
});
