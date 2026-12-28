import { expect, test, vi } from "vitest";
import type { PlaylistColumn } from "../src/ipc/backend";
import { songFrom } from "../src/state/link.svelte";

test("a song from the phone is taken apart carefully", () => {
  const song = songFrom({ videoId: "SJKoWAd5ySo", title: "晴天", artists: ["周杰倫", 3], album: "葉惠美", durationSec: 269.4, thumbnailSquareUrl: "http://elsewhere/x.jpg" })!;
  expect(song.artists.map(artist => artist.name)).toEqual(["周杰倫"]);
  expect(song.album?.name).toBe("葉惠美");
  expect(song.durationSec).toBe(269);
  expect(song.thumbnailSquareUrl).toBe("https://i.ytimg.com/vi/SJKoWAd5ySo/hqdefault.jpg");
  for (const bad of [null, {}, { videoId: "../../etc" }, { videoId: 5 }, "SJKoWAd5ySo"]) expect(songFrom(bad)).toBeNull();
});

async function fresh() {
  vi.resetModules();
  localStorage.clear();
  const fake = await import("./fake-backend");
  const host = fake.fakeBackend();
  const { playback } = await import("../src/state/playback.svelte");
  const { library } = await import("../src/state/library.svelte");
  const { phoneLink } = await import("../src/state/link.svelte");
  return { ...fake, host, playback, library, phoneLink };
}
const song = { videoId: "bbbbbbbbbbb", title: "b", artists: ["x"], durationSec: 200 };

test("a song handed over goes on where it was, in its playlist if that is here", async () => {
  const { host, playback, library, phoneLink, track } = await fresh();
  library.columns = [{ playlistId: "PL", title: "PL", columnIndex: 0, isEditable: true, tracks: [track("aaaaaaaaaaa"), track("bbbbbbbbbbb")] } as unknown as PlaylistColumn];
  void phoneLink.obey({ type: "take", song, playlistId: "PL", positionMs: 61_000 });
  await vi.waitFor(() => expect(host.playback.load).toHaveBeenCalled());
  expect(host.playback.load.mock.calls[0][0]).toMatchObject({ videoId: "bbbbbbbbbbb", positionMs: 61_000 });
  expect(playback.queue.length).toBe(2);
  expect(playback.track?.entryId).toBe("entry-bbbbbbbbbbb");
});

test("a song from elsewhere plays alone, and nonsense does nothing", async () => {
  const { host, playback, phoneLink } = await fresh();
  await phoneLink.obey({ type: "take", song: { videoId: "../x" }, positionMs: 1 });
  await phoneLink.obey({ type: "command", action: "format-disk" });
  await phoneLink.obey({ type: "command", action: "pause" });
  expect(host.playback.load).not.toHaveBeenCalled();
  void phoneLink.obey({ type: "take", song, playlistId: "elsewhere", positionMs: -5 });
  await vi.waitFor(() => expect(host.playback.load).toHaveBeenCalled());
  expect(playback.queue.map(item => item.videoId)).toEqual(["bbbbbbbbbbb"]);
});
