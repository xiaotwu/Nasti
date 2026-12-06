<script lang="ts">
  // Mounts the 3D archive once, behind every page (the detail page reuses the extracted cassette).
  // Data flows one way each: library/theme/route → scene, scene selection → library.
  import { onDestroy, onMount, untrack } from "svelte";
  import { createArchiveScene, type ArchiveScene } from "@nasti/nasti-scene";
  import type { SceneSelection } from "../../../../contracts/scene-bridge";
  import type { TrackItem } from "../ipc/backend";
  import { t } from "../i18n";
  import { attachScene, takePendingFocus } from "../state/archive";
  import { hover } from "../state/hover.svelte";
  import { backend } from "../state/backend";
  import { library } from "../state/library.svelte";
  import { playback } from "../state/playback.svelte";
  import { ui } from "../state/ui.svelte";
  import { theme } from "../theme/theme.svelte";
  import { settings } from "../state/settings.svelte";

  let container = $state<HTMLElement>();
  let scene = $state<ArchiveScene | null>(null);
  let failed = $state(false);


  function onSelection(selection: SceneSelection) {
    const column = library.columns.findIndex(c => c.playlistId === selection.playlistId);
    if (column < 0) return;
    // Write only real changes: the scene reports back on every call made to it.
    if (library.column !== column) library.column = column;
    if (library.track !== selection.trackIndex) library.track = selection.trackIndex;
    if (selection.extracted && selection.activate) {
      const tracks = library.columns[column].tracks;
      const track = tracks[selection.trackIndex];
      if (track) void playback.play(track, tracks);
      ui.detailTrack = track ?? null;
      ui.go("detail");
    }
  }

  onMount(async () => {
    const instance = createArchiveScene({
      archive: t("歌曲档案阵列", "Track archive"),
      detail: t("播放详情档案", "Playback detail"),
      inspection: t("360° 档案拆解", "360° cassette inspection"),
    });
    try {
      await instance.mount(container!);
    } catch {
      failed = true;
      return;
    }

    instance.setSelectionListener(onSelection);
    instance.setHoverListener(value => hover.set(value));
    scene = instance;
    attachScene(instance);
  });

  onDestroy(() => {
    attachScene(null);
    scene?.dispose();
  });

  // Scene calls run untracked: the scene reports its selection back synchronously (onSelection
  // reads and writes `library`), and those reads must not become dependencies of the effect
  // that made the call, or effects re-trigger each other and reset the scene (e.g. the viewer's
  // disassembly) many times a second.
  const tell = (call: (scene: ArchiveScene) => void) => { if (scene) untrack(() => call(scene!)); };

  // Signed out or empty: an empty column list keeps the decorative archive (decision D3).
  $effect(() => {
    const columns = $state.snapshot(library.columns);
    tell(s => {
      s.setColumns(columns);
      // A selection asked for before the scene had these columns (the last session at launch).
      const focus = takePendingFocus();
      const target = focus && columns.find(column => column.playlistId === focus.playlistId);
      if (focus && target) s.focusTrack(target.columnIndex, focus.track);
    });
  });
  $effect(() => { scene?.setTheme(theme.resolved); });
  // Settings (design §7): motion, wrapping at the ends, 3D quality, power saving.
  $effect(() => { scene?.setReducedMotion(settings.reducedMotion); });
  $effect(() => { scene?.setArchiveNavigation(settings.wrapPlaylists, settings.wrapTracks); });
  $effect(() => { scene?.setQualityPreset(settings.quality); });
  $effect(() => { scene?.setSuperPerformance(settings.powerSaving); });
  // Detail: extract the cassette of the detail track. A track that is not in the library (e.g. from
  // search) gets a cassette of its own (decision D15); the archive stays as it was.
  $effect(() => {
    if (!scene) return;
    const viewing = ui.route === "viewer";
    const open = ui.route === "detail" || viewing;
    const track = open ? ui.detailTrack : null;
    const place = locate(track);
    const columnIndex = place ? library.columns[place.column].columnIndex : -1;
    const loose = track && !place ? $state.snapshot(track) : null;
    tell(s => {
      if (place) {
        s.setLooseTrack(null);
        s.focusTrack(columnIndex, place.index, true);
      } else if (loose) {
        s.setLooseTrack(loose);
        s.setViewMode("detail-extracted");
      } else {
        // Back to the archive first, so a loose cassette sinks away rather than vanishing.
        s.setViewMode("archive-array");
        s.setLooseTrack(null);
      }
      // Design §12: the viewer opens on the same cassette, centred and assembled.
      if (viewing && (place || loose)) s.setViewMode("disassembly-360");
    });
  });
  $effect(() => { const open = ui.route === "viewer" && ui.viewerExploded; tell(s => s.setDisassembled(open)); });

  function locate(track: TrackItem | null): { column: number; index: number } | null {
    if (!track) return null;
    const key = track.entryId ?? track.videoId;
    // Prefer the column currently shown, then any column holding this exact entry, then the same video.
    const order = [library.column, ...library.columns.keys()];
    for (const column of order) {
      const index = library.columns[column]?.tracks.findIndex(item => (item.entryId ?? item.videoId) === key) ?? -1;
      if (index >= 0) return { column, index };
    }
    for (const column of order) {
      const index = library.columns[column]?.tracks.findIndex(item => item.videoId === track.videoId) ?? -1;
      if (index >= 0) return { column, index };
    }
    return null;
  }
  // Resolve the cassette you are resting on (selected, or under the mouse) ahead of a play, so
  // it starts at once: a cold YouTube stream takes ~5 s to open. Debounced so browsing past
  // cassettes resolves nothing.
  const resting = $derived(hover.current?.track.videoId ?? library.selected?.videoId ?? null);
  $effect(() => {
    const videoId = resting;
    if (!videoId || ui.route !== "home") return;
    const timer = setTimeout(() => void backend().playback.preload(videoId).catch(() => {}), 700);
    return () => clearTimeout(timer);
  });
  // Overview and Settings cover the archive entirely; stop rendering frames while they are shown.
  const covered = $derived(ui.route === "overview" || ui.route === "settings" || ui.route === "vault");
  $effect(() => { scene?.setPowerSavingPaused(covered); });
  $effect(() => {
    const track = playback.track;
    const column = library.columns.find(c => c.tracks.some(item => item.videoId === track?.videoId));
    const index = column?.tracks.findIndex(item => item.videoId === track?.videoId) ?? -1;
    const entry = column && index >= 0 ? column.tracks[index].entryId ?? `${column.tracks[index].videoId}:${index}` : null;
    const playing = column && entry ? { playlistId: column.playlistId, entryId: entry } : null;
    tell(s => s.setPlayingTrack(playing));
  });
</script>

<div class="scene" class:hidden={covered} bind:this={container} aria-hidden={failed}></div>
{#if failed}
  <p class="fallback">{t("3D 档案阵列无法启动，可从曲库总览浏览歌单。", "The 3D archive could not start. Browse playlists from the library overview.")}</p>
{/if}

<style>
  .scene { position: absolute; inset: 0; }
  /* Covered pages are opaque: the scene just stops drawing (setPowerSavingPaused). Fading the
     canvas out as well made WebKit drop its layer and rebuild it, stalling the way back. */
  .scene.hidden { pointer-events: none; }
  .scene :global(canvas) { display: block; width: 100%; height: 100%; outline: none; }
  .fallback { position: absolute; inset: 0; display: grid; place-items: center; margin: 0; color: var(--ink-3); }
</style>
