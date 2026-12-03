<script lang="ts">
  // Hover hero card, side archive card (decision D11): while the mouse rests on a cassette in the
  // home archive, a tall card docks to the side of the window away from the pointer, vertically
  // centred, so it never covers the cassette being looked at. Cover, catalogue code, title,
  // artists, album, marks and the playlist it is filed in.
  import { fade, fly } from "svelte/transition";
  import Cover from "../../components/Cover.svelte";
  import Icon from "../../components/Icon.svelte";
  import { t } from "../../i18n";
  import { hover } from "../../state/hover.svelte";
  import { playback } from "../../state/playback.svelte";
  import { settings } from "../../state/settings.svelte";

  let width = $state(0);

  const item = $derived(hover.current);
  // Dock opposite the pointer; keep the side while moving between neighbours near the middle.
  let side = $state<"left" | "right">("right");
  $effect(() => {
    if (!item || !width) return;
    if (item.x < width * .42) side = "right";
    else if (item.x > width * .58) side = "left";
  });

  const artists = $derived(item?.track.artists.map(a => a.name).join(", ") ?? "");
  const duration = $derived(item?.track.durationSec
    ? `${Math.floor(item.track.durationSec / 60)}:${String(item.track.durationSec % 60).padStart(2, "0")}` : "");
  const playing = $derived(Boolean(item && playback.track && (playback.track.entryId ?? playback.track.videoId)
    === (item.track.entryId ?? item.track.videoId)));
  const code = $derived(item ? `${item.column.codeName} · ${String(item.index + 1).padStart(3, "0")} / ${item.column.tracks.length}` : "");

  const motion = $derived(settings.reducedMotion ? fade : fly);
  const enter = $derived({ x: side === "left" ? -18 : 18, duration: settings.reducedMotion ? 90 : 170 });
</script>

<svelte:window bind:innerWidth={width} />

{#if item}
  {#key `${item.column.playlistId}/${item.index}`}
    <aside class="hero {side}" aria-live="polite"
      aria-label={t(`${item.track.title}，${artists}`, `${item.track.title}, ${artists}`)}
      transition:motion={enter}>
      <Cover src={item.track.thumbnailSquareUrl} size="236px" radius="10px" />
      <p class="code">{code}</p>
      <h3>{item.track.title}</h3>
      <p class="artist">{artists}</p>
      {#if item.track.album?.name}<p class="album">{item.track.album.name}</p>{/if}
      <div class="chips">
        {#if playing}<span class="chip playing"><i></i>{t("正在播放", "Playing")}</span>{/if}
        {#if duration}<span class="chip">{duration}</span>{/if}
        {#if item.track.isVaultDownloaded}<span class="chip"><Icon name="downloaded" size="12px" />{t("已离线", "Offline")}</span>{/if}
        {#if item.track.mvVideoId}<span class="chip">MV</span>{/if}
      </div>
      <p class="list">{item.column.title}</p>
      <p class="hint">{t("单击选中 · 再次单击播放", "Click to select · click again to play")}</p>
    </aside>
  {/key}
{/if}

<style>
  .hero {
    position: absolute; z-index: 15; pointer-events: none;
    width: 264px; padding: 14px; display: grid; gap: 7px;
    top: 50%; transform: translateY(-50%); margin-top: -20px;
    background: var(--glass-strong); border: 1px solid var(--glass-line); box-shadow: var(--glass-shadow);
    backdrop-filter: blur(var(--blur)) saturate(var(--saturate));
    -webkit-backdrop-filter: blur(var(--blur)) saturate(var(--saturate));
    border-radius: var(--radius-md);
  }
  .left { left: var(--shell-pad); }
  .right { right: var(--shell-pad); }
  p, h3 { margin: 0; }
  .code { margin-top: 6px; font: 500 var(--text-xs) var(--font-mono); color: var(--ink-3); letter-spacing: .04em; }
  h3 {
    margin-top: 2px; font-size: var(--text-xl); font-weight: 650; line-height: 1.25;
    display: -webkit-box; -webkit-line-clamp: 2; line-clamp: 2; -webkit-box-orient: vertical; overflow: hidden;
  }
  .artist { color: var(--ink-2); font-size: var(--text-md); }
  .album, .list { color: var(--ink-3); font-size: var(--text-sm); }
  .hint { color: var(--ink-3); font-size: var(--text-xs); border-top: 1px solid var(--line); padding-top: 10px; }
  .chips { display: flex; flex-wrap: wrap; gap: 6px; margin-top: 4px; }
  .chips:empty { display: none; }
  .chip {
    display: inline-flex; align-items: center; gap: 5px; padding: 2px 8px; border-radius: var(--radius-pill);
    border: 1px solid var(--line); font-size: var(--text-xs); color: var(--ink-2); font-variant-numeric: tabular-nums;
  }
  .chip.playing { color: var(--playing); border-color: color-mix(in srgb, var(--playing) 45%, transparent); }
  .chip.playing i { width: 6px; height: 6px; border-radius: 50%; background: var(--playing); }
</style>
