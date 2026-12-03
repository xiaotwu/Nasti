import { describe, expect, it, vi } from "vitest";

describe("YouTube tools status", () => {
  it("is ready until the host says otherwise, and names what is missing", async () => {
    vi.resetModules();
    const fake = await import("./fake-backend");
    const host = fake.fakeBackend();
    const { tools } = await import("../src/state/tools.svelte");
    expect(tools.ready).toBe(true);
    host.playback.tools.mockResolvedValue({ ytDlp: true, deno: false });
    await tools.check();
    expect(tools.ready).toBe(false);
    expect(tools.missing).toBe("deno");
    host.playback.tools.mockResolvedValue({ ytDlp: false, deno: false });
    await tools.check();
    expect(tools.missing).toBe("yt-dlp / deno");
  });
});
