// Search sidebar state (design §4, decision D2).
// Two scopes: `library` filters your playlists and subscriptions instantly as you type;
// `youtube` searches online on Enter and needs no sign-in. A pasted playlist link in either
// scope opens a preview that can be subscribed to.
import type { PlaylistColumn, SearchResults, TrackItem } from "../ipc/backend";
import { account } from "./account.svelte";
import { backend } from "./backend";
import { library } from "./library.svelte";
import { playlistReference } from "./links";

export type SearchScope = "library" | "youtube";
export type SearchFilter = "all" | "songs" | "videos" | "playlists";

export interface LibraryHit { track: TrackItem; column: number; index: number }

type Remote = { status: "idle" } | { status: "loading"; query: string } | { status: "error"; query: string; message: string }
  | { status: "done"; query: string; results: SearchResults };
type Preview = { status: "idle" } | { status: "loading"; reference: string } | { status: "error"; reference: string; message: string }
  | { status: "done"; reference: string; playlist: PlaylistColumn };

const normalise = (text: string) => text.trim().toLowerCase();

class Search {
  query = $state("");
  scope = $state<SearchScope>("library");
  filter = $state<SearchFilter>("all");
  remote = $state<Remote>({ status: "idle" });
  preview = $state<Preview>({ status: "idle" });
  subscribing = $state(false);
  subscribeError = $state<string | null>(null);
  /** Key of the warm-gold selected row: `track:<entryId|videoId>` or `list:<playlistId>`. */
  selected = $state<string | null>(null);

  link = $derived(playlistReference(this.query));
  /** Signed out there is no library to search, so the scope is YouTube. */
  effectiveScope = $derived<SearchScope>(account.status === "signed-in" && library.columns.length ? this.scope : "youtube");

  libraryTracks = $derived.by<LibraryHit[]>(() => {
    const needle = normalise(this.query);
    if (!needle || this.link) return [];
    const hits: LibraryHit[] = [];
    library.columns.forEach((column, columnIndex) => column.tracks.forEach((track, index) => {
      const text = `${track.title} ${track.artists.map(a => a.name).join(" ")} ${track.album?.name ?? ""}`;
      if (normalise(text).includes(needle)) hits.push({ track, column: columnIndex, index });
    }));
    return hits;
  });

  libraryPlaylists = $derived.by<{ column: PlaylistColumn; index: number }[]>(() => {
    const needle = normalise(this.query);
    if (!needle || this.link) return [];
    return library.columns.map((column, index) => ({ column, index }))
      .filter(({ column }) => normalise(`${column.title} ${column.subtitle ?? ""}`).includes(needle));
  });

  private generation = 0;

  /** Enter / search button. Library scope filters live, so only links and YouTube need a request. */
  async submit(): Promise<void> {
    if (this.link) return this.openPreview(this.query);
    if (this.effectiveScope === "youtube") return this.searchOnline();
  }

  async searchOnline(): Promise<void> {
    const query = this.query.trim();
    if (!query) return;
    const generation = ++this.generation;
    this.remote = { status: "loading", query };
    try {
      const results = await backend().search(query, "all");
      if (generation === this.generation) this.remote = { status: "done", query, results };
    } catch (error) {
      if (generation === this.generation) this.remote = { status: "error", query, message: String(error) };
    }
  }

  async openPreview(reference: string): Promise<void> {
    const generation = ++this.generation;
    this.subscribeError = null;
    this.preview = { status: "loading", reference };
    try {
      const playlist = await backend().library.previewPlaylist(reference);
      if (generation === this.generation) this.preview = { status: "done", reference, playlist };
    } catch (error) {
      if (generation === this.generation) this.preview = { status: "error", reference, message: String(error) };
    }
  }

  closePreview(): void {
    this.generation++;
    this.preview = { status: "idle" };
  }

  isSubscribed(playlistId: string): boolean {
    return library.columns.some(column => column.playlistId === playlistId);
  }

  async subscribe(reference: string): Promise<void> {
    this.subscribing = true;
    this.subscribeError = null;
    try {
      await backend().library.subscribe(reference);
      await library.refresh();
    } catch (error) {
      this.subscribeError = String(error);
    } finally {
      this.subscribing = false;
    }
  }

  switchToYoutube(): void {
    this.scope = "youtube";
    void this.searchOnline();
  }

  clear(): void {
    this.query = "";
    this.generation++;
    this.remote = { status: "idle" };
    this.preview = { status: "idle" };
    this.selected = null;
  }
}

export const search = new Search();
