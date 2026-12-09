// Decision D21: sound effects. A preset (or a custom ten-band equaliser) applied by the host to
// everything played, kept between sessions.
import { backend } from "./backend";

export const eqBands = ["32", "64", "125", "250", "500", "1k", "2k", "4k", "8k", "16k"] as const;
export const eqLimitDb = 12;

export type SoundPreset = "original" | "bass" | "vocal" | "bright" | "wide" | "night" | "custom";
type Effect = { gains: number[]; widen: boolean; night: boolean };

const flat = () => eqBands.map(() => 0);
/** Every preset except custom; widen and night also have a curve of their own. */
export const presets: Record<Exclude<SoundPreset, "custom">, Effect> = {
  original: { gains: flat(), widen: false, night: false },
  bass: { gains: [6, 5.5, 3.5, 1.5, 0, 0, 0, 0, 0, 0], widen: false, night: false },
  vocal: { gains: [-2, -1.5, -1, 0, 1.5, 3, 3.5, 2.5, 1, 0], widen: false, night: false },
  bright: { gains: [0, 0, 0, 0, 0, 0.5, 1.5, 2.5, 3.5, 4], widen: false, night: false },
  wide: { gains: flat(), widen: true, night: false },
  night: { gains: [-2, -1.5, -0.5, 0, 0, 0, 0, 0, 0, 0], widen: false, night: true },
};
const names = ["original", "bass", "vocal", "bright", "wide", "night", "custom"] as const;

const clampDb = (value: number) =>
  Math.round(Math.max(-eqLimitDb, Math.min(eqLimitDb, Number.isFinite(value) ? value : 0)) * 2) / 2;

function storedCustom(): number[] {
  try {
    const value: unknown = JSON.parse(localStorage.getItem("nasti.soundCustom") ?? "null");
    if (Array.isArray(value) && value.length === eqBands.length) return value.map(gain => clampDb(Number(gain)));
  } catch { /* fall through */ }
  return flat();
}

class Sound {
  preset = $state<SoundPreset>((names as readonly string[]).includes(localStorage.getItem("nasti.sound") ?? "")
    ? localStorage.getItem("nasti.sound") as SoundPreset : "original");
  /** The custom curve, kept while another preset is chosen. */
  custom = $state<number[]>(storedCustom());
  /** The last preset with a curve of its own, offered as a starting point for custom. */
  basis = $state<"bass" | "vocal" | "bright" | "night" | null>(null);
  /** The curve that is playing: a preset's, or the custom one. */
  gains = $derived(this.preset === "custom" ? this.custom : presets[this.preset].gains);

  private effect(): Effect {
    return this.preset === "custom" ? { gains: this.custom, widen: false, night: false } : presets[this.preset];
  }

  /** Send the current choice to the host (at launch, and after every change). */
  async apply(): Promise<void> {
    const { gains, widen, night } = this.effect();
    await backend().playback.setSound({ gains: [...gains], widen, night }).catch(() => {});
  }

  choose(preset: SoundPreset): void {
    if (preset === "bass" || preset === "vocal" || preset === "bright" || preset === "night") this.basis = preset;
    this.preset = preset;
    localStorage.setItem("nasti.sound", preset);
    void this.apply();
  }

  /** Set one band of the custom curve (choosing custom if it was not). */
  setBand(index: number, db: number): void {
    if (index < 0 || index >= eqBands.length) return;
    this.custom = this.custom.map((gain, at) => (at === index ? clampDb(db) : gain));
    localStorage.setItem("nasti.soundCustom", JSON.stringify(this.custom));
    this.choose("custom");
  }

  /** Replace the custom curve: flat, or a preset's as a starting point. */
  startFrom(preset: Exclude<SoundPreset, "custom">): void {
    this.custom = [...presets[preset].gains];
    localStorage.setItem("nasti.soundCustom", JSON.stringify(this.custom));
    this.choose("custom");
  }
}

export const sound = new Sound();
