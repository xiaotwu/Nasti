// Playback state and the play queue. The host plays one item; the queue, shuffle, repeat and
// "what comes next" live here so the player, archive, search, shortcuts and Control Center
// (via `playback-remote`) all follow the same rules.
import { idlePlayback, type PlaybackSnapshot, type TrackItem } from "../ipc/backend";
import { focusArchiveOnEntry } from "./archive";
import { backend } from "./backend";
import { library } from "./library.svelte";
import { settings } from "./settings.svelte";
import { ui } from "./ui.svelte";

/** One occurrence of a track (the same song twice in a playlist counts twice). */
const occurrence = (track: TrackItem) => track.entryId ?? track.videoId;

const activePollMs = 250;   // while playing: smooth progress
const idlePollMs = 1000;    // paused: still notice Control Center / media keys
const restartThresholdMs = 3000;
const maxSkippedFailures = 3;

// Decision D20: transitions between tracks (Settings → Sound). The set length applies when one
// track gives way to the next on its own; skips by hand and pauses use short fixed fades.
const manualFadeMs = 300;    // a skip by hand: short, so the button still answers at once
const pauseFadeMs = 200;     // pause / resume: just enough to avoid a click
const prepareLeadMs = 3000;  // start preparing the next track this long before the overlap
/** Preparation ids for crossfades, apart from the music-video switch's small ones. */
const crossfadeIds = 2 ** 31;

/** The end of the current track while it gives way to the next one on its own. */
interface Tail {
  generation: number;
  /** preparing / ready / failed: the next track for a crossfade; fading: an end-of-track fade
   *  (then a fade-in); crossing: the crossfade is being started. */
  phase: "preparing" | "ready" | "failed" | "fading" | "crossing";
  next: TrackItem | null;
  cursor: number;
  switchId: number;
}

type Fades = { fadeOutMs?: number; fadeInMs?: number };

export type RepeatMode = "off" | "all" | "one";

const stored = <T extends string>(key: string, allowed: readonly T[], fallback: T): T => {
  const value = localStorage.getItem(key);
  return (allowed as readonly string[]).includes(value ?? "") ? value as T : fallback;
};

/** A saved level in [0, 1], or null. */
const storedLevel = (key: string): number | null => {
  const value = Number(localStorage.getItem(key) ?? "NaN");
  return Number.isFinite(value) && value >= 0 && value <= 1 ? value : null;
};

function shuffled(length: number, first: number): number[] {
  const rest = [...Array(length).keys()].filter(index => index !== first);
  for (let i = rest.length - 1; i > 0; i--) {
    const j = Math.floor(Math.random() * (i + 1));
    [rest[i], rest[j]] = [rest[j], rest[i]];
  }
  return first >= 0 ? [first, ...rest] : rest;
}

class Playback {
  snapshot = $state<PlaybackSnapshot>({ ...idlePlayback });
  track = $state<TrackItem | null>(null);
  shuffle = $state(stored("nasti.shuffle", ["on", "off"], "off") === "on");
  repeat = $state<RepeatMode>(stored("nasti.repeat", ["off", "all", "one"], "off"));
  /** What previous / next step through: the playlist or result list the track was played from. */
  queue = $state<TrackItem[]>([]);
  /** Positions in `queue`, in play order (identity unless shuffled). */
  private order: number[] = [];
  private cursor = -1;

  playing = $derived(this.snapshot.status === "playing" || this.snapshot.status === "loading");
  progress = $derived(this.snapshot.durationMs > 0 ? this.snapshot.positionMs / this.snapshot.durationMs : 0);
  canSkip = $derived(this.queue.length > 1 || (this.queue.length === 1 && this.repeat !== "off"));

  private audible = 1;
  private timer: number | null = null;
  private timerMs = 0;
  private advancing = false;
  /** Bumped by every load: a load that finishes after a newer one started is ignored. */
  private generation = 0;
  /** A load is under way: the host still reports the previous item, so polls are not shown. */
  private loading = false;
  /** Decision D17: the track from the last session is shown paused here and loads only when
   *  played, starting from this position. Null once anything has been loaded. */
  private resumeAt: number | null = null;
  private tail: Tail | null = null;
  private switchIds = crossfadeIds;

