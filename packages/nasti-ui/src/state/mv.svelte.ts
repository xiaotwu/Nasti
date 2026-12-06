// Music video on the detail page's video tab (design §6, decision D8).
//
// Entering the tab shows the poster and keeps the audio playing. "Play MV" pauses the audio,
// prepares the video off-screen and swaps when it can play (always from the start: an official
// MV's timeline differs from the song's). Leaving the tab pauses the video and puts the same
// song back at the moment it was paused, still paused. Leaving while the video is preparing
// cancels the switch as if it never happened. If the video fails, the song comes back and keeps
// playing if it was, and the tab offers "retry".
import type { TrackItem } from "../ipc/backend";
import { backend } from "./backend";
import { playback } from "./playback.svelte";

export type MvPhase =
  | "idle" | "resolving" | "none" | "unknown" | "offline" | "ready" | "preparing" | "playing" | "returning" | "error";

interface Session { audio: TrackItem; resumeMs: number; wasPlaying: boolean }

class MusicVideo {
  phase = $state<MvPhase>("idle");
  /** The detail track this state belongs to. */
  track = $state<TrackItem | null>(null);
  videoId = $state<string | null>(null);

  private found = new Map<string, string | null>();
  private switchId = 0;
  private session: Session | null = null;

  /** The video tab is showing `track`. */
  async enter(track: TrackItem): Promise<void> {
    if (this.track?.videoId === track.videoId && this.phase !== "idle") return;
    await this.leave();
    this.track = track;
    if (!navigator.onLine && !track.isVaultVideoDownloaded) { this.phase = "offline"; return; }
    if (this.found.has(track.videoId)) return this.settle(track, this.found.get(track.videoId)!);
    await this.lookUp(track);
  }

  /** Ask the host for the track's video. A failed lookup ("unknown") is not remembered. */
  private async lookUp(track: TrackItem): Promise<void> {
    this.phase = "resolving";
    let id: string | null;
    try { id = await backend().musicVideo(track); } catch {
      if (this.track?.videoId === track.videoId) this.phase = "unknown";
      return;
    }
    this.found.set(track.videoId, id);
    if (this.track?.videoId === track.videoId) this.settle(track, id);
  }

  /** "Search again" after a failed lookup. */
  async retryLookup(): Promise<void> {
    if (this.track && this.phase === "unknown") await this.lookUp(this.track);
  }

  private settle(track: TrackItem, id: string | null): void {
    this.videoId = id;
    this.phase = id ? "ready" : "none";
  }

  async start(): Promise<void> {
    const track = this.track;
    const video = this.videoId;
    if (!track || !video || (this.phase !== "ready" && this.phase !== "error")) return;
    const switchId = ++this.switchId;
    this.phase = "preparing";
    const audio = playback.track;
    const wasPlaying = playback.playing;
    const paused = audio ? await playback.pauseHere().catch(() => null) : null;
    this.session = audio ? { audio, resumeMs: paused?.positionMs ?? playback.snapshot.positionMs, wasPlaying } : null;
    try {
      await backend().playback.prepare({
        switchId, videoId: video, mode: "video", title: track.title, artist: track.artists.map(a => a.name).join(", "),
      });
      if (switchId !== this.switchId) return;
      const result = await backend().playback.commit({ switchId, alignTime: false, positionMs: 0, autoplay: true });
      if (switchId !== this.switchId) return;
      playback.adopt(result.playback);
      this.phase = "playing";
    } catch {
      if (switchId !== this.switchId) return;
      this.phase = "error";
      await this.restoreAudio(this.session?.wasPlaying ?? false);
      this.phase = "error";
    }
  }

  /** Leaving the video tab (or the page, or switching track): see the rules at the top. */
  async leave(): Promise<void> {
    const phase = this.phase;
    if (phase === "preparing") {
      const cancelled = this.switchId++;
      void backend().playback.cancelPreparation(cancelled).catch(() => {});
      // As if it never happened: the song carries on if it was playing.
      if (this.session?.wasPlaying) await playback.toggle();
      this.session = null;
      this.phase = this.videoId ? "ready" : "idle";
    } else if (phase === "playing") {
      this.switchId++;
      await this.restoreAudio(false);
      this.phase = "ready";
    }
  }

  /** The host switched to other media on its own (e.g. "next" in the player): forget the session. */
  noticeExternalSwitch(): void {
    if (this.phase === "playing" && playback.snapshot.mode === "audio") {
      this.session = null;
      this.phase = "ready";
    }
  }

  private async restoreAudio(resume: boolean): Promise<void> {
    const session = this.session;
    this.session = null;
    if (!session) return;
    this.phase = "returning";
    const switchId = ++this.switchId;
    try {
      if (playback.snapshot.mode === "video" && playback.playing) await playback.pauseHere();
      await backend().playback.prepare({
        switchId, videoId: session.audio.videoId, mode: "audio",
        title: session.audio.title, artist: session.audio.artists.map(a => a.name).join(", "),
      });
      const result = await backend().playback.commit({ switchId, alignTime: false, positionMs: session.resumeMs, autoplay: resume });
      playback.adopt(result.playback);
    } catch {
      // The audio could not be re-prepared; leave the player as it is rather than loop.
    }
  }
}

export const mv = new MusicVideo();
