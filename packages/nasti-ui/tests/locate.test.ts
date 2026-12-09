import { describe, expect, it, vi } from "vitest";
import type { PlaylistColumn, TrackItem } from "../src/ipc/backend";

// Decision D19: the playing track's cover offers to select it on home and the overview.
async function fresh() {
  vi.resetModules();
  localStorage.clear();
  const fake = await import("./fake-backend");
  const host = fake.fakeBackend();
  const { playback } = await import("../src/state/playback.svelte");
  const { library } = await import("../src/state/library.svelte");
  const { ui } = await import("../src/state/ui.svelte");
  const { locator, placeInLibrary, registerOverview } = await import("../src/state/locate.svelte");
  const shared = fake.track("sssssssssss", { entryId: "PL-a-shared" });
  const songs = ["aaaaaaaaaaa", "bbbbbbbbbbb"].map(id => fake.track(id));
  const again = { ...shared, entryId: "PL-b-shared" };
  library.columns = [column("PL-a", [shared, ...songs]), column("PL-b", [fake.track("zzzzzzzzzzz"), again], 1)];
  library.column = 0;
  library.track = 0;
  ui.route = "home";
  return { ...fake, host, playback, library, ui, locator, placeInLibrary, registerOverview, songs, shared, again };
}

const column = (playlistId: string, tracks: TrackItem[], columnIndex = 0) =>
  ({ playlistId, title: playlistId, columnIndex, tracks, isEditable: true }) as unknown as PlaylistColumn;

describe("show what's playing", () => {
  it("finds the exact entry it was played from, even when the song is in another playlist too", async () => {
    const { placeInLibrary, again, shared } = await fresh();
    expect(placeInLibrary(again)).toEqual({ column: 1, index: 1 });
    expect(placeInLibrary(shared)).toEqual({ column: 0, index: 0 });
  });

  it("finds a search result by its video, in the archive's current playlist first", async () => {
    const { placeInLibrary, library, track, shared } = await fresh();
    const loose = track(shared.videoId, { entryId: undefined });
    expect(placeInLibrary(loose)).toEqual({ column: 0, index: 0 });
    library.column = 1;
    expect(placeInLibrary(loose)).toEqual({ column: 1, index: 1 });
    expect(placeInLibrary(track("nnnnnnnnnnn", { entryId: undefined }))).toBeNull();
  });

  it("is offered on home only while the selection is elsewhere, and selects the track", async () => {
    const { playback, library, ui, locator, songs, host, snapshot, settle } = await fresh();
    expect(locator.offered).toBe(false);                 // nothing playing
    void playback.play(songs[1], songs);
    host.loads[0].answer.resolve(snapshot(songs[1].videoId));
    await settle();
    expect(locator.offered).toBe(true);
    ui.panel = "search";
    expect(locator.offered).toBe(false);                 // a side panel covers the corner
    ui.panel = null;
    locator.go();
    expect([library.column, library.track]).toEqual([0, 2]);
    expect(locator.offered).toBe(false);
    ui.route = "settings";
    library.track = 0;
    expect(locator.offered).toBe(false);                 // not on other pages
  });

  it("stays hidden when the playing song is not in the library", async () => {
    const { playback, locator, track, host, snapshot, settle } = await fresh();
    const loose = track("nnnnnnnnnnn", { entryId: undefined });
    void playback.play(loose);
    host.loads[0].answer.resolve(snapshot(loose.videoId));
    await settle();
    expect(locator.offered).toBe(false);
  });

  it("asks the overview whether it already shows the place, and hands the jump to it", async () => {
    const { playback, ui, locator, registerOverview, again, host, snapshot, settle } = await fresh();
    void playback.play(again, [again]);
    host.loads[0].answer.resolve(snapshot(again.videoId));
    await settle();
    ui.route = "overview";
    expect(locator.offered).toBe(false);                 // overview not mounted
    let showing = false;
    const shown: unknown[] = [];
    const unregister = registerOverview({ showing: () => showing, show: place => { shown.push(place); } });
    expect(locator.offered).toBe(true);
    locator.go();
    expect(shown).toEqual([{ column: 1, index: 1 }]);
    showing = true;
    unregister();
    expect(locator.offered).toBe(false);
  });
});