  /** Show `track` paused at `positionMs` (the last session) without loading it. */
  resume(track: TrackItem, queue: TrackItem[], positionMs: number, knownDurationMs = 0): void {
    const index = queue.findIndex(item => occurrence(item) === occurrence(track));
    this.queue = queue;
    this.reorder(Math.max(0, index));
    this.track = track;
    const durationMs = Math.max(0, Math.round(knownDurationMs || track.durationSec * 1000));
    this.resumeAt = Math.max(0, Math.min(Math.round(positionMs), durationMs || Math.round(positionMs)));
    this.snapshot = { ...idlePlayback, videoId: track.videoId, volume: this.snapshot.volume, status: "paused", positionMs: this.resumeAt, durationMs };
  }

  /** Moves the paused resume point (before anything is loaded). */
  private moveResume(positionMs: number): void {
    this.resumeAt = Math.max(0, Math.round(positionMs));
    this.snapshot = { ...this.snapshot, positionMs: this.resumeAt };
  }

  /** Decision D17: the volume (and the level a mute returns to) from the last session. */
  async restoreVolume(): Promise<void> {
    const audible = storedLevel("nasti.volumeAudible");
    if (audible !== null && audible > 0.001) this.audible = audible;
    const level = storedLevel("nasti.volume");
    if (level !== null) await this.setVolume(level).catch(() => {});
  }

  /** Play `track`; `queue` is the list it came from (defaults to just this track). */
  async play(track: TrackItem, queue: TrackItem[] = [track]): Promise<void> {
    const index = queue.findIndex(item => (item.entryId ?? item.videoId) === (track.entryId ?? track.videoId));
    this.queue = queue;
    this.reorder(Math.max(0, index));
    await this.start(track, 0, this.manualFades());
  }

  async toggle(): Promise<void> {
    if (!this.track) return;
    const fadeInMs = this.fadesOn() ? pauseFadeMs : 0;
    if (this.resumeAt !== null) { await this.start(this.track, this.resumeAt, { fadeInMs }); return; }
    if (this.snapshot.status === "ended" || this.snapshot.status === "error") { await this.start(this.track, 0, { fadeInMs }); return; }
    // A pause in the middle of an end-of-track fade or a crossfade's preparation starts over.
    this.dropTail();
    this.apply(await backend().playback.setPlaying(!this.playing, this.fadesOn() ? pauseFadeMs : 0));
  }

  async next(): Promise<void> { await this.step(1, true, this.manualFades()); }

  async previous(): Promise<void> {
    if (this.track && this.snapshot.positionMs > restartThresholdMs) {
      if (this.resumeAt !== null) { this.moveResume(0); return; }
      this.dropTail();
      this.apply(await backend().playback.seek(0));
      return;
    }
    await this.step(-1, true, this.manualFades());
  }

  async seek(fraction: number): Promise<void> {
    if (!this.track || this.snapshot.durationMs <= 0) return;
    // The host takes whole milliseconds; a fraction of the length rarely is one.
    const target = Math.round(Math.max(0, Math.min(1, fraction)) * this.snapshot.durationMs);
    if (this.resumeAt !== null) { this.moveResume(target); return; }
    this.dropTail();
    this.apply(await backend().playback.seek(target));
  }

  /** Take a snapshot produced elsewhere (a committed audio ⇄ music-video switch). */
  adopt(snapshot: PlaybackSnapshot): void {
    this.resumeAt = null;
    this.apply(snapshot);
  }

  /** Pause and report the moment paused at (for handing over to a music video). */
  async pauseHere(): Promise<PlaybackSnapshot> {
    if (this.resumeAt !== null) return this.snapshot; // nothing loaded yet: already paused here
    this.dropTail();
    const snapshot = await backend().playback.setPlaying(false);
    this.apply(snapshot);
    return snapshot;
  }

  /** Read the host's state once (e.g. volume at launch) without starting anything. */
  async sync(): Promise<void> {
    await this.poll();
  }

