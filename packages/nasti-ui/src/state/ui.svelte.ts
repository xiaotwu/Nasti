export type Route = "home" | "detail" | "viewer" | "overview" | "settings" | "vault";
export type DetailTab = "list" | "lyrics" | "video";
export type Panel = "search" | "account" | "vault" | null;

import type { WordmarkVariant } from "../app/Wordmark.svelte";
import type { TrackItem } from "../ipc/backend";

class Ui {
  wordmark = $state<WordmarkVariant>("portrait");
  route = $state<Route>("home");
  detailTab = $state<DetailTab>("lyrics");
  panel = $state<Panel>(null);
  /** The track the detail page is about: an extracted cassette, the playing track, or a row picked in its list. */
  detailTrack = $state<TrackItem | null>(null);
  /** Short messages at the top right (downloads finishing, actions failing). */
  notices = $state<{ id: number; text: string; tone: "info" | "error" }[]>([]);
  private noticeId = 0;
  notice(text: string, tone: "info" | "error" = "info"): void {
    const id = ++this.noticeId;
    this.notices = [...this.notices.slice(-2), { id, text, tone }];
    setTimeout(() => { this.notices = this.notices.filter(n => n.id !== id); }, tone === "error" ? 7000 : 4000);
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


  go(route: Route): void {
    this.route = route;
    this.panel = null;
  }

  toggle(panel: Exclude<Panel, null>): void {
    this.panel = this.panel === panel ? null : panel;
  }
}

export const ui = new Ui();
