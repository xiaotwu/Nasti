import { afterEach, describe, expect, it, vi } from "vitest";

async function fresh({ keepStorage = false } = {}) {
  vi.resetModules();
  if (!keepStorage) localStorage.clear();
  const fake = await import("./fake-backend");
  const host = fake.fakeBackend();
  const { updates } = await import("../src/state/updates.svelte");
  const { ui } = await import("../src/state/ui.svelte");
  return { ...fake, host, updates, ui };
}

describe("automatic update checks (D16)", () => {
  afterEach(() => { vi.useRealTimers(); });

  it("announces a version once, then keeps a dot until it is seen", async () => {
    vi.useFakeTimers();
    let session = await fresh();
    session.host.app.checkUpdate.mockResolvedValue({ currentVersion: "0.2.1", availableVersion: "0.3.0" });
    session.updates.watch();
    await vi.advanceTimersByTimeAsync(6_000);
    expect(session.ui.notices).toHaveLength(1);
    expect(session.ui.notices[0].text).toContain("0.3.0");
    expect(session.ui.notices[0].actions?.map(action => action.label)).toEqual(["稍后", "更新并重启"]);
    expect(session.updates.badge).toBe(true);

    // Next launch: no second notice, the dot is still there.
    session = await fresh({ keepStorage: true });
    session.host.app.checkUpdate.mockResolvedValue({ currentVersion: "0.2.1", availableVersion: "0.3.0" });
    session.updates.watch();
    await vi.advanceTimersByTimeAsync(6_000);
    expect(session.ui.notices).toHaveLength(0);
    expect(session.updates.badge).toBe(true);
    session.updates.markSeen();
    expect(session.updates.badge).toBe(false);

    // A newer version brings both back.
    session.host.app.checkUpdate.mockResolvedValue({ currentVersion: "0.2.1", availableVersion: "0.3.1" });
    await vi.advanceTimersByTimeAsync(24 * 60 * 60 * 1000);
    expect(session.ui.notices).toHaveLength(1);
    expect(session.updates.badge).toBe(true);
  });

  it("stays quiet when there is nothing new or the check fails", async () => {
    vi.useFakeTimers();
    const session = await fresh();
    session.updates.watch();
    await vi.advanceTimersByTimeAsync(6_000);
    session.host.app.checkUpdate.mockRejectedValue(new Error("offline"));
    await vi.advanceTimersByTimeAsync(24 * 60 * 60 * 1000);
    expect(session.ui.notices).toHaveLength(0);
    expect(session.updates.badge).toBe(false);
    expect(session.updates.message).toBeNull();
  });

  it("installs only when asked", async () => {
    const session = await fresh();
    session.host.app.checkUpdate.mockResolvedValue({ currentVersion: "0.2.1", availableVersion: "0.3.0" });
    await session.updates.check();
    expect(session.host.app.installUpdate).not.toHaveBeenCalled();
    await session.updates.install();
    expect(session.host.app.installUpdate).toHaveBeenCalledWith("0.3.0");
  });
});
