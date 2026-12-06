<script lang="ts">
  import { authFix, authProblem } from "../../state/auth-problems";
  // Search sidebar (design §4): a 3:4 glass panel on the right, archive visible behind it.
  import { onMount, tick } from "svelte";
  import { fly } from "svelte/transition";
  import Icon from "../../components/Icon.svelte";
  import IconButton from "../../components/IconButton.svelte";
  import TrackRow from "../../components/TrackRow.svelte";
  import type { PlaylistColumn, TrackItem } from "../../ipc/backend";
  import { t } from "../../i18n";
  import { account } from "../../state/account.svelte";
  import { focusArchive } from "../../state/archive";
  import { library } from "../../state/library.svelte";
  import { playback } from "../../state/playback.svelte";
  import { search, type SearchFilter } from "../../state/search.svelte";
  import { ui } from "../../state/ui.svelte";

  let input = $state<HTMLInputElement>();
  const opener = document.activeElement as HTMLElement | null;

  onMount(() => {
    void tick().then(() => input?.focus());
    return () => opener?.focus?.();
  });

  const filters: { id: SearchFilter; icon: "overview" | "note" | "video" | "playlist"; label: string }[] = [
    { id: "all", icon: "overview", label: t("全部", "All") },
    { id: "songs", icon: "note", label: t("歌曲", "Songs") },
    { id: "videos", icon: "video", label: t("视频", "Videos") },
    { id: "playlists", icon: "playlist", label: t("歌单", "Playlists") },
  ];

  const show = (kind: Exclude<SearchFilter, "all">) => search.filter === "all" || search.filter === kind;
  const isPlaying = (track: TrackItem) => playback.track?.videoId === track.videoId;
  const trackKey = (track: TrackItem) => `track:${track.entryId ?? track.videoId}`;

  // A Google sign-in problem gets its fix (update, or connect again) instead of "Retry".
  const remoteProblem = $derived(search.remote.status === "error" ? authProblem(search.remote.message) : null);

  function message(error: string): string {
    // The host's messages arrive in the interface language (Chinese or English).
    if (["公开歌单", "歌单 ID", "找不到该 YouTube 歌单", "may not be public", "playlist ID", "playlist wasn’t found"].some(part => error.includes(part))) return t("无法读取这个歌单，它可能不是公开歌单。", "This playlist could not be read. It may not be public.");
    if (error.includes("NOT_A_PLAYLIST")) return t("这不是有效的 YouTube 歌单链接。", "That is not a valid YouTube playlist link.");
    if (error.includes("SIGN_IN_REQUIRED")) return t("订阅需要先连接 Google 账号。", "Connect a Google account to subscribe.");
    // Otherwise the host's own explanation (it writes them for people), else a generic line.
    const detail = error.replace(/^Error:\s*/, "").trim();
    return detail && detail.length < 160 ? detail : t("搜索失败，请检查网络后重试。", "Search failed. Check your connection and try again.");
  }

  function keydown(event: KeyboardEvent) {
    if (event.key === "Escape") {
      event.stopPropagation();
      event.preventDefault();
      if (search.preview.status !== "idle") search.closePreview();
      else ui.panel = null;
    }
  }

  function locate(column: number, index: number) {
    ui.route = "home";
    focusArchive(column, index);
  }

  const libraryEmpty = $derived(search.query.trim() && !search.link
    && !search.libraryTracks.length && !search.libraryPlaylists.length);
</script>

