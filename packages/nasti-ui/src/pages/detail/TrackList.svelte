<script lang="ts">
  // List tab (design §6): the detail track's playlist in order. Clicking a row selects it (gold)
  // and moves the archive cassette; the trailing button plays. Selection and "playing" are per
  // occurrence, so a song entered twice shows each entry on its own.
  import { tick } from "svelte";
  import IconButton from "../../components/IconButton.svelte";
  import TrackRow from "../../components/TrackRow.svelte";
  import type { TrackItem } from "../../ipc/backend";
  import { t } from "../../i18n";
  import { playback } from "../../state/playback.svelte";
  import { progressiveCount } from "../../state/progressive.svelte";

  let { list, listKey, selected, onselect }: {
    list: TrackItem[];
    /** Identifies the list, so its scroll position survives switching tabs. */
    listKey: string;
    selected: TrackItem;
    onselect: (track: TrackItem) => void;
  } = $props();

  const key = (track: TrackItem) => track.entryId ?? track.videoId;
  const isPlaying = (track: TrackItem) =>
    playback.track ? key(playback.track) === key(track) : false;

  let scroller = $state<HTMLElement>();

  // Long playlists are built over a few frames; the first batch reaches the selected row (or the
  // saved scroll position), so restoring either works at once. 58 px is one row.
  const shown = progressiveCount(() => listKey, () => list.length, () => {
    const saved = positions.get(listKey);
    const selectedAt = list.findIndex(track => key(track) === key(selected));
    return Math.max(selectedAt + 24, saved === undefined ? 0 : Math.ceil(saved / 58) + 24);
  });

  // Restore this list's scroll position; on first open, bring the selected row into view.
  $effect(() => {
    const id = listKey;
    void tick().then(() => {
      if (!scroller) return;
      const saved = positions.get(id);
      if (saved !== undefined) scroller.scrollTop = saved;
      else scroller.querySelector<HTMLElement>("[data-selected='true']")?.scrollIntoView({ block: "center" });
    });
  });
</script>

<script module lang="ts">
  const positions = new Map<string, number>();
</script>

{#if !list.length}
  <p class="state">{t("该歌单暂无曲目", "This playlist has no tracks")}</p>
{:else}
  <div class="scroller" bind:this={scroller} onscroll={() => scroller && positions.set(listKey, scroller.scrollTop)}>
    <ol>
      {#each list.slice(0, shown.value) as track, index (key(track) + ":" + index)}
        <li data-selected={key(track) === key(selected)}>
          <span class="number">{String(index + 1).padStart(2, "0")}</span>
          <TrackRow {track} selected={key(track) === key(selected)} playing={isPlaying(track)}
            onselect={() => onselect(track)}>
            {#snippet actions()}
              <IconButton icon={isPlaying(track) && playback.playing ? "pause" : "play"} size="30px"
                label={isPlaying(track) && playback.playing ? t(`暂停 ${track.title}`, `Pause ${track.title}`) : t(`播放 ${track.title}`, `Play ${track.title}`)}
                onclick={() => (isPlaying(track) ? playback.toggle() : playback.play(track, list))} />
            {/snippet}
          </TrackRow>
        </li>
      {/each}
    </ol>
  </div>
{/if}

<style>
  .state { margin: 0; padding-top: 18vh; color: var(--ink-3); font-size: var(--text-lg); }
  .scroller { height: 100%; overflow-y: auto; scrollbar-width: thin; padding: 4px 8px 24px 0; }
  ol { list-style: none; margin: 0; padding: 0; display: grid; gap: 2px; }
  /* Rows off screen skip layout and paint until scrolled to (long playlists). */
  li { display: grid; grid-template-columns: 28px minmax(0, 1fr); align-items: center; content-visibility: auto; contain-intrinsic-size: auto 58px; }
  .number { font-size: var(--text-xs); color: var(--ink-3); font-variant-numeric: tabular-nums; text-align: right; padding-right: 8px; }
</style>
