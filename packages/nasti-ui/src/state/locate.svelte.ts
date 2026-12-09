// "Back to what's playing" (decision D19): on home and the overview, a small cover of the
// current track sits at the bottom right while the selection is somewhere else; its button
// (or the shortcut) selects the playing track there, without opening it.
import type { TrackItem } from "../ipc/backend";
import { focusArchive } from "./archive";
import { library } from "./library.svelte";
import { playback } from "./playback.svelte";
import { ui } from "./ui.svelte";

/** A row of the library: column index and position in it. */
export type LibraryPlace = { column: number; index: number };

const occurrence = (track: TrackItem) => track.entryId ?? track.videoId;

/** Where `track` is in the library: this exact entry first (the playlist row it was played
 *  from), else the same video anywhere (a search result that is also in a playlist), looking
 *  in the archive's current playlist before the others. Null when the library lacks it. */
export function placeInLibrary(track: TrackItem | null): LibraryPlace | null {
  if (!track) return null;
  const columns = library.columns;
  const order = [library.column, ...columns.keys()].filter(column => columns[column]);
  const matches = [
    (item: TrackItem) => occurrence(item) === occurrence(track),
    (item: TrackItem) => item.videoId === track.videoId,
  ];
  for (const match of matches) {
    for (const column of order) {
      const index = columns[column].tracks.findIndex(match);
      if (index >= 0) return { column, index };
    }
  }
  return null;
}

/** The overview shows a place with its own selection and list; it registers how. */
export interface PlaceView {
  /** The place is the selected row of the playlist shown. */
  showing(place: LibraryPlace): boolean;
  /** Show that playlist, scroll to the row and select it. */
  show(place: LibraryPlace): void;
}

let overviewView = $state.raw<PlaceView | null>(null);

export function registerOverview(view: PlaceView): () => void {
  overviewView = view;
  return () => { if (overviewView === view) overviewView = null; };
}

class Locator {
  /** Where the current track (playing or paused) is in the library. */
  place = $derived(placeInLibrary(playback.track));

  /** The cover is offered on home (no side panel open) and the overview, while the selection
   *  rests somewhere else. */
  offered = $derived.by(() => {
    const place = this.place;
    if (!place) return false;
    if (ui.route === "home") return !ui.panel && (library.column !== place.column || library.track !== place.index);
    if (ui.route === "overview") return Boolean(overviewView && !overviewView.showing(place));
    return false;
  });

  /** Select the current track where you are (home or overview). Does nothing elsewhere. */
  go(): void {
    const place = this.place;
    if (!place) return;
    if (ui.route === "home") focusArchive(place.column, place.index);
    else if (ui.route === "overview") overviewView?.show(place);
  }
}

export const locator = new Locator();
