<script lang="ts">
  // Decision D19: the playing track's cover at the bottom right of home and the overview, shown
  // while the selection rests elsewhere. Hovering it (or focusing the button) slides out the
  // locate button to its left; only the button acts. The cover stays put under the pointer.
  import { fade } from "svelte/transition";
  import Cover from "../components/Cover.svelte";
  import Icon from "../components/Icon.svelte";
  import { t } from "../i18n";
  import { locator } from "../state/locate.svelte";
  import { playback } from "../state/playback.svelte";

  const track = $derived(playback.track);
  const label = $derived(track ? t(`定位到正在播放：${track.title}`, `Show what’s playing: ${track.title}`) : "");
</script>

{#if locator.offered && track}
  <div class="locator" transition:fade={{ duration: 140 }}>
    <button type="button" class="go" aria-label={label} title={label} onclick={() => locator.go()}>
      <Icon name="locate" size="16px" />
      <span class="dot" aria-hidden="true"></span>
    </button>
    <span class="art" title={track.title}><Cover src={track.thumbnailSquareUrl} size="32px" radius="7px" /></span>
  </div>
{/if}

<style>
  .locator {
    display: flex; align-items: center; justify-content: flex-end; padding: 4px; border-radius: 12px;
    background: var(--glass-strong); border: 1px solid var(--glass-line); box-shadow: var(--glass-shadow);
    backdrop-filter: blur(var(--blur)) saturate(var(--saturate));
    -webkit-backdrop-filter: blur(var(--blur)) saturate(var(--saturate));
  }
  /* Emerald ring: this is the playing track (design §2). */
  .art { display: block; border-radius: 7px; box-shadow: 0 0 0 1.5px var(--playing); }
  /* Collapsed to nothing until the pill is hovered or the button focused; it folds back a moment
     after the pointer leaves, so moving onto it from the cover never misses. */
  .go {
    position: relative; display: grid; place-items: center; flex: none;
    width: 0; height: 32px; margin-right: 0; padding: 0; border: 0; border-radius: var(--radius-pill);
    overflow: hidden; opacity: 0; cursor: pointer; background: transparent; color: var(--ink);
    transition: width var(--dur-med) var(--ease) 300ms, margin var(--dur-med) var(--ease) 300ms, opacity var(--dur-fast) var(--ease) 300ms;
  }
  .locator:hover .go, .go:focus-visible {
    width: 32px; margin-right: 4px; opacity: 1; transition-delay: 0ms;
  }
  .go:hover { background: var(--hover); }
  .go:active { background: var(--press); }
  .go:focus-visible { outline: none; background: var(--hover); }
  .go :global(svg) { flex: none; }
  .dot { position: absolute; width: 4px; height: 4px; border-radius: 50%; background: var(--playing); left: 50%; top: 50%; transform: translate(-50%, -50%); }
</style>