  async setVolume(volume: number): Promise<void> {
    const level = Math.max(0, Math.min(1, volume));
    if (level > 0.001) this.audible = level;
    localStorage.setItem("nasti.volume", String(level));
    localStorage.setItem("nasti.volumeAudible", String(this.audible));
    this.apply(await backend().playback.setVolume(level));
  }

  /** Decision D6: mute, or restore the last audible level (also after dragging to zero). */
  async toggleMute(): Promise<void> {
    await this.setVolume(this.snapshot.volume <= 0.001 ? this.audible : 0);
  }

  /** Move by `deltaMs` within the current item (shortcuts). */
  async nudge(deltaMs: number): Promise<void> {
    if (!this.track || this.snapshot.durationMs <= 0) return;
    const target = Math.round(Math.max(0, Math.min(this.snapshot.durationMs, this.snapshot.positionMs + deltaMs)));
    if (this.resumeAt !== null) { this.moveResume(target); return; }
    this.dropTail();
    this.apply(await backend().playback.seek(target));
  }

  setShuffle(on: boolean): void {
    this.shuffle = on;
    localStorage.setItem("nasti.shuffle", on ? "on" : "off");
    this.reorder(this.order[this.cursor] ?? 0);
  }

  cycleRepeat(): void {
    this.repeat = this.repeat === "off" ? "all" : this.repeat === "all" ? "one" : "off";
    localStorage.setItem("nasti.repeat", this.repeat);
  }

  /** Called when the host reports the current item has ended. */
  private async finished(): Promise<void> {
    if (this.advancing) return;
    this.advancing = true;
    try {
      if (this.repeat === "one" && this.track) await this.start(this.track);
      // Settings → Playback: "stop on the current track" ends here (repeat-one still repeats).
      // The track ended faded out (or a crossfade could not start): the next one fades in.
      else if (settings.afterEnd === "next") await this.step(1, false, this.fadesOn() ? { fadeInMs: this.spanMs() } : {});
    } finally {
      this.advancing = false;
    }
  }

  /** `manual`: a user skip wraps around the list even with repeat off; reaching the end on its own stops.
   *  On its own, a track that cannot be loaded (removed, region-locked) is skipped, up to a few in a row. */
  private async step(delta: 1 | -1, manual: boolean, fades: Fades = {}): Promise<void> {
    for (let attempt = 0; attempt < (manual ? 1 : maxSkippedFailures); attempt++) {
      if (!this.queue.length) return;
      let cursor = this.cursor + delta;
      if (cursor < 0 || cursor >= this.order.length) {
        if (!manual && this.repeat === "off") return;
        if (this.shuffle && delta > 0) this.reorder(-1);
        cursor = (cursor + this.order.length) % this.order.length;
      }
      this.cursor = cursor;
      if (await this.start(this.queue[this.order[cursor]], 0, fades)) return;
    }
  }

  private reorder(first: number): void {
    const length = this.queue.length;
    this.order = this.shuffle ? shuffled(length, first) : [...Array(length).keys()];
    this.cursor = Math.max(0, this.order.indexOf(first));
  }

  /** Load and play `track`. Returns false (and shows the error) if the host could not load it.
   *  The player shows the new track at once; the host resolves only where a burst of skips ends. */
  private async start(track: TrackItem, positionMs = 0, fades: Fades = {}): Promise<boolean> {
    this.dropTail();
    this.follow(track);
    const generation = ++this.generation;
    this.loading = true;
    this.apply({ ...idlePlayback, videoId: track.videoId, volume: this.snapshot.volume, status: "loading", positionMs });
    try {
      const snapshot = await backend().playback.load({
        videoId: track.videoId,
        ...(positionMs > 0 ? { positionMs } : {}),
        title: track.title,
        artist: track.artists.map(artist => artist.name).join(", "),
        ...(fades.fadeOutMs ? { fadeOutMs: fades.fadeOutMs } : {}),
        ...(fades.fadeInMs ? { fadeInMs: fades.fadeInMs } : {}),
      });
      if (generation !== this.generation) return true; // a newer track took over
      this.loading = false;
      this.apply(snapshot);
      void this.preloadAround(generation);
      return true;
    } catch (error) {
      if (generation !== this.generation) return true;
      this.loading = false;
      this.apply({ ...idlePlayback, videoId: track.videoId, volume: this.snapshot.volume, status: "error", error: String(error) });
      return false;
    }
  }

