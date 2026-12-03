<script lang="ts">
  // Design §15: the "+" at the detail page's lower left opens an in-place list of your own
  // playlists with their track counts; choosing one appends the track to its end.
  import { fly } from "svelte/transition";
  import IconButton from "../../components/IconButton.svelte";
  import type { TrackItem } from "../../ipc/backend";
  import { t } from "../../i18n";
  import { account } from "../../state/account.svelte";
  import { playlists } from "../../state/playlists.svelte";
  import { ui } from "../../state/ui.svelte";

  let { track }: { track: TrackItem } = $props();
  let open = $state(false);
  let root = $state<HTMLElement>();

  // The native video surface steps aside while the list covers it.
  $effect(() => {
    if (!open) return;
    ui.popover = true;
    return () => { ui.popover = false; };
  });
  $effect(() => {
    if (open) root?.querySelector<HTMLElement>(".panel button:not(:disabled)")?.focus();
  });
  $effect(() => {
    if (!open) return;
    window.addEventListener("pointerdown", outside);
    return () => window.removeEventListener("pointerdown", outside);
  });

  function outside(event: PointerEvent) {
    if (open && root && !root.contains(event.target as Node)) open = false;
  }

  function key(event: KeyboardEvent) {
    if (event.key !== "Escape" || !open) return;
    event.stopPropagation();
    open = false;
    root?.querySelector<HTMLElement>(".trigger button")?.focus();
  }

  async function add(playlistId: string) {
    const list = playlists.editable.find(item => item.playlistId === playlistId);
    if (!list) return;
    open = false;
    await playlists.add(list, track);
  }
</script>


<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class="add" bind:this={root} onkeydown={key}>
  {#if open}
    <div class="panel" role="menu" aria-label={t("加入歌单", "Add to playlist")} transition:fly={{ y: 8, duration: 140 }}>
      <p class="title">{t("加入歌单", "Add to playlist")}</p>
      {#if account.status !== "signed-in"}
        <p class="note">{t("连接 Google 账号后，可以把曲目加入你的歌单。", "Connect a Google account to add tracks to your playlists.")}</p>
        <button type="button" class="link" onclick={() => { open = false; ui.toggle("account"); }}>{t("连接账号", "Connect account")}</button>
      {:else if !playlists.editable.length}
        <p class="note">{t("你还没有自己的歌单。", "You don’t have any playlists of your own yet.")}</p>
        <button type="button" class="link" onclick={() => { open = false; ui.go("overview"); }}>{t("去总览新建", "Create one in the overview")}</button>
      {:else}
        <div class="rows">
          {#each playlists.editable as list (list.playlistId)}
            <button type="button" role="menuitem" disabled={playlists.isBusy(list.playlistId)} onclick={() => add(list.playlistId)}>
              <span class="name">{list.title}</span>
              <span class="count">{playlists.isBusy(list.playlistId) ? t("正在加入…", "Adding…") : t(`${list.tracks.length} 首`, `${list.tracks.length}`)}</span>
            </button>
          {/each}
        </div>
      {/if}
    </div>
  {/if}
  <span class="trigger">
    <IconButton icon="plus" label={t(`把 ${track.title} 加入歌单`, `Add ${track.title} to a playlist`)} size="36px"
      aria-haspopup="menu" aria-expanded={open} onclick={() => (open = !open)} />
  </span>
</div>

<style>
  .add {
    position: absolute; z-index: 3; left: var(--shell-pad); pointer-events: auto;
    bottom: calc(22px + var(--player-height) + 24px);
    display: grid; justify-items: start; gap: 12px;
  }
  .trigger :global(.icon-button) {
    background: var(--glass-strong); border: 1px solid var(--glass-line); box-shadow: var(--glass-shadow);
    backdrop-filter: blur(var(--blur)) saturate(var(--saturate));
    -webkit-backdrop-filter: blur(var(--blur)) saturate(var(--saturate));
  }
  .panel {
    width: 272px; padding: 14px 12px 10px; border-radius: var(--radius-md);
    background: var(--glass-strong); border: 1px solid var(--glass-line); box-shadow: var(--glass-shadow);
    backdrop-filter: blur(var(--blur)) saturate(var(--saturate));
    -webkit-backdrop-filter: blur(var(--blur)) saturate(var(--saturate));
  }
  .title { margin: 0 8px 8px; font-weight: 700; font-size: var(--text-lg); }
  /* One column no wider than the panel: a long playlist name must not push the counts out. */
  .rows { display: grid; grid-template-columns: minmax(0, 1fr); max-height: 300px; overflow-y: auto; }
  .rows button {
    display: flex; align-items: center; justify-content: space-between; gap: 12px;
    padding: 10px 8px; border: 0; border-top: 1px solid var(--line); background: none;
    text-align: left; cursor: pointer; font-size: var(--text-md); border-radius: 0;
  }
  .rows button:hover:not(:disabled), .rows button:focus-visible { background: var(--hover); outline: none; border-radius: var(--radius-sm); }
  .rows button:disabled { cursor: default; }
  .name { min-width: 0; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .count { flex: none; color: var(--ink-2); font-size: var(--text-sm); font-variant-numeric: tabular-nums; }
  .note { margin: 0 8px 8px; color: var(--ink-2); font-size: var(--text-sm); line-height: 1.5; }
  .link { margin: 0 8px 4px; border: 0; padding: 0; background: none; color: var(--selected); cursor: pointer; font-size: var(--text-sm); }
</style>
