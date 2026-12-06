import { describe, expect, it, vi } from "vitest";

// Google sign-in failures come with their fix instead of a bare error.
async function fresh() {
  vi.resetModules();
  localStorage.clear();
  const fake = await import("./fake-backend");
  const host = fake.fakeBackend();
  const sync = vi.fn(async (): Promise<void> => { throw new Error("Google 登录凭据已失效，请更新 Nasti 后重新登录"); });
  const connect = vi.fn(async () => {});
  Object.assign(host.backend as object, {
    library: { sync, columns: vi.fn(async () => []) },
    account: { connect, status: vi.fn(async () => ({ connected: true, canConnect: true })) },
  });
  const { playlists } = await import("../src/state/playlists.svelte");
  const { ui } = await import("../src/state/ui.svelte");
  const problems = await import("../src/state/auth-problems");
  return { ...fake, host, sync, connect, playlists, ui, problems };
}

describe("Google sign-in problems", () => {
  it("recognises both kinds in either language", async () => {
    const { problems } = await fresh();
    expect(problems.authProblem("同步失败：Google 登录凭据已失效，请更新 Nasti 后重新登录")).toBe("client");
    expect(problems.authProblem("Nasti’s Google sign-in no longer works. Update Nasti, then sign in again.")).toBe("client");
    expect(problems.authProblem("Google 授权已过期，请重新连接")).toBe("expired");
    expect(problems.authProblem("Your Google authorization has expired. Connect again.")).toBe("expired");
    expect(problems.authProblem("暂时无法连接 Google 授权服务")).toBeNull();
  });

  it("a failed sync with unusable credentials offers the update check", async () => {
    const { playlists, ui, host, settle } = await fresh();
    await playlists.sync({ quiet: true });
    const notice = ui.notices.at(-1)!;
    expect(notice.tone).toBe("error");
    expect(notice.text).toContain("Google 登录凭据已失效");
    expect(notice.actions?.map(action => action.label)).toEqual(["检查更新"]);
    notice.actions![0].run();
    await settle();
    expect(ui.route).toBe("settings");
    expect(ui.settingsSection).toBe("about");
    expect(host.app.checkUpdate).toHaveBeenCalled();
  });

  it("an expired authorization offers to connect again, then syncs", async () => {
    const { playlists, ui, sync, connect, settle } = await fresh();
    sync.mockRejectedValueOnce(new Error("Google 授权已过期，请重新连接"));
    await playlists.sync({ quiet: true });
    const action = ui.notices.at(-1)!.actions![0];
    expect(action.label).toBe("重新连接");
    sync.mockResolvedValueOnce(undefined);
    action.run();
    await settle(); await settle();
    expect(connect).toHaveBeenCalled();
    expect(sync).toHaveBeenCalledTimes(2);
  });
});
