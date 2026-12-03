// In-app updates (docs/NATIVE_STORAGE.md): check GitHub Releases for a newer signed build, then
// download, verify, install it in place and restart.
// Decision D16 (U3): a quiet check a few seconds after launch and then once a day. A new version
// is announced once with a notice above the player, then marked with a warm-gold dot on the
// Settings button and its About section until you have seen it there. Installing always waits
// for your click.
import { t } from "../i18n";
import { backend } from "./backend";
import { ui } from "./ui.svelte";

const firstCheckMs = 6_000;
const dailyMs = 24 * 60 * 60 * 1000;
const notifiedKey = "nasti.update.notified";
const seenKey = "nasti.update.seen";

class Updates {
  busy = $state(false);
  available = $state<string | null>(null);
  message = $state<string | null>(null);
  private seen = $state(localStorage.getItem(seenKey));
  /** A newer version you have not looked at in Settings → About yet. */
  badge = $derived(this.available !== null && this.seen !== this.available);
  private timer: number | null = null;

  /** Start the quiet checks (once, at launch). */
  watch(): void {
    if (this.timer !== null) return;
    setTimeout(() => void this.quietCheck(), firstCheckMs);
    this.timer = window.setInterval(() => void this.quietCheck(), dailyMs);
  }

  /** You have seen the update in Settings → About: the dot goes away (until a newer version). */
  markSeen(): void {
    if (!this.available || this.seen === this.available) return;
    this.seen = this.available;
    localStorage.setItem(seenKey, this.available);
  }

  private async quietCheck(): Promise<void> {
    if (this.busy) return;
    try {
      const status = await backend().app.checkUpdate();
      const version = status.availableVersion ?? null;
      if (!version) return;
      this.available = version;
      this.message = t(`版本 ${version} 可用。`, `Version ${version} is available.`);
      if (localStorage.getItem(notifiedKey) !== version) {
        localStorage.setItem(notifiedKey, version);
        ui.notice(t(`Nasti ${version} 可用`, `Nasti ${version} is available`), "info", [
          { label: t("稍后", "Later"), run: () => {} },
          { label: t("更新并重启", "Update and restart"), primary: true, run: () => void this.install() },
        ]);
      }
    } catch {
      // Offline or rate-limited: try again at the next check; nothing to show.
    }
  }

  async check(): Promise<void> {
    if (this.busy) return;
    this.busy = true;
    this.message = t("正在检查更新…", "Checking for updates…");
    try {
      const status = await backend().app.checkUpdate();
      this.available = status.availableVersion ?? null;
      this.message = this.available
        ? t(`版本 ${this.available} 可用。`, `Version ${this.available} is available.`)
        : t(`已是最新版本（${status.currentVersion}）。`, `You’re on the latest version (${status.currentVersion}).`);
    } catch (error) {
      this.available = null;
      this.message = reason(error) ?? t("无法检查更新，请重试。", "Could not check for updates. Try again.");
    } finally {
      this.busy = false;
    }
  }

  async install(): Promise<void> {
    const version = this.available;
    if (this.busy || !version) return;
    this.busy = true;
    this.message = t(`正在下载并安装 ${version}，完成后应用会重启…`, `Downloading and installing ${version}. Nasti will restart when it’s ready…`);
    try {
      await backend().app.installUpdate(version);
      this.message = t("更新已安装，正在重启…", "Update installed. Restarting…");
    } catch (error) {
      this.message = reason(error) ?? t("无法安装更新，请重试。", "Could not install the update. Try again.");
      this.busy = false;
    }
  }
}

/** The host's own explanation (written for people), when it gave one. */
function reason(error: unknown): string | null {
  const text = String(error).replace(/^Error:\s*/, "").trim();
  return text && text.length < 200 ? text : null;
}

export const updates = new Updates();
