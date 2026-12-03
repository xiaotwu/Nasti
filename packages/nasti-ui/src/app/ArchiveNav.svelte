<script lang="ts">
  // Design §3 "档案导航": up/down switch playlists; the ruler shows position in the playlist.
  // Click either side of the marker to step; press and drag along the ruler to scrub.
  import IconButton from "../components/IconButton.svelte";
  import { t } from "../i18n";
  import { library } from "../state/library.svelte";
  import { focusArchive, stepArchive } from "../state/archive";

  const count = $derived(library.current?.tracks.length ?? 0);
  const at = $derived(count > 1 ? library.track / (count - 1) : 0);
  // One tick per track while they stay legible; long playlists (hundreds of tracks) get an evenly
  // spaced ruler instead, or the ticks merge into a solid bar.
  const MAX_TICKS = 48;
  const ticks = $derived(Math.min(Math.max(count, 2) - 1, MAX_TICKS));
  let ruler = $state<HTMLElement>();
  let dragging = false;

  function indexAt(clientX: number): number {
    const box = ruler!.getBoundingClientRect();
    const fraction = Math.min(1, Math.max(0, (clientX - box.left) / box.width));
    return Math.round(fraction * (count - 1));
  }
  function down(event: PointerEvent) {
    if (count < 2) return;
    dragging = true;
    ruler!.setPointerCapture(event.pointerId);
    focusArchive(library.column, indexAt(event.clientX));
  }
  function move(event: PointerEvent) {
    if (dragging) { const index = indexAt(event.clientX); if (index !== library.track) focusArchive(library.column, index); }
  }
  function key(event: KeyboardEvent) {
    const steps: Record<string, number> = { ArrowLeft: -1, ArrowRight: 1, Home: -count, End: count };
    if (event.key in steps) {
      event.preventDefault();
      focusArchive(library.column, Math.max(0, Math.min(count - 1, library.track + steps[event.key])));
    }
  }
</script>

{#if library.current}
  <div class="nav">
    <IconButton icon="up" label={t("上一个歌单", "Previous playlist")} onclick={() => stepArchive(-1, 0)} />
    <div class="ruler" bind:this={ruler} role="slider" tabindex="0"
      aria-label={t("歌单内位置", "Position in playlist")}
      aria-valuemin={1} aria-valuemax={count} aria-valuenow={library.track + 1}
      aria-valuetext={library.selected?.title}
      style:--at="{at * 100}%" style:--ticks={ticks}
      onpointerdown={down} onpointermove={move}
      onpointerup={() => (dragging = false)} onpointercancel={() => (dragging = false)}
      onkeydown={key}>
      <span class="marker"></span>
    </div>
    <IconButton icon="down" label={t("下一个歌单", "Next playlist")} onclick={() => stepArchive(1, 0)} />
  </div>
{/if}

<style>
  .nav { display: flex; align-items: center; gap: var(--space-2); }
  .ruler {
    position: relative; flex: 1; min-width: 120px; height: 28px; cursor: grab; touch-action: none;
    /* Short ticks at every step, a longer one every fourth step (a ruler, not a solid bar). */
    background:
      repeating-linear-gradient(90deg, var(--ink-3) 0 1px, transparent 1px calc((100% - 1px) / var(--ticks)))
      center / 100% 7px no-repeat,
      repeating-linear-gradient(90deg, var(--ink-3) 0 1px, transparent 1px calc((100% - 1px) / var(--ticks) * 4))
      center / 100% 13px no-repeat;
    border-radius: 2px;
  }
  .ruler:active { cursor: grabbing; }
  .ruler:focus-visible { outline: none; box-shadow: 0 0 0 2px var(--hover); }
  .marker {
    position: absolute; top: 3px; bottom: 3px; left: var(--at); width: 2px; margin-left: -1px;
    background: var(--selected); border-radius: 1px;
    transition: left var(--dur-med) var(--ease);
  }
  .ruler:focus-visible .marker { width: 3px; }
</style>
