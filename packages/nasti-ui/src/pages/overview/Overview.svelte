<script lang="ts">
  // Library overview (design §5, decision D2): playlists on the left — your own, then public
  // subscriptions — and the chosen playlist's tracks on the right. A row click selects (gold);
  // the trailing buttons play, or locate the track back in the archive. No search box here:
  // search is the top bar's.
  // Editing (design §16, step 7b): a row's "⋯" removes one entry after an inline confirm;
  // "管理" picks several; either way undo is offered at the bottom right. The header menu
  // renames, deletes, unsubscribes or syncs; "+" by the heading creates a playlist.
  import { onDestroy, tick, untrack } from "svelte";
  import { fly } from "svelte/transition";
  import Icon from "../../components/Icon.svelte";
  import IconButton from "../../components/IconButton.svelte";
  import Menu, { type MenuItem } from "../../components/Menu.svelte";
  import TrackRow from "../../components/TrackRow.svelte";
  import type { PlaylistColumn, TrackItem } from "../../ipc/backend";
  import { t } from "../../i18n";
  import { account } from "../../state/account.svelte";
  import { focusArchive } from "../../state/archive";
  import { library } from "../../state/library.svelte";
  import { registerOverview, type LibraryPlace } from "../../state/locate.svelte";
  import { playback } from "../../state/playback.svelte";
  import { playlists } from "../../state/playlists.svelte";
  import { progressiveCount } from "../../state/progressive.svelte";
  import { settings } from "../../state/settings.svelte";
  import { ui } from "../../state/ui.svelte";

  // The playlist shown on the right, by ID so edits that reorder the columns keep it; starts at
  // the archive's current column.
  let chosenId = $state(library.current?.playlistId ?? null);
  let selected = $state<string | null>(null);
  const current = $derived<PlaylistColumn | null>(
    library.columns.find(list => list.playlistId === chosenId) ?? library.columns[0] ?? null);
  const chosen = $derived(current ? library.indexOf(current.playlistId) : -1);
  const editable = $derived(Boolean(current?.isEditable));
  const busy = $derived(current ? playlists.isBusy(current.playlistId) : false);

  const groups = $derived([
    { key: "mine", label: t("我的歌单", "My playlists"), items: library.columns.map((c, i) => ({ c, i })).filter(({ c }) => c.isEditable) },
    { key: "subs", label: t("订阅", "Subscriptions"), items: library.columns.map((c, i) => ({ c, i })).filter(({ c }) => !c.isEditable) },
  ].filter(group => group.items.length || (group.key === "mine" && creating)));

  const key = (track: TrackItem) => track.entryId ?? track.videoId;
  // Hundreds of tracks are built over a few frames instead of stalling one.
  // A row asked for by "show what's playing" (D19) is built at once, however far down.
  let reveal = $state(-1);
  const shown = progressiveCount(() => current?.playlistId ?? "", () => current?.tracks.length ?? 0, () => reveal + 1);
  const isPlaying = (track: TrackItem) => Boolean(playback.track && key(playback.track) === key(track));

  const totalTime = $derived.by(() => {
    const seconds = current?.tracks.reduce((sum, track) => sum + track.durationSec, 0) ?? 0;
    // YouTube playlist items carry no duration: say nothing rather than "0 min".
    if (!seconds) return "";
    const hours = Math.floor(seconds / 3600);
    const minutes = Math.round((seconds % 3600) / 60);
    return hours ? t(`${hours} 小时 ${minutes} 分钟`, `${hours} h ${minutes} min`) : t(`${minutes} 分钟`, `${minutes} min`);
  });

  // ---- editing state ----
  let confirming = $state<string | null>(null);   // entry awaiting the inline remove confirm
  let managing = $state(false);                   // batch mode
  let picked = $state<string[]>([]);              // entry IDs ticked in batch mode
  let renaming = $state(false);
  let nameDraft = $state("");
  let deleting = $state(false);
  let creating = $state(false);
  let newName = $state("");

  // Kept mounted between visits (App): each visit starts on the archive's current playlist.
  $effect(() => {
    if (ui.route !== "overview") return;
    untrack(() => {
      const id = library.current?.playlistId ?? null;
      if (id !== chosenId) { chosenId = id; selected = null; }
      resetEditing();
    });
  });

  function resetEditing() {
    confirming = null;
    managing = false;
    picked = [];
    renaming = false;
    deleting = false;
  }

  function choose(index: number) {
    chosenId = library.columns[index]?.playlistId ?? null;
    selected = null;
    resetEditing();
  }

  // Decision D19: the playing track's cover (app/Locator) selects its row here.
  let trackList = $state<HTMLElement>();
  onDestroy(registerOverview({
    showing: (place: LibraryPlace) => {
      const track = current?.tracks[place.index];
      return chosen === place.column && Boolean(track) && selected === key(track!);
    },
    show: (place: LibraryPlace) => void showPlace(place),
  }));

  async function showPlace(place: LibraryPlace) {
    const column = library.columns[place.column];
    const track = column?.tracks[place.index];
    if (!column || !track) return;
    reveal = place.index;
    if (column.playlistId !== current?.playlistId) choose(place.column);
    else resetEditing();
    selected = key(track);
    await tick();
    // The row exists once its playlist's first frame is built.
    for (let frame = 0; frame < 30; frame++) {
      const row = trackList?.querySelector<HTMLElement>(`li[data-index="${place.index}"]`);
      if (row) { row.scrollIntoView({ block: "center", behavior: settings.reducedMotion ? "auto" : "smooth" }); break; }
      await new Promise(requestAnimationFrame);
    }
    reveal = -1;
  }

  /** Design §5: back to home, on this playlist's cassette (the playlist that asked, for duplicates). */
  function locate(index: number) {
    ui.go("home");
    focusArchive(chosen, index);
  }

  function listKey(event: KeyboardEvent) {
    if (event.key !== "ArrowDown" && event.key !== "ArrowUp") return;
    if ((event.target as HTMLElement).closest("input")) return;
    event.preventDefault();
    const order = groups.flatMap(group => group.items.map(item => item.i));
    const at = order.indexOf(chosen);
    const next = order[(at + (event.key === "ArrowDown" ? 1 : -1) + order.length) % order.length];
    choose(next);
    (event.currentTarget as HTMLElement).querySelector<HTMLElement>(`[data-index="${next}"]`)?.focus();
  }

  /** Design §16: with the same song in the list twice, the confirm names which row. */
  function occurrence(track: TrackItem, index: number): string | null {
    if (!current || current.tracks.filter(item => item.videoId === track.videoId).length < 2) return null;
    return t(`第 ${index + 1} 首`, `row ${index + 1}`);
  }

  async function removeOne(entryId: string) {
    if (!current) return;
    confirming = null;
    await playlists.remove(current, [entryId]);
  }

  async function removePicked() {
    if (!current || !picked.length) return;
    const ids = picked;
    picked = [];
    await playlists.remove(current, ids);
  }

  function togglePick(entryId: string) {
    picked = picked.includes(entryId) ? picked.filter(id => id !== entryId) : [...picked, entryId];
  }

  async function startRename() {
    if (!current) return;
    nameDraft = current.title;
    renaming = true;
    await tick();
    document.querySelector<HTMLInputElement>(".rename input")?.select();
  }

  async function commitRename() {
    if (!current || !renaming) return;
    renaming = false;
    await playlists.rename(current, nameDraft);
  }

  async function startCreate() {
    creating = true;
    newName = "";
    await tick();
    document.querySelector<HTMLInputElement>(".create input")?.focus();
  }

  async function commitCreate() {
    if (!creating) return;
    creating = false;
    const id = await playlists.create(newName);
    if (id) { chosenId = id; resetEditing(); }
  }

  async function confirmDelete() {
    if (!current) return;
    const list = current;
    deleting = false;
    if (await playlists.delete(list)) chosenId = null;
  }

  const headerItems = $derived<MenuItem[]>(current?.isEditable ? [
    { label: t("重命名", "Rename"), icon: "rename", onselect: startRename },
    { label: t("与 YouTube 同步", "Sync with YouTube"), icon: "retry", onselect: () => void playlists.sync() },
    { label: t("删除歌单…", "Delete playlist…"), icon: "trash", danger: true, onselect: () => { resetEditing(); deleting = true; } },
  ] : [
    { label: t("与 YouTube 同步", "Sync with YouTube"), icon: "retry", onselect: () => void playlists.sync() },
    { label: t("取消订阅", "Unsubscribe"), icon: "close", danger: true, onselect: () => { if (current) void playlists.unsubscribe(current).then(done => { if (done) chosenId = null; }); } },
  ]);

  const undo = $derived(playlists.undoable && current && playlists.undoable.playlistId === current.playlistId ? playlists.undoable : null);
