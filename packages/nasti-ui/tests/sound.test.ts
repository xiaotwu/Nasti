import { describe, expect, it, vi } from "vitest";

// Decision D21: sound effects.
async function fresh(stored: Record<string, string> = {}) {
  vi.resetModules();
  localStorage.clear();
  for (const [key, value] of Object.entries(stored)) localStorage.setItem(key, value);
  const fake = await import("./fake-backend");
  const host = fake.fakeBackend();
  const { sound, presets } = await import("../src/state/sound.svelte");
  return { host, sound, presets };
}

describe("sound effects", () => {
  it("starts with the original sound and sends a flat curve", async () => {
    const { host, sound } = await fresh();
    expect(sound.preset).toBe("original");
    await sound.apply();
    expect(host.playback.setSound).toHaveBeenLastCalledWith({ gains: Array(10).fill(0), widen: false, night: false });
  });

  it("sends a preset's curve and effects, and remembers it", async () => {
    const { host, sound, presets } = await fresh();
    sound.choose("night");
    expect(host.playback.setSound).toHaveBeenLastCalledWith({ gains: presets.night.gains, widen: false, night: true });
    sound.choose("wide");
    expect(host.playback.setSound).toHaveBeenLastCalledWith(expect.objectContaining({ widen: true, night: false }));
    expect(localStorage.getItem("nasti.sound")).toBe("wide");
  });

  it("moving a band switches to custom, clamps to ±12 dB in half steps, and keeps the curve", async () => {
    const { host, sound } = await fresh();
    sound.choose("bass");
    sound.setBand(0, 20);
    sound.setBand(9, -3.3);
    expect(sound.preset).toBe("custom");
    expect(sound.custom[0]).toBe(12);
    expect(sound.custom[9]).toBe(-3.5);
    expect(host.playback.setSound).toHaveBeenLastCalledWith(expect.objectContaining({ widen: false, night: false }));

    const again = await fresh({ "nasti.sound": "custom", "nasti.soundCustom": localStorage.getItem("nasti.soundCustom")! });
    expect(again.sound.preset).toBe("custom");
    expect(again.sound.gains[0]).toBe(12);
  });

  it("offers the last preset with a curve as a starting point for custom", async () => {
    const { sound, presets } = await fresh();
    sound.choose("vocal");
    sound.choose("wide"); // no curve of its own: not a starting point
    expect(sound.basis).toBe("vocal");
    sound.startFrom("vocal");
    expect([sound.preset, sound.custom]).toEqual(["custom", presets.vocal.gains]);
    sound.startFrom("original");
    expect(sound.custom).toEqual(Array(10).fill(0));
  });

  it("ignores a damaged stored curve", async () => {
    const { sound } = await fresh({ "nasti.sound": "custom", "nasti.soundCustom": "[1,2" });
    expect(sound.gains).toEqual(Array(10).fill(0));
  });
});