  /** Make `track` the current one: the detail page and the archive follow it from the old one. */
  private follow(track: TrackItem): void {
    // The detail page follows playback: if it was showing the track that was playing, it moves
    // on to this one (lyrics, cassette, and the archive position when you go back). A row picked
    // by hand in its list (not the playing one) stays put.
    const was = this.track;
    if (was && ui.detailTrack && occurrence(ui.detailTrack) === occurrence(was)) ui.detailTrack = track;
    // Decision D18: so does the archive behind the other pages, if its warm-gold selection was
    // resting on the playing track. Browsing elsewhere in it stays put. On the detail page and
    // the viewer the archive shows the detail cassette, which the line above already moved.
    const extracted = ui.route === "detail" || ui.route === "viewer";
    if (was && !extracted && library.selected && occurrence(library.selected) === occurrence(was)) focusArchiveOnEntry(track);
    this.track = track;
    this.resumeAt = null;
  }

  // ---- Decision D20: transitions ----

  private fadesOn(): boolean { return settings.transition !== "off"; }
  private spanMs(): number { return settings.transitionSec * 1000; }

  /** A skip by hand: a short fade out of what is audible, and in of the new track. */
  private manualFades(): Fades {
    if (!this.fadesOn()) return {};
    return { ...(this.snapshot.status === "playing" ? { fadeOutMs: manualFadeMs } : {}), fadeInMs: manualFadeMs };
  }

  /** Forget the end-of-track state; a crossfade still being prepared is cancelled. */
  private dropTail(): void {
    const tail = this.tail;
    if (!tail) return;
    this.tail = null;
    if (tail.phase === "preparing" || tail.phase === "ready") void backend().playback.cancelPreparation(tail.switchId).catch(() => {});
  }

  /** Called with every fresh snapshot: near the end of a track that will be followed by the
   *  next on its own, prepare the next and crossfade into it, or fade this one out. */
  private watchTail(): void {
    const s = this.snapshot;
    if (this.tail?.phase === "crossing") return;
    if (!this.fadesOn() || this.loading || this.advancing || this.resumeAt !== null || !this.track
      || s.videoId !== this.track.videoId || s.status !== "playing" || s.mode !== "audio" || s.durationMs <= 0) return;
    if (this.tail && this.tail.generation !== this.generation) this.dropTail();
    const span = this.spanMs();
    const remaining = s.durationMs - s.positionMs;
    if (remaining > span + prepareLeadMs) { this.dropTail(); return; } // e.g. dragged back from the end
    if (this.repeat === "one" || settings.afterEnd !== "next") return;
    const cursor = this.cursorAt(1);
    const next = cursor === undefined ? null : this.queue[this.order[cursor]];
    if (!next && this.repeat !== "all") return; // the list ends here: nothing follows

    if (!this.tail) {
      if (settings.transition === "crossfade" && next && cursor !== undefined && next.videoId !== this.track.videoId) {
        this.tail = { generation: this.generation, phase: "preparing", next, cursor, switchId: ++this.switchIds };
        void this.prepareNext(this.tail);
      } else if (remaining <= span) {
        this.fadeTail(remaining);
      }
      return;
    }
    if (remaining > span) return;
    if (this.tail.phase === "ready") void this.crossInto(this.tail, remaining);
    else if (this.tail.phase === "preparing" || this.tail.phase === "failed") {
      // Not ready in time (the next track still needed yt-dlp): fade out, then fade it in.
      this.dropTail();
      this.fadeTail(remaining);
    }
  }

  private fadeTail(remaining: number): void {
    this.tail = { generation: this.generation, phase: "fading", next: null, cursor: -1, switchId: 0 };
    void backend().playback.fade(0, Math.max(0, remaining - 150)).catch(() => {});
  }