</script>

<section class="overview" aria-label={t("曲库总览", "Library overview")}>
  {#if account.status !== "signed-in"}
    <div class="empty">
      <h2>{t("曲库总览", "Library overview")}</h2>
      <p>{t("连接 Google 账号后，这里会列出你在 YouTube Music 的歌单和订阅。", "Connect a Google account to see your YouTube Music playlists and subscriptions here.")}</p>
      <button type="button" class="filled" onclick={() => (account.canConnect ? account.connect() : ui.toggle("account"))}>
        {account.busy ? t("正在连接…", "Connecting…") : t("使用 Google 继续", "Continue with Google")}
      </button>
    </div>
  {:else if !library.columns.length && !creating}
    <div class="empty">
      <h2>{t("曲库总览", "Library overview")}</h2>
      <p>{t("你的账号里还没有歌单。可以新建一个，或用顶栏的搜索粘贴公开歌单链接来订阅。", "Your account has no playlists yet. Create one, or paste a public playlist link into search to subscribe.")}</p>
      <button type="button" class="filled" onclick={startCreate}>{t("新建歌单", "New playlist")}</button>
    </div>
  {:else}
    <nav class="lists" aria-label={t("歌单", "Playlists")}>
      <div class="lists-head">
        <h2>{t("歌单", "Playlists")}</h2>
        <IconButton icon="plus" label={t("新建歌单", "New playlist")} size="30px" disabled={creating} onclick={startCreate} />
      </div>
      <!-- Arrow keys move between playlists; the buttons themselves are the controls. -->
      <!-- svelte-ignore a11y_no_static_element_interactions -->
      <div class="groups" onkeydown={listKey}>
        {#each groups as group (group.key)}
          <p class="group">{group.label}</p>
          {#if group.key === "mine" && creating}
            <form class="create" onsubmit={event => { event.preventDefault(); void commitCreate(); }}>
              <input type="text" bind:value={newName} maxlength="150" placeholder={t("新歌单名称", "Playlist name")}
                aria-label={t("新歌单名称", "Playlist name")}
                onkeydown={event => { if (event.key === "Escape") { event.stopPropagation(); creating = false; } }}
                onblur={() => { if (!newName.trim()) creating = false; }} />
              <button type="submit" class="mini filled" disabled={!newName.trim()}>{t("新建", "Create")}</button>
            </form>
          {/if}
          {#each group.items as { c, i } (c.playlistId)}
            <button type="button" class="list" class:on={i === chosen} data-index={i}
              aria-current={i === chosen ? "true" : undefined} onclick={() => choose(i)}>
              <span class="name">{c.title}</span>
              <span class="count">{c.tracks.length}</span>
            </button>
          {/each}
        {/each}
      </div>
    </nav>

    <div class="tracks">
      {#if current}
        <header>
          <div class="title-row">
            {#if renaming}
              <form class="rename" onsubmit={event => { event.preventDefault(); void commitRename(); }}>
                <input type="text" bind:value={nameDraft} maxlength="150" aria-label={t("歌单名称", "Playlist name")}
                  onkeydown={event => { if (event.key === "Escape") { event.stopPropagation(); renaming = false; } }}
                  onblur={commitRename} />
              </form>
            {:else}
              <h1>{current.title}</h1>
            {/if}
            {#if busy}<span class="working" role="status">{t("正在同步…", "Syncing…")}</span>{/if}
            <Menu label={t("歌单操作", "Playlist actions")} items={headerItems} />
          </div>
          {#if deleting}
            <div class="confirm wide" role="alertdialog" aria-label={t("删除歌单", "Delete playlist")}>
              <div>
                <strong>{t(`删除「${current.title}」？`, `Delete “${current.title}”?`)}</strong>
                <span>{t("YouTube 上的这个歌单也会被删除，无法撤销。", "The playlist is deleted on YouTube too. This can’t be undone.")}</span>
              </div>
              <button type="button" class="mini" onclick={() => (deleting = false)}>{t("取消", "Cancel")}</button>
              <button type="button" class="mini danger" onclick={confirmDelete}>{t("删除", "Delete")}</button>
            </div>
          {:else}
            <p>
              {#if !current.isEditable}<span class="tag">{t("订阅", "Subscription")}</span>{/if}
              {current.subtitle ?? ""}{current.subtitle ? " · " : ""}{t(`${current.tracks.length} 首`, `${current.tracks.length} tracks`)}{totalTime ? ` · ${totalTime}` : ""}
            </p>
          {/if}
        </header>
        <div class="column-label">
          <span>{t("曲目", "Tracks")}</span>
          {#if editable && current.tracks.length}
            <button type="button" class="mini" aria-pressed={managing}
              onclick={() => { managing = !managing; picked = []; confirming = null; }}>
              {managing ? t("完成", "Done") : t("管理", "Manage")}
            </button>
          {/if}
        </div>
        {#if !current.tracks.length}
          <p class="state">{t("该歌单暂无曲目", "This playlist has no tracks")}</p>
        {:else}
          <ol class:managing bind:this={trackList}>
            {#each current.tracks.slice(0, shown.value) as track, index (key(track) + ":" + index)}
              {@const entry = track.entryId ?? ""}
              <li data-index={index}>
                {#if managing}
                  <label class="pick">
                    <input type="checkbox" checked={picked.includes(entry)} onchange={() => togglePick(entry)}
                      aria-label={t(`选择 ${track.title}`, `Select ${track.title}`)} />
                    <span class="box" aria-hidden="true"><Icon name="check" size="12px" /></span>
                  </label>
                {/if}
                <TrackRow {track} coverSize="52px" selected={managing ? picked.includes(entry) : selected === key(track)}
                  playing={isPlaying(track)}
                  onselect={() => (managing ? togglePick(entry) : (selected = key(track)))}
                  ondblclick={() => playback.play(track, current.tracks)}>
                  {#snippet actions()}
                    {#if confirming === entry}
                      <div class="confirm" role="alertdialog" aria-label={t("从歌单移除", "Remove from playlist")}>
                        <div>
                          <strong>{t(`从「${current.title}」移除`, `Remove from “${current.title}”`)}</strong>
                          <span>{track.title}{occurrence(track, index) ? ` · ${occurrence(track, index)}` : ""}</span>
                        </div>
                        <button type="button" class="mini" onclick={() => (confirming = null)}>{t("取消", "Cancel")}</button>
                        <button type="button" class="mini primary" onclick={() => removeOne(entry)}>{t("移除", "Remove")}</button>
                      </div>
                    {:else}
                      <IconButton icon={isPlaying(track) && playback.playing ? "pause" : "play"}
                        label={isPlaying(track) && playback.playing ? t(`暂停 ${track.title}`, `Pause ${track.title}`) : t(`播放 ${track.title}`, `Play ${track.title}`)}
                        onclick={() => (isPlaying(track) ? playback.toggle() : playback.play(track, current.tracks))} />
                      <IconButton icon="locate" label={t(`在档案阵列中定位 ${track.title}`, `Show ${track.title} in the archive`)}
                        onclick={() => locate(index)} />
                      {#if editable && !managing && entry}
                        <span class="row-more">
                          <Menu label={t(`${track.title} 的更多操作`, `More for ${track.title}`)} items={[
                            { label: t("从歌单移除", "Remove from playlist"), icon: "trash", onselect: () => (confirming = entry) },
                          ]} />
                        </span>
                      {/if}
                    {/if}
                  {/snippet}
                </TrackRow>
              </li>
            {/each}
          </ol>
        {/if}

        {#if managing && picked.length}
          <div class="bar" transition:fly={{ y: 8, duration: 140 }}>
            <span class="count-picked">{t(`已选 ${picked.length} 项`, `${picked.length} selected`)}</span>
            <button type="button" class="mini primary" disabled={busy} onclick={removePicked}>{t("从歌单移除", "Remove from playlist")}</button>
          </div>
        {:else if undo}
          <div class="bar" role="status" transition:fly={{ y: 8, duration: 140 }}>
            <span>{undo.entries.length === 1
              ? t(`已移除《${undo.entries[0].track.title}》`, `Removed “${undo.entries[0].track.title}”`)
              : t(`已移除 ${undo.entries.length} 首`, `Removed ${undo.entries.length} tracks`)}</span>
            <button type="button" class="mini primary" onclick={() => playlists.undo()}>{t("撤销", "Undo")}</button>
            <IconButton icon="close" label={t("关闭", "Dismiss")} size="26px" iconSize="12px" onclick={() => playlists.dismissUndo()} />
          </div>
        {/if}
      {/if}
    </div>
  {/if}
</section>

<style>
  /* Between the top bar and the player; the archive is hidden behind (SceneHost pauses it). */
  .overview {
    position: absolute; inset: 0; background: var(--bg);
    display: grid; grid-template-columns: minmax(200px, 260px) minmax(0, 1fr);
    padding: 92px var(--shell-pad) calc(22px + var(--player-height) + 20px);
    gap: 0 var(--space-6);
  }
  h2 { margin: 0; font-size: var(--text-page); font-weight: 700; }

  .lists { border-right: 1px solid var(--line); padding-right: var(--space-4); min-height: 0; display: flex; flex-direction: column; }
  .lists-head { display: flex; align-items: center; justify-content: space-between; margin-bottom: var(--space-4); }
  /* One column that never grows past the panel (the new-playlist form would otherwise widen it). */
  .groups { overflow-y: auto; min-height: 0; display: grid; grid-template-columns: minmax(0, 1fr); align-content: start; gap: 2px; }
  .group { margin: var(--space-3) 0 var(--space-1) var(--space-3); font-size: var(--text-xs); color: var(--ink-3); letter-spacing: .06em; }
  .group:first-child { margin-top: 0; }
  .list {
    display: flex; align-items: center; justify-content: space-between; gap: var(--space-3);
    padding: 10px 14px 10px 18px; border: 0; border-radius: var(--radius-sm); background: none;
    text-align: left; cursor: pointer; font-size: var(--text-lg); position: relative;
  }
  .list:hover { background: var(--hover); }
  .list.on { background: var(--selected-soft); font-weight: 600; }
  .list.on::before { content: ""; position: absolute; left: 0; top: 8px; bottom: 8px; width: 3px; border-radius: 2px; background: var(--selected); }
  .list:focus-visible { outline: none; box-shadow: inset 0 0 0 1.5px var(--focus); }
  .name { min-width: 0; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .count { color: var(--ink-3); font-variant-numeric: tabular-nums; font-size: var(--text-md); font-weight: 400; }

  .create { display: flex; gap: 6px; padding: 4px 0 6px; }
  input[type="text"] {
    flex: 1; min-width: 0; padding: 7px 10px; border-radius: var(--radius-sm); font: inherit;
    border: 1px solid var(--selected); background: var(--bg-raised); color: var(--ink); outline: none;
  }

  .tracks { min-width: 0; min-height: 0; display: flex; flex-direction: column; position: relative; }
  .title-row { display: flex; align-items: center; gap: var(--space-3); min-height: 44px; }
  .title-row h1 { margin: 0; font-size: var(--text-title); font-weight: 700; letter-spacing: -.01em; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .rename { flex: 1; max-width: 520px; display: flex; }
  .rename input { font-size: var(--text-page); font-weight: 700; padding: 2px 10px; }
  .working { font-size: var(--text-sm); color: var(--ink-3); }
  .title-row :global(.anchor) { margin-left: auto; }
  header p { margin: 6px 0 0; color: var(--ink-2); }
  .tag { display: inline-block; font-size: var(--text-xs); border: 1px solid var(--line); border-radius: 4px; padding: 0 5px; margin-right: 8px; color: var(--ink-2); }
  .column-label {
    margin: var(--space-5) 0 0; padding-bottom: var(--space-2); border-bottom: 1px solid var(--line);
    font-size: var(--text-sm); color: var(--ink-3); display: flex; align-items: center; justify-content: space-between; min-height: 30px;
  }
  ol { list-style: none; margin: 0; padding: 4px 0 0; overflow-y: auto; min-height: 0; display: grid; gap: 2px; align-content: start; }
  ol.managing { padding-bottom: 64px; }
  /* Hundreds of rows: rows off screen skip layout and paint until scrolled to. A row whose menu
     is open draws normally, since containment would clip the menu at the row's edge. */
  li { display: flex; align-items: center; gap: 8px; min-width: 0; content-visibility: auto; contain-intrinsic-size: auto 66px; }
  li:has(:global([aria-expanded="true"])) { content-visibility: visible; }
  li > :global(.row) { flex: 1; }
  .state { color: var(--ink-3); margin: var(--space-5) 0; }

  /* The row "⋯" appears on hover or keyboard focus (design §16). */
  .row-more { opacity: 0; transition: opacity var(--dur-fast) var(--ease); }
  li:hover .row-more, li:focus-within .row-more, .row-more:has(:global([aria-expanded="true"])) { opacity: 1; }

  .pick { position: relative; display: grid; place-items: center; width: 22px; height: 22px; flex: none; cursor: pointer; }
  .pick input { position: absolute; inset: 0; opacity: 0; margin: 0; cursor: pointer; }
  .box {
    width: 18px; height: 18px; border-radius: 4px; display: grid; place-items: center;
    border: 1.5px solid var(--ink-3); color: transparent; background: var(--bg-raised);
  }
  .pick input:checked + .box { border-color: var(--selected); background: var(--selected-soft); color: var(--selected); }
  .pick input:focus-visible + .box { box-shadow: 0 0 0 2px var(--focus); }

  .confirm {
    display: flex; align-items: center; gap: var(--space-2); padding: 10px 12px 10px 16px; border-radius: var(--radius-md);
    background: var(--bg-raised); border: 1px solid var(--line); box-shadow: var(--glass-shadow);
  }
  .confirm > div { display: grid; gap: 3px; margin-right: var(--space-4); min-width: 0; }
  .confirm strong { font-size: var(--text-sm); }
  .confirm span { font-size: var(--text-xs); color: var(--ink-2); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; max-width: 260px; }
  .confirm.wide { margin-top: 8px; width: fit-content; }

  .mini {
    border: 1px solid var(--line); border-radius: var(--radius-pill); padding: 4px 12px; cursor: pointer;
    background: var(--bg-raised); font-size: var(--text-sm); white-space: nowrap;
  }
  .mini:not(.primary, .filled, .danger):hover:not(:disabled) { background: var(--hover); }
  /* Filled buttons keep their colour on hover (the light hover fill hid their text). */
  .mini:is(.primary, .filled, .danger):hover:not(:disabled) { filter: brightness(1.08); }
  .mini:disabled { opacity: .45; cursor: default; }
  .mini.primary, .mini.filled { border-color: transparent; background: var(--primary); color: var(--primary-ink); }
  .mini.danger { border-color: transparent; background: var(--danger); color: var(--primary-ink); }
  .mini[aria-pressed="true"] { border-color: var(--selected); color: var(--selected); }

  .bar {
    position: absolute; right: 0; bottom: 0; z-index: 5; display: flex; align-items: center; gap: var(--space-3);
    padding: 6px 6px 6px 16px; border-radius: var(--radius-pill); font-size: var(--text-sm);
    background: var(--glass-strong); border: 1px solid var(--glass-line); box-shadow: var(--glass-shadow);
    backdrop-filter: blur(var(--blur)) saturate(var(--saturate));
    -webkit-backdrop-filter: blur(var(--blur)) saturate(var(--saturate));
  }
  .count-picked { color: var(--selected); }

  .empty { grid-column: 1 / -1; align-self: center; justify-self: center; text-align: center; max-width: 420px; }
  .empty h2 { margin-bottom: var(--space-4); }
  .empty p { color: var(--ink-2); line-height: 1.6; margin: 0 0 var(--space-4); }
  .filled { border: 0; border-radius: var(--radius-pill); padding: 8px 18px; cursor: pointer; background: var(--primary); color: var(--primary-ink); }
</style>
