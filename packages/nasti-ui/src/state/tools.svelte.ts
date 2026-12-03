// Whether the command-line tools YouTube playback relies on are installed: yt-dlp resolves
// streams, deno solves YouTube's player challenges for it. Checked at launch and when Settings
// or a failed play asks again, so installing them takes effect without a restart.
import type { MediaToolsStatus } from "../ipc/backend";
import { backend } from "./backend";

class Tools {
  status = $state<MediaToolsStatus | null>(null);

  /** Unknown counts as ready: nothing is claimed missing before the host has answered. */
  ready = $derived(!this.status || (this.status.ytDlp && this.status.deno));
  missing = $derived(this.status ? [!this.status.ytDlp && "yt-dlp", !this.status.deno && "deno"].filter(Boolean).join(" / ") : "");

  async check(): Promise<void> {
    try {
      this.status = await backend().playback.tools();
    } catch {
      // A host without the command (older build) leaves the status unknown.
    }
  }
}

export const tools = new Tools();
