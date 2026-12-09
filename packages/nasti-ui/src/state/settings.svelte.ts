// User preferences (design §7). Persisted locally; each one is applied where it matters:
// playback (after-end), the archive (wrapping, motion, quality), the detail page (silhouette).
import type { SceneQualityPreset } from "@nasti/nasti-scene";
import { defaultShortcuts, loadShortcutBindings, type ShortcutAction, type ShortcutBindings } from "./shortcut-bindings";

const read = <T extends string>(key: string, allowed: readonly T[], fallback: T): T => {
  const value = localStorage.getItem(key);
  return (allowed as readonly string[]).includes(value ?? "") ? value as T : fallback;
};
const write = (key: string, value: string) => localStorage.setItem(key, value);

/** Crossfade length: whole seconds, 1–12 (decision D20). */
export const transitionRange = { min: 1, max: 12, fallback: 4 } as const;
const clampSeconds = (value: number) =>
  Math.round(Math.min(transitionRange.max, Math.max(transitionRange.min, Number.isFinite(value) ? value : transitionRange.fallback)));
const storedSeconds = () => {
  const value = Number(localStorage.getItem("nasti.transitionSec") ?? NaN);
  return Number.isFinite(value) ? clampSeconds(value) : transitionRange.fallback;
};

class Settings {
  /** When the current track finishes: go on to the next, or stop on it. */
  afterEnd = $state(read("nasti.afterEnd", ["next", "stop"] as const, "next"));
  /** Archive: wrap around at the ends of a playlist (left/right) and of the library (up/down). */
  wrapTracks = $state(read("nasti.wrapTracks", ["on", "off"] as const, "on") === "on");
  wrapPlaylists = $state(read("nasti.wrapPlaylists", ["on", "off"] as const, "on") === "on");
  motion = $state(read("nasti.motion", ["standard", "reduced"] as const, "standard"));
  quality = $state<SceneQualityPreset>(read("nasti.quality", ["performance", "balanced", "high", "ultra"] as const, "high"));
  powerSaving = $state(read("nasti.powerSaving", ["on", "off"] as const, "off") === "on");
  silhouette = $state(read("nasti.silhouette", ["on", "off"] as const, "on") === "on");
  /** Show a translation under each lyric line when the lyrics have one. */
  lyricTranslations = $state(read("nasti.lyricTranslations", ["on", "off"] as const, "on") === "on");
  /** Decision D20: how one track gives way to the next, and over how many seconds. */
  transition = $state(read("nasti.transition", ["off", "fade", "crossfade"] as const, "crossfade"));
  transitionSec = $state(storedSeconds());
  shortcuts = $state<ShortcutBindings>(loadShortcutBindings(localStorage.getItem("nasti.shortcuts")));

  private systemReduced = $state(matchMedia("(prefers-reduced-motion: reduce)").matches);
  /** The system or the app asks for less motion (design §8: either one is enough). */
  reducedMotion = $derived(this.motion === "reduced" || this.systemReduced);

  constructor() {
    matchMedia("(prefers-reduced-motion: reduce)").addEventListener("change", event => { this.systemReduced = event.matches; });
    $effect.root(() => {
      $effect(() => {
        if (this.reducedMotion) document.documentElement.dataset.motion = "reduced";
        else delete document.documentElement.dataset.motion;
      });
    });
  }

  setAfterEnd(value: "next" | "stop") { this.afterEnd = value; write("nasti.afterEnd", value); }
  setWrapTracks(on: boolean) { this.wrapTracks = on; write("nasti.wrapTracks", on ? "on" : "off"); }
  setWrapPlaylists(on: boolean) { this.wrapPlaylists = on; write("nasti.wrapPlaylists", on ? "on" : "off"); }
  setMotion(value: "standard" | "reduced") { this.motion = value; write("nasti.motion", value); }
  setQuality(value: SceneQualityPreset) { this.quality = value; write("nasti.quality", value); }
  setPowerSaving(on: boolean) { this.powerSaving = on; write("nasti.powerSaving", on ? "on" : "off"); }
  setSilhouette(on: boolean) { this.silhouette = on; write("nasti.silhouette", on ? "on" : "off"); }
  setTransition(value: "off" | "fade" | "crossfade") { this.transition = value; write("nasti.transition", value); }
  setTransitionSec(seconds: number) {
    this.transitionSec = clampSeconds(seconds);
    write("nasti.transitionSec", String(this.transitionSec));
  }
  setLyricTranslations(on: boolean) { this.lyricTranslations = on; write("nasti.lyricTranslations", on ? "on" : "off"); }

  bind(action: ShortcutAction, chord: string | null): void {
    this.shortcuts = { ...this.shortcuts, [action]: chord };
    write("nasti.shortcuts", JSON.stringify(this.shortcuts));
  }
  resetShortcuts(): void {
    this.shortcuts = { ...defaultShortcuts };
    localStorage.removeItem("nasti.shortcuts");
  }
}

export const settings = new Settings();