{#snippet playButton(track: TrackItem, queue: TrackItem[])}
  <IconButton icon={isPlaying(track) && playback.playing ? "pause" : "play"} size="30px"
    label={isPlaying(track) && playback.playing ? t(`暂停 ${track.title}`, `Pause ${track.title}`) : t(`播放 ${track.title}`, `Play ${track.title}`)}
    onclick={() => (isPlaying(track) ? playback.toggle() : playback.play(track, queue))} />
{/snippet}

{#snippet playlistRow(list: PlaylistColumn, onopen: () => void, subscribed: boolean)}
  <div class="list-row" class:selected={search.selected === `list:${list.playlistId}`}>
    <button type="button" class="list-main" onclick={() => { search.selected = `list:${list.playlistId}`; onopen(); }}>
      <span class="stack" aria-hidden="true">
        {#each list.tracks.slice(0, 3) as track, i (track.videoId)}
          <img src={track.thumbnailSquareUrl} alt="" style:--i={i} />
        {/each}
      </span>
      <span class="text">
        <span class="title">{list.title}</span>
        <span class="sub">{list.subtitle ?? ""}{list.tracks.length ? t(` · ${list.tracks.length} 首`, ` · ${list.tracks.length} tracks`) : ""}</span>
      </span>
      {#if subscribed}<span class="tag">{t("已在曲库", "In library")}</span>{/if}
      <Icon name="next" size="10px" />
    </button>
  </div>
{/snippet}

<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<aside class="panel" aria-label={t("检索曲库", "Search")} onkeydown={keydown} transition:fly={{ x: 24, duration: 180 }}>
  <header>
    <h2>{t("检索曲库", "Search")}</h2>
    <IconButton icon="close" label={t("关闭检索", "Close search")} onclick={() => (ui.panel = null)} />
  </header>

  <form class="field" role="search" onsubmit={event => { event.preventDefault(); void search.submit(); }}>
    <Icon name="search" size="15px" />
    <input bind:this={input} bind:value={search.query} type="search" spellcheck="false" autocomplete="off"
      placeholder={t("歌名、艺人，或粘贴歌单链接", "Song, artist, or paste a playlist link")}
      aria-label={t("搜索", "Search")} />
    {#if search.query}
      <button type="button" class="clear" aria-label={t("清除", "Clear")} onclick={() => { search.clear(); input?.focus(); }}>
        <Icon name="clear" size="15px" />
      </button>
    {/if}
  </form>

  <div class="filters" role="toolbar" aria-label={t("筛选", "Filter")}>
    {#each filters as filter (filter.id)}
      <IconButton icon={filter.icon} label={filter.label} size="30px"
        tone={search.filter === filter.id ? "selected" : "default"} pressed={search.filter === filter.id}
        onclick={() => (search.filter = filter.id)} />
    {/each}
    <span class="spacer"></span>
    <span class="scope-label">{search.effectiveScope === "youtube" ? "YouTube" : t("我的曲库", "My library")}</span>
    <IconButton icon="globe" size="30px"
      label={search.effectiveScope === "youtube" ? t("改为搜索我的曲库", "Search my library instead") : t("改为在 YouTube 中搜索", "Search YouTube instead")}
      tone={search.effectiveScope === "youtube" ? "selected" : "default"} pressed={search.effectiveScope === "youtube"}
      disabled={account.status !== "signed-in"}
      onclick={() => (search.scope === "youtube" ? (search.scope = "library") : search.switchToYoutube())} />
  </div>

  <div class="results" aria-live="polite">
    {#if search.preview.status !== "idle"}
      <!-- Playlist link → preview → subscribe (decision D2, §14 revised). -->
      <div class="preview">
        <button type="button" class="back" onclick={() => search.closePreview()}>
          <Icon name="back" size="14px" />{t("返回结果", "Back to results")}
        </button>
        {#if search.preview.status === "loading"}
          <p class="state">{t("正在读取歌单…", "Reading playlist…")}</p>
        {:else if search.preview.status === "error"}
          <p class="state error">{message(search.preview.message)}</p>
        {:else}
          {@const list = search.preview.playlist}
          {@const reference = search.preview.reference}
          <div class="preview-head">
            <div>
              <h3>{list.title}</h3>
              <p>{list.subtitle ?? ""} · {t(`${list.tracks.length} 首`, `${list.tracks.length} tracks`)}</p>
            </div>
            {#if search.isSubscribed(list.playlistId)}
              <span class="done">{t("已订阅", "Subscribed")}</span>
            {:else if account.status !== "signed-in"}
              <button type="button" class="filled" onclick={() => account.connect()}>{t("登录后订阅", "Sign in to subscribe")}</button>
            {:else}
              <button type="button" class="filled" disabled={search.subscribing} onclick={() => search.subscribe(reference)}>
                {search.subscribing ? t("正在订阅…", "Subscribing…") : t("订阅歌单", "Subscribe")}
              </button>
            {/if}
          </div>
          {#if search.subscribeError}<p class="state error">{message(search.subscribeError)}</p>{/if}
          <div class="rows">
            {#each list.tracks as track (track.entryId ?? track.videoId)}
              <TrackRow {track} playing={isPlaying(track)} selected={search.selected === trackKey(track)}
                onselect={() => (search.selected = trackKey(track))} ondblclick={() => playback.play(track, list.tracks)}>
                {#snippet actions()}{@render playButton(track, list.tracks)}{/snippet}
              </TrackRow>
            {/each}
          </div>
        {/if}
      </div>

    {:else if search.link}
      <button type="button" class="link-hint" onclick={() => search.openPreview(search.query)}>
        <Icon name="playlist" size="16px" />
        <span>{t("识别到 YouTube 歌单链接，按回车预览", "YouTube playlist link detected. Press Enter to preview.")}</span>
      </button>

    {:else if search.effectiveScope === "library"}
      {#if !search.query.trim()}
        <p class="state">{t("在你的歌单和订阅中查找。按回车或点地球改为搜索 YouTube。", "Find songs in your playlists and subscriptions. Use the globe to search YouTube.")}</p>
      {:else if libraryEmpty}
        <div class="state">
          <p>{t(`曲库中没有「${search.query.trim()}」。`, `Nothing in your library matches “${search.query.trim()}”.`)}</p>
          <button type="button" class="plain" onclick={() => search.switchToYoutube()}>
            <Icon name="globe" size="14px" />{t("在 YouTube 中搜索", "Search YouTube")}
          </button>
        </div>
      {:else}
        {#if show("songs") && search.libraryTracks.length}
          {#if search.filter === "all"}<h4>{t("歌曲", "Songs")}</h4>{/if}
          <div class="rows">
            {#each search.libraryTracks as hit (hit.track.entryId ?? hit.track.videoId)}
              <TrackRow track={hit.track} playing={isPlaying(hit.track)} selected={search.selected === trackKey(hit.track)}
                onselect={() => (search.selected = trackKey(hit.track))} ondblclick={() => playback.play(hit.track, library.columns[hit.column].tracks)}>
                {#snippet actions()}
                  {@render playButton(hit.track, library.columns[hit.column].tracks)}
                  <IconButton icon="locate" size="30px" label={t("在档案阵列中定位", "Show in archive")}
                    onclick={() => locate(hit.column, hit.index)} />
                {/snippet}
              </TrackRow>
            {/each}
          </div>
        {/if}
        {#if show("playlists") && search.libraryPlaylists.length}
          {#if search.filter === "all"}<h4>{t("歌单", "Playlists")}</h4>{/if}
          <div class="rows">
            {#each search.libraryPlaylists as hit (hit.column.playlistId)}
              {@render playlistRow(hit.column, () => locate(hit.index, 0), false)}
            {/each}
          </div>
        {/if}
        {#if search.filter === "videos"}
          <p class="state">{t("曲库里的条目按歌曲列出；音乐视频请在 YouTube 中搜索。", "Library items are listed as songs. Search YouTube for music videos.")}</p>
        {/if}
      {/if}

    {:else}
      {#if search.remote.status === "idle"}
        {#if search.query.trim()}
          <!-- Enter also works; the button makes the action visible and clickable. -->
          <button type="button" class="run" onclick={() => search.searchOnline()}>
            <Icon name="globe" size="16px" />
            <span>{t(`在 YouTube 中搜索「${search.query.trim()}」`, `Search YouTube for “${search.query.trim()}”`)}</span>
            <kbd>↩</kbd>
          </button>
        {:else}
          <p class="state">{t("搜索 YouTube 上的歌曲、音乐视频和公开歌单，无需登录。", "Search songs, music videos and public playlists on YouTube. No sign-in needed.")}</p>
        {/if}
      {:else if search.remote.status === "loading"}
        <p class="state">{t(`正在搜索「${search.remote.query}」…`, `Searching “${search.remote.query}”…`)}</p>
      {:else if search.remote.status === "error"}
        <div class="state">
          <p class="error">{message(search.remote.message)}</p>
          {#if remoteProblem}
            {@const fix = authFix(remoteProblem, () => search.searchOnline())}
            <button type="button" class="plain" onclick={fix.run}>{fix.label}</button>
          {:else}
            <button type="button" class="plain" onclick={() => search.searchOnline()}><Icon name="retry" size="14px" />{t("重试", "Retry")}</button>
          {/if}
        </div>
      {:else}
        {@const results = search.remote.results}
        {@const empty = !(show("songs") && results.songs.length) && !(show("videos") && results.videos.length) && !(show("playlists") && results.playlists.length)}
        {#if search.remote.query !== search.query.trim()}
          <p class="stale">{t(`以下是「${search.remote.query}」的结果，按回车更新。`, `Results for “${search.remote.query}”. Press Enter to update.`)}</p>
        {/if}
        {#if empty}
          <p class="state">{t(`没有找到「${search.remote.query}」。`, `No results for “${search.remote.query}”.`)}</p>
        {/if}
        {#if show("songs") && results.songs.length}
          {#if search.filter === "all"}<h4>{t("歌曲", "Songs")}</h4>{/if}
          <div class="rows">
            {#each results.songs as track (track.videoId)}
              <TrackRow {track} playing={isPlaying(track)} selected={search.selected === trackKey(track)}
                onselect={() => (search.selected = trackKey(track))} ondblclick={() => playback.play(track, results.songs)}>
                {#snippet actions()}{@render playButton(track, results.songs)}{/snippet}
              </TrackRow>
            {/each}
          </div>
        {/if}
        {#if show("videos") && results.videos.length}
          {#if search.filter === "all"}<h4>{t("音乐视频", "Music videos")}</h4>{/if}
          <div class="rows">
            {#each results.videos as track (track.videoId)}
              <TrackRow {track} video playing={isPlaying(track)} selected={search.selected === trackKey(track)}
                onselect={() => (search.selected = trackKey(track))} ondblclick={() => playback.play(track, results.videos)}>
                {#snippet actions()}{@render playButton(track, results.videos)}{/snippet}
              </TrackRow>
            {/each}
          </div>
        {/if}
        {#if show("playlists") && results.playlists.length}
          {#if search.filter === "all"}<h4>{t("公开歌单", "Public playlists")}</h4>{/if}
          <div class="rows">
            {#each results.playlists as list (list.playlistId)}
              {@render playlistRow(list, () => search.openPreview(list.playlistId), search.isSubscribed(list.playlistId))}
            {/each}
          </div>
        {/if}
      {/if}
    {/if}
  </div>
</aside>

<style>
  /* 3:4 glass panel between the top bar and the player (design §4: ~375×500 at 1280×720,
     ~29 px clear of the toolbar above and the controls below). */
  .panel {
    --gap: 29px;
    position: absolute; z-index: 30;
    right: var(--shell-pad);
    top: calc(18px + var(--capsule-height) + var(--gap));
    bottom: calc(22px + var(--player-height) + var(--gap));
    aspect-ratio: 3 / 4;
    max-width: calc(100vw - 2 * var(--shell-pad));
    display: flex; flex-direction: column; min-height: 0;
    padding: 18px 16px 12px 18px;
    border-radius: 22px;
    background: var(--glass); border: 1px solid var(--glass-line); box-shadow: var(--glass-shadow);
    backdrop-filter: blur(calc(var(--blur) * 1.4)) saturate(var(--saturate));
    -webkit-backdrop-filter: blur(calc(var(--blur) * 1.4)) saturate(var(--saturate));
    user-select: text; -webkit-user-select: text;
  }
  header { display: flex; align-items: center; justify-content: space-between; margin-bottom: 12px; }
  h2 { margin: 0; font-size: var(--text-xl); font-weight: 700; }

  .field {
    display: flex; align-items: center; gap: 8px; height: 40px; padding: 0 8px 0 12px;
    border-radius: var(--radius-md); background: var(--hover); border: 1px solid var(--line); color: var(--ink-2);
  }
  .field:focus-within { border-color: var(--focus); }
  .field input {
    flex: 1; min-width: 0; height: 100%; border: 0; background: none; outline: none;
    font: inherit; font-size: var(--text-lg); color: var(--ink);
  }
  .field input::-webkit-search-cancel-button { display: none; }
  .field input::placeholder { color: var(--ink-3); font-size: var(--text-md); }
  .clear { border: 0; background: none; padding: 4px; color: var(--ink-3); cursor: pointer; display: grid; border-radius: 50%; }
  .clear:hover { color: var(--ink); }

  .filters { display: flex; align-items: center; gap: 2px; margin: 10px 0 8px; }
  .spacer { flex: 1; }
  .scope-label { font-size: var(--text-xs); color: var(--ink-3); margin-right: 2px; }

  .results { flex: 1; min-height: 0; overflow-y: auto; margin-right: -8px; padding-right: 8px; scrollbar-width: thin; }
  .rows { display: grid; gap: 2px; }
  h4 { margin: 12px 0 4px 8px; font-size: var(--text-xs); font-weight: 600; color: var(--ink-3); letter-spacing: .06em; }
  h4:first-child { margin-top: 2px; }
  .state { color: var(--ink-3); font-size: var(--text-md); margin: 16px 8px; line-height: 1.6; }
  .state p { margin: 0 0 10px; }
  .error { color: var(--danger); }
  .stale { margin: 0 8px 6px; font-size: var(--text-xs); color: var(--ink-3); }

  .plain, .filled, .back {
    display: inline-flex; align-items: center; gap: 6px; cursor: pointer; white-space: nowrap;
    border-radius: var(--radius-pill); padding: 6px 12px; font-size: var(--text-sm); border: 1px solid var(--line); background: transparent;
  }
  .plain:hover, .back:hover { background: var(--hover); }
  .filled { background: var(--primary); color: var(--primary-ink); border-color: transparent; }
  .filled:disabled { opacity: .55; cursor: default; }
  .back { border: 0; padding: 4px 8px; margin: 0 0 6px -2px; color: var(--ink-2); }

  .run {
    display: flex; align-items: center; gap: 10px; width: 100%; margin-top: 6px; padding: 11px 12px;
    border-radius: var(--radius-md); border: 1px solid var(--line); background: transparent;
    color: var(--ink); text-align: left; cursor: pointer; font-size: var(--text-md);
  }
  .run:hover { background: var(--hover); }
  .run span { flex: 1; min-width: 0; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  kbd { font: inherit; font-size: var(--text-xs); color: var(--ink-3); border: 1px solid var(--line); border-radius: 4px; padding: 0 5px; }

  .link-hint {
    display: flex; align-items: center; gap: 10px; width: 100%; margin-top: 6px; padding: 12px;
    border-radius: var(--radius-md); border: 1px dashed var(--selected); background: var(--selected-soft);
    color: var(--ink); text-align: left; cursor: pointer; font-size: var(--text-md);
  }

  .preview-head { display: flex; align-items: center; gap: 12px; justify-content: space-between; margin: 0 8px 10px; }
  .preview-head h3 { margin: 0; font-size: var(--text-lg); }
  .preview-head p { margin: 2px 0 0; font-size: var(--text-sm); color: var(--ink-2); }
  .done { font-size: var(--text-sm); color: var(--ink-2); white-space: nowrap; }

  .list-row { border-radius: var(--radius-md); border: 1px solid transparent; }
  .list-row:hover { background: var(--hover); }
  .list-row.selected { background: var(--selected-soft); border-color: var(--selected); }
  .list-main {
    width: 100%; display: flex; align-items: center; gap: 12px; padding: 6px 10px 6px 8px;
    border: 0; background: none; text-align: left; cursor: pointer; color: var(--ink-3);
  }
  .list-main:focus-visible { outline: none; box-shadow: inset 0 0 0 1.5px var(--focus); border-radius: var(--radius-md); }
  .stack { position: relative; width: 52px; height: 44px; flex: none; }
  .stack img { position: absolute; top: 0; left: calc(var(--i) * 4px); width: 44px; height: 44px; border-radius: 6px;
    object-fit: cover; box-shadow: 0 0 0 1.5px var(--bg-raised); transform: scale(calc(1 - var(--i) * .08)); transform-origin: right center; }
  .stack img:nth-child(1) { z-index: 3; } .stack img:nth-child(2) { z-index: 2; } .stack img:nth-child(3) { z-index: 1; }
  .text { flex: 1; min-width: 0; display: grid; gap: 2px; }
  .title { font-weight: 600; color: var(--ink); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .sub { font-size: var(--text-sm); color: var(--ink-2); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .tag { font-size: var(--text-xs); color: var(--ink-3); white-space: nowrap; }
</style>
