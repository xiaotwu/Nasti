<script lang="ts">
  // Vault drawer (design §13, default view): usage at the top, offline copies below with play
  // and a "⋯" menu to remove the copy. "Expand capacity" opens the full capacity page.
  import { onMount, tick } from "svelte";
  import { fly } from "svelte/transition";
  import Icon from "../../components/Icon.svelte";
  import IconButton from "../../components/IconButton.svelte";
  import TrackRow from "../../components/TrackRow.svelte";
  import { t } from "../../i18n";
  import { playback } from "../../state/playback.svelte";
  import { ui } from "../../state/ui.svelte";
  import { mib, vault } from "../../state/vault.svelte";

  let menuFor = $state<string | null>(null);
  let panel = $state<HTMLElement>();
  const opener = document.activeElement as HTMLElement | null;

  onMount(() => {
    void vault.refresh();
    void tick().then(() => panel?.querySelector<HTMLElement>("button")?.focus());
    return () => opener?.focus?.();
  });

  const tracks = $derived(vault.items.map(item => item.track));
  const fraction = $derived(vault.stats && vault.stats.limitBytes > 0 ? vault.stats.usedBytes / vault.stats.limitBytes : 0);
  const isPlaying = (videoId: string) => playback.track?.videoId === videoId;

  function keydown(event: KeyboardEvent) {
    if (event.key !== "Escape") return;
    event.stopPropagation();
    if (menuFor) menuFor = null;
    else ui.panel = null;
  }
</script>

<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<aside class="drawer" aria-label={t("离线储藏库", "Offline Vault")} bind:this={panel} onkeydown={keydown}
  transition:fly={{ x: 24, duration: 180 }}>
  <header>
    <h2>{t("离线储藏库", "Offline Vault")}</h2>
    <button type="button" class="expand" onclick={() => ui.go("vault")}>{t("展开容量", "Capacity")}<Icon name="next" size="9px" /></button>
    <IconButton icon="close" label={t("关闭", "Close")} onclick={() => (ui.panel = null)} />
  </header>

  <div class="usage">
    <span>{t("储藏空间", "Storage")}</span>
    {#if vault.stats}
      <span class="figure"><b>{mib(vault.stats.usedBytes)}</b> / {mib(vault.stats.limitBytes)} MiB</span>
    {/if}
  </div>
  <div class="bar" role="meter" aria-label={t("已用储藏空间", "Storage used")}
    aria-valuemin={0} aria-valuemax={100} aria-valuenow={Math.round(fraction * 100)}>
    <span style:width="{Math.min(100, fraction * 100)}%"></span>
  </div>

  <div class="list-head">
    <h3>{t("离线副本", "Offline copies")}</h3>
    <span>{t(`${vault.items.length} 首可离线播放`, `${vault.items.length} available offline`)}</span>
  </div>

  <div class="rows">
    {#if !vault.items.length}
      <p class="empty">{t("还没有离线副本。在播放器的「···」里选择「下载到离线储藏库」。", "No offline copies yet. Use “···” in the player and choose “Download for offline”.")}</p>
    {/if}
    {#each vault.items as item (item.track.videoId)}
      <div class="item">
        <TrackRow track={item.track} playing={isPlaying(item.track.videoId)} ondblclick={() => playback.play(item.track, tracks)}>
          {#snippet actions()}
            <IconButton icon={isPlaying(item.track.videoId) && playback.playing ? "pause" : "play"} size="30px"
              label={isPlaying(item.track.videoId) && playback.playing ? t(`暂停 ${item.track.title}`, `Pause ${item.track.title}`) : t(`播放 ${item.track.title}`, `Play ${item.track.title}`)}
              onclick={() => (isPlaying(item.track.videoId) ? playback.toggle() : playback.play(item.track, tracks))} />
            <IconButton icon="more" size="30px" label={t(`${item.track.title} 的更多操作`, `More for ${item.track.title}`)}
              pressed={menuFor === item.track.videoId} aria-haspopup="menu"
              onclick={() => (menuFor = menuFor === item.track.videoId ? null : item.track.videoId)} />
          {/snippet}
        </TrackRow>
        {#if menuFor === item.track.videoId}
          <div class="menu" role="menu">
            <button type="button" role="menuitem" onclick={() => { menuFor = null; void vault.remove(item.track.videoId); }}>
              <Icon name="close" size="12px" />{t("移除离线副本", "Remove offline copy")}
            </button>
            <p>{t("曲库和歌单中的曲目会保留。", "The track stays in your playlists.")}</p>
          </div>
        {/if}
      </div>
    {/each}
  </div>
</aside>

<style>
  .drawer {
    --gap: 29px;
    position: absolute; z-index: 30; right: var(--shell-pad);
    top: calc(18px + var(--capsule-height) + var(--gap));
    bottom: calc(22px + var(--player-height) + var(--gap));
    aspect-ratio: 3 / 4; max-width: calc(100vw - 2 * var(--shell-pad));
    display: flex; flex-direction: column; min-height: 0;
    padding: 18px 16px 12px 18px; border-radius: 22px;
    background: var(--glass); border: 1px solid var(--glass-line); box-shadow: var(--glass-shadow);
    backdrop-filter: blur(calc(var(--blur) * 1.4)) saturate(var(--saturate));
    -webkit-backdrop-filter: blur(calc(var(--blur) * 1.4)) saturate(var(--saturate));
  }
  header { display: flex; align-items: center; gap: 8px; margin-bottom: 14px; }
  h2 { margin: 0 auto 0 0; font-size: var(--text-xl); font-weight: 700; }
  .expand {
    display: inline-flex; align-items: center; gap: 4px; padding: 5px 12px; cursor: pointer; font-size: var(--text-sm);
    border-radius: var(--radius-pill); border: 1px solid var(--line); background: var(--bg-raised);
  }
  .expand:hover { background: var(--hover); }
  .usage { display: flex; justify-content: space-between; align-items: baseline; font-size: var(--text-sm); color: var(--ink-2); }
  .figure { color: var(--ink-3); }
  .figure b { color: var(--ink); font-size: var(--text-lg); }
  .bar { height: 4px; border-radius: 4px; background: var(--track); margin: 8px 0 18px; overflow: hidden; }
  .bar span { display: block; height: 100%; background: var(--ink-2); border-radius: 4px; }
  .list-head { display: flex; justify-content: space-between; align-items: baseline; margin-bottom: 6px; }
  h3 { margin: 0; font-size: var(--text-lg); }
  .list-head span { font-size: var(--text-xs); color: var(--ink-3); }
  .rows { flex: 1; min-height: 0; overflow-y: auto; display: grid; align-content: start; gap: 2px; margin-right: -8px; padding-right: 8px; }
  .item { position: relative; }
  .menu {
    margin: 2px 6px 6px 62px; padding: 6px; border-radius: var(--radius-md);
    background: var(--glass-strong); border: 1px solid var(--glass-line);
  }
  .menu button { display: flex; align-items: center; gap: 8px; width: 100%; padding: 7px 8px; border: 0; border-radius: var(--radius-sm); background: none; cursor: pointer; color: var(--danger); }
  .menu button:hover { background: var(--hover); }
  .menu p { margin: 2px 8px 4px; font-size: var(--text-xs); color: var(--ink-3); }
  .empty { margin: 12px 4px; color: var(--ink-3); font-size: var(--text-sm); line-height: 1.6; }
</style>