  private async prepareNext(tail: Tail): Promise<void> {
    const track = tail.next!;
    try {
      await backend().playback.prepare({
        switchId: tail.switchId, videoId: track.videoId, mode: "audio",
        title: track.title, artist: track.artists.map(artist => artist.name).join(", "),
      });
      if (this.tail === tail) tail.phase = "ready";
      else void backend().playback.cancelPreparation(tail.switchId).catch(() => {});
    } catch {
      if (this.tail === tail) tail.phase = "failed";
    }
  }

  /** Start the prepared next track over this one; the player shows it from the first moment. */
  private async crossInto(tail: Tail, remaining: number): Promise<void> {
    tail.phase = "crossing";
    const generation = ++this.generation;
    this.loading = true;
    try {
      const snapshot = await backend().playback.crossfade(tail.switchId, Math.min(this.spanMs(), remaining));
      if (generation !== this.generation) return;
      this.cursor = tail.cursor;
      this.follow(tail.next!);
      if (this.tail === tail) this.tail = null;
      this.loading = false;
      this.apply(snapshot);
      void this.preloadAround(generation);
    } catch {
      if (generation !== this.generation) return;
      this.loading = false;
      // Could not start the overlap: fade this one out instead; the next fades in after it.
      if (this.tail === tail) this.fadeTail(remaining);
    }
  }

  /** Resolve the tracks a skip is likely to land on, one at a time in the background: the next,
   *  the previous, then the one after next. Stops as soon as another track starts. */
  private async preloadAround(generation: number): Promise<void> {
    const wanted = new Set<string>();
    for (const offset of [1, -1, 2]) {
      const track = this.neighbour(offset);
      if (!track || track.videoId === this.track?.videoId || wanted.has(track.videoId)) continue;
      wanted.add(track.videoId);
      if (generation !== this.generation) return;
      await backend().playback.preload(track.videoId).catch(() => {});
    }
  }

  /** The track `offset` steps away in play order, following the same wrap rules as skipping. */
  private neighbour(offset: number): TrackItem | undefined {
    const index = this.cursorAt(offset);
    return index === undefined ? undefined : this.queue[this.order[index]];
  }

  /** The position in play order `offset` steps away, with the wrap rules of skipping. */
  private cursorAt(offset: number): number | undefined {
    const length = this.order.length;
    if (!length) return undefined;
    let index = this.cursor + offset;
    if (index < 0 || index >= length) {
      // Past either end a reshuffle picks an unknown track; otherwise the list wraps on repeat.
      if (this.shuffle || this.repeat === "off") return undefined;
      index = ((index % length) + length) % length;
    }
    return index;
  }

  private apply(snapshot: PlaybackSnapshot): void {
    // While a new track loads, or before the resumed one is loaded, answers about another item
    // (a pause, a poll) are stale; only the volume they report is current. So are they after the
    // current track failed to load: the host still holds the previous item (or nothing), and the
    // failure has to stay on screen until something else is played.
    const failedHere = this.snapshot.status === "error" && this.snapshot.videoId === this.track?.videoId;
    if ((this.loading || this.resumeAt !== null || failedHere) && snapshot.videoId !== this.track?.videoId) {
      this.snapshot = { ...this.snapshot, volume: snapshot.volume };
      return;
    }
    const wasEnded = this.snapshot.status === "ended";
    this.snapshot = snapshot;
    if (snapshot.status === "ended" && !wasEnded && snapshot.videoId === this.track?.videoId) void this.finished();
    else this.watchTail();
    const wanted = !this.track ? 0 : this.playing ? activePollMs : idlePollMs;
    if (wanted !== this.timerMs) {
      if (this.timer !== null) clearInterval(this.timer);
      this.timer = wanted ? window.setInterval(() => void this.poll(), wanted) : null;
      this.timerMs = wanted;
    }
  }

  private async poll(): Promise<void> {
    if (this.loading || this.resumeAt !== null) return;
    try {
      const snapshot = await backend().playback.state();
      if (this.loading) return;
      this.apply(snapshot);
    } catch {
      // A transient host error leaves the last snapshot in place; the next poll retries.
    }
  }
}

export const playback = new Playback();
