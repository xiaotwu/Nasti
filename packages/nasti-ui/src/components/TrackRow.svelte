<script lang="ts">
  // One track as a list row: cover, title, "artist · album", duration, trailing actions.
  // Gold outline = selected (design §2); emerald title + equaliser mark = this track is playing.
  import type { Snippet } from "svelte";
  import type { TrackItem } from "../ipc/backend";
  import { t } from "../i18n";
  import Cover from "./Cover.svelte";

  let { track, selected = false, playing = false, video = false, coverSize = "44px", onselect, ondblclick, actions }: {
    track: TrackItem;
    selected?: boolean;
    playing?: boolean;
    /** Marks a music-video result (search "videos"). */
    video?: boolean;
    coverSize?: string;
    onselect?: () => void;
    ondblclick?: () => void;
    actions?: Snippet;
  } = $props();

  const subtitle = $derived([track.artists.map(a => a.name).join(", "), track.album?.name].filter(Boolean).join(" · "));
  const duration = $derived(track.durationSec
    ? `${Math.floor(track.durationSec / 60)}:${String(track.durationSec % 60).padStart(2, "0")}` : "");
</script>

<div class="row" class:selected class:playing>
  <button type="button" class="main" aria-pressed={selected} onclick={onselect} {ondblclick}>
    <Cover src={track.thumbnailSquareUrl} size={coverSize} radius="6px" />
    <span class="text">
      <span class="title">
        {#if playing}<span class="eq" aria-label={t("正在播放", "Now playing")}><i></i><i></i><i></i></span>{/if}
        {track.title}
      </span>
      <span class="sub">
        {#if video}<span class="badge">MV</span>{/if}{subtitle}
      </span>
    </span>
    <span class="duration">{duration}</span>
  </button>
  {#if actions}<div class="actions">{@render actions()}</div>{/if}
</div>

<style>
  .row {
    display: flex; align-items: center; gap: 4px; min-width: 0;
    padding: 6px 6px 6px 8px; border-radius: var(--radius-md);
    border: 1px solid transparent;
    transition: background var(--dur-fast) var(--ease), border-color var(--dur-fast) var(--ease);
  }
  .row:hover { background: var(--hover); }
  .row.selected { background: var(--selected-soft); border-color: var(--selected); }
  .main {
    flex: 1; min-width: 0; display: flex; align-items: center; gap: 12px;
    border: 0; padding: 0; background: none; text-align: left; cursor: pointer;
  }
  .main:focus-visible { outline: none; }
  .row:has(.main:focus-visible) { box-shadow: inset 0 0 0 1.5px var(--focus); }
  .text { flex: 1; min-width: 0; display: grid; gap: 2px; }
  .title { font-weight: 600; font-size: var(--text-md); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .playing .title { color: var(--playing); }
  .sub { font-size: var(--text-sm); color: var(--ink-2); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .badge {
    display: inline-block; font-size: 10px; font-weight: 600; letter-spacing: .04em; line-height: 1;
    padding: 2px 4px; margin-right: 6px; border-radius: 3px; border: 1px solid var(--line); color: var(--ink-2);
    vertical-align: 1px;
  }
  .duration { flex: none; font-size: var(--text-sm); color: var(--ink-3); font-variant-numeric: tabular-nums; }
  .actions { display: flex; align-items: center; flex: none; }

  .eq { display: inline-flex; align-items: flex-end; gap: 1.5px; height: 10px; margin-right: 5px; vertical-align: -1px; }
  .eq i { width: 2px; background: var(--playing); border-radius: 1px; animation: eq 900ms var(--ease) infinite alternate; }
  .eq i:nth-child(1) { height: 50%; }
  .eq i:nth-child(2) { height: 100%; animation-delay: -300ms; }
  .eq i:nth-child(3) { height: 70%; animation-delay: -600ms; }
  @keyframes eq { from { transform: scaleY(.35); } to { transform: scaleY(1); } }
  .eq i { transform-origin: bottom; }
  @media (prefers-reduced-motion: reduce) { .eq i { animation: none; } }
</style>
