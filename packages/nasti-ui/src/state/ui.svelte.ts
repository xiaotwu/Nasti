export type Route = "home" | "detail" | "viewer" | "overview" | "settings" | "vault";
export type DetailTab = "list" | "lyrics" | "video";
export type Panel = "search" | "account" | "vault" | null;

import type { WordmarkVariant } from "../app/Wordmark.svelte";
import type { TrackItem } from "../ipc/backend";

export interface NoticeAction { label: string; primary?: boolean; run: () => void }
export interface Notice { id: number; text: string; tone: "info" | "error"; actions?: NoticeAction[] }

class Ui {
  wordmark = $state<WordmarkVariant>("portrait");
  route = $state<Route>("home");
  detailTab = $state<DetailTab>("lyrics");
  panel = $state<Panel>(null);
  /** The track the detail page is about: an extracted cassette, the playing track, or a row picked in its list. */
  detailTrack = $state<TrackItem | null>(null);
  /** Short messages at the top right (downloads finishing, actions failing). */
  notices = $state<Notice[]>([]);
  private noticeId = 0;
  /** A short message; with `actions` it stays until one is chosen or it is closed. */
  notice(text: string, tone: "info" | "error" = "info", actions?: NoticeAction[]): void {
    const id = ++this.noticeId;
    this.notices = [...this.notices.slice(-2), { id, text, tone, actions }];
    if (!actions?.length) setTimeout(() => { this.notices = this.notices.filter(n => n.id !== id); }, tone === "error" ? 7000 : 4000);
  }
  dismiss(id: number): void { this.notices = this.notices.filter(n => n.id !== id); }

  /** 360° viewer (design §12): the six groups are pulled apart. Entering always starts assembled. */
  viewerExploded = $state(false);

  /** Design §12: from the detail page into the viewer, locked on the detail cassette. */
  openViewer(): void {
    this.viewerExploded = false;
    this.go("viewer");
  }

  /** A popover is open over the page (the native video surface must step aside). */
  popover = $state(false);


  /** A settings section to scroll to once the settings page shows (e.g. "about" for updates). */
  settingsSection = $state<string | null>(null);

  openSettings(section: string): void {
    this.settingsSection = section;
    this.go("settings");
  }

  go(route: Route): void {
    this.route = route;
    this.panel = null;
  }

  toggle(panel: Exclude<Panel, null>): void {
    this.panel = this.panel === panel ? null : panel;
  }
}

export const ui = new Ui();
