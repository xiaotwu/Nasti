<script lang="ts">
  // Decision D4 · layout Z (design §17): transport left, now-playing centre with a bottom-edge
  // progress rail, more / output / volume right. Idle shows the side-profile mark in the centre.
  import Capsule from "../components/Capsule.svelte";
  import Cover from "../components/Cover.svelte";
  import Icon from "../components/Icon.svelte";
  import IconButton from "../components/IconButton.svelte";
  import Slider from "../components/Slider.svelte";
  import { t } from "../i18n";
  import { playback } from "../state/playback.svelte";
  import { openDetail, skip } from "./actions";
  import { ui } from "../state/ui.svelte";
  import { tools } from "../state/tools.svelte";
  import { vault } from "../state/vault.svelte";
  import OutputPicker from "./OutputPicker.svelte";

  // Narrow windows: the capsule sheds secondary controls into "···" instead of overflowing.
  //   ≥ 560 px  everything            430–560  shuffle, repeat, output → "···"
  //   < 430 px  also previous and the volume rail (the mute button stays)
  let width = $state(640);
  const level = $derived(width >= 560 ? "full" : width >= 430 ? "compact" : "tight");

  let outputOpen = $state(false);
  let moreOpen = $state(false);
  $effect(() => { ui.popover = outputOpen || moreOpen; });
  // Listen for outside clicks only while a menu is open.
  $effect(() => {
    if (!outputOpen && !moreOpen) return;
    window.addEventListener("pointerdown", outside);
    return () => window.removeEventListener("pointerdown", outside);
  });
  let outputAnchor = $state<HTMLElement>();
  let moreAnchor = $state<HTMLElement>();
  function closeOutputs() {
    outputOpen = false;
    (level === "full" ? outputAnchor : moreAnchor)?.querySelector("button")?.focus();
  }
  function outside(event: PointerEvent) {
    const target = event.target as Node;
    if (outputOpen && !outputAnchor?.contains(target) && !moreAnchor?.contains(target)) outputOpen = false;
    if (moreOpen && !moreAnchor?.contains(target)) moreOpen = false;
  }
  function moreKey(event: KeyboardEvent) {
    if (event.key === "Escape" && moreOpen) {
      event.stopPropagation();
      moreOpen = false;
      moreAnchor?.querySelector("button")?.focus();
    }
  }
  // "···" holds controls that don't fit, then actions for the current track (design §6, §13).
  const hasMore = $derived(level !== "full" || Boolean(playback.track));
  const offline = $derived(vault.has(playback.track));
  const downloadingNow = $derived(playback.track ? vault.downloading[playback.track.videoId] : undefined);
  /** A track that is itself a video can keep its picture offline too. */
  const isVideo = $derived(Boolean(playback.track?.mvVideoId && playback.track.mvVideoId === playback.track.videoId));
  function act(action: () => void) { moreOpen = false; action(); }

  const track = $derived(playback.track);
  // A failed play caused by missing YouTube tools says so (and re-checks, in case they were just installed).
  const failed = $derived(playback.snapshot.status === "error");
  $effect(() => { if (failed) void tools.check(); });
  const needsTools = $derived(failed && (!tools.ready || (playback.snapshot.error ?? "").includes("yt-dlp")));
  // The host's text for a video YouTube no longer serves: a retry cannot help, so don't offer one.
  // It arrives in the interface's language.
  const gone = $derived(failed && /YouTube 上已无法播放|no longer playable on YouTube/.test(playback.snapshot.error ?? ""));
  const artist = $derived(track?.artists.map(a => a.name).join(", ") ?? "");
  const time = (ms: number) => {
    const s = Math.max(0, Math.round(ms / 1000));
    return `${Math.floor(s / 60)}:${String(s % 60).padStart(2, "0")}`;
  };

  // Decision D6: the volume rail is always shown; the speaker button mutes and unmutes.
  const volume = $derived(playback.snapshot.volume);
  const silent = $derived(volume <= 0.001);
  const toggleMute = () => void playback.toggleMute();
  const repeatIcon = $derived(playback.repeat === "one" ? "repeatOne" : "repeat");
  const repeatLabel = $derived(
    playback.repeat === "off" ? t("循环已关闭", "Repeat off")
    : playback.repeat === "all" ? t("列表循环", "Repeat all") : t("单曲循环", "Repeat one"));
</script>

<div class="fit" bind:clientWidth={width}>
<Capsule class="player {level}" label={t("播放控制", "Playback")}>
  <div class="transport">
    {#if level === "full"}
      <IconButton icon="shuffle" label={playback.shuffle ? t("随机播放已开启", "Shuffle on") : t("随机播放已关闭", "Shuffle off")}
        tone={playback.shuffle ? "selected" : "muted"} pressed={playback.shuffle}
        onclick={() => playback.setShuffle(!playback.shuffle)} />
    {/if}
    {#if level !== "tight"}
      <IconButton icon="previous" label={t("上一首", "Previous")} disabled={!track} onclick={() => skip(-1)} />
    {/if}
    <IconButton icon={playback.playing ? "pause" : "play"} iconSize="20px"
      label={playback.playing ? t("暂停", "Pause") : t("播放", "Play")}
      disabled={!track} onclick={() => playback.toggle()} />
    <IconButton icon="next" label={t("下一首", "Next")} disabled={!playback.canSkip} onclick={() => skip(1)} />
    {#if level === "full"}
      <IconButton icon={repeatIcon} label={repeatLabel}
        tone={playback.repeat === "off" ? "muted" : "selected"} pressed={playback.repeat !== "off"}
        onclick={() => playback.cycleRepeat()} />
    {/if}
  </div>

  <div class="now" class:idle={!track}>
    {#if track}
      <!-- The cover repeats the button's action for pointer users; the button is the accessible target. -->
      <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
      <div class="cover" onclick={() => openDetail()}><Cover src={track.thumbnailSquareUrl} size="36px" radius="5px" /></div>
      <button type="button" class="meta" onclick={() => openDetail()} title={t("打开播放详情", "Open now playing")}>
        <span class="title">{track.title}</span>
        {#if playback.snapshot.status === "error"}
          <span class="artist error" title={gone ? t("已下架、设为私享或有地区限制", "Removed, private or blocked in your region") : undefined}>{needsTools
            ? t("需要安装 yt-dlp，见设置 → 关于", "Needs yt-dlp — see Settings → About")
            : gone ? t("YouTube 上已无法播放这首", "No longer playable on YouTube")
            : t("无法播放这首歌，点播放键重试", "Couldn’t play this track. Press play to retry.")}</span>
        {:else}
          <span class="artist">{artist}</span>
        {/if}
      </button>
      <div class="progress">
        <Slider value={playback.progress} tone="playing" step={0.001} label={t("播放进度", "Playback position")}
          valueText={`${time(playback.snapshot.positionMs)} / ${time(playback.snapshot.durationMs)}`}
          oncommit={value => playback.seek(value)} />
      </div>
    {:else}
      <img class="profile" src="/foundry-art/desktop/player-side-profile.png" alt="" draggable="false" />
    {/if}
  </div>

  <div class="tools">
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <div class="anchor" bind:this={moreAnchor} onkeydown={moreKey}>
      <IconButton icon="more" label={t("更多", "More")} disabled={!hasMore} aria-haspopup="menu"
        aria-expanded={moreOpen} pressed={moreOpen} onclick={() => { moreOpen = !moreOpen; outputOpen = false; }} />
      {#if moreOpen}
        <div class="menu" role="menu" aria-label={t("更多", "More")}>
          {#if level === "tight"}
            <button type="button" role="menuitem" disabled={!track} onclick={() => skip(-1)}>
              <Icon name="previous" size="14px" />{t("上一首", "Previous")}
            </button>
          {/if}
          {#if level !== "full"}
            <button type="button" role="menuitemcheckbox" aria-checked={playback.shuffle} onclick={() => playback.setShuffle(!playback.shuffle)}>
              <Icon name="shuffle" size="14px" />{t("随机播放", "Shuffle")}<span class="state">{playback.shuffle ? t("开", "On") : t("关", "Off")}</span>
            </button>
            <button type="button" role="menuitem" onclick={() => playback.cycleRepeat()}>
              <Icon name={repeatIcon} size="14px" />{t("循环", "Repeat")}<span class="state">{repeatLabel}</span>
            </button>
            <button type="button" role="menuitem" aria-haspopup="menu" onclick={() => { moreOpen = false; outputOpen = true; }}>
              <Icon name="output" size="14px" />{t("播放设备…", "Output device…")}
            </button>
          {/if}
          {#if track}
            {#if level !== "full"}<hr />{/if}
            {#if downloadingNow}
              <button type="button" role="menuitem" disabled><Icon name="download" size="14px" />{t("正在下载…", "Downloading…")}</button>
            {:else if offline}
              <button type="button" role="menuitem" onclick={() => act(() => void vault.remove(track.videoId))}>
                <Icon name="downloaded" size="14px" />{t("移除离线副本", "Remove offline copy")}
              </button>
            {:else}
              <button type="button" role="menuitem" onclick={() => act(() => void vault.download(track, false))}>
                <Icon name="download" size="14px" />{t("下载到离线储藏库", "Download for offline")}
              </button>
              {#if isVideo}
                <button type="button" role="menuitem" onclick={() => act(() => void vault.download(track, true))}>
                  <Icon name="video" size="14px" />{t("下载音频与视频", "Download audio and video")}
                </button>
              {/if}
            {/if}
            <button type="button" role="menuitem" onclick={() => act(() => ui.toggle("vault"))}>
              <Icon name="vault" size="14px" />{t("离线储藏库…", "Offline Vault…")}
            </button>
          {/if}
          {#if level === "tight"}
            <div class="menu-volume">
              <Icon name={silent ? "muted" : "volume"} size="14px" />
              <Slider value={volume} label={t("音量", "Volume")} step={0.02}
                valueText={silent ? t("已静音", "Muted") : `${Math.round(volume * 100)}%`}
                oninput={value => playback.setVolume(value)} oncommit={value => playback.setVolume(value)} />
            </div>
          {/if}
        </div>
      {/if}
      {#if outputOpen && level !== "full"}<OutputPicker onclose={closeOutputs} />{/if}
    </div>
    {#if level === "full"}
      <div class="anchor" bind:this={outputAnchor}>
        <IconButton icon="output" label={t("播放设备", "Output device")} aria-haspopup="menu"
          aria-expanded={outputOpen} pressed={outputOpen} onclick={() => (outputOpen = !outputOpen)} />
        {#if outputOpen}<OutputPicker onclose={closeOutputs} />{/if}
      </div>
    {/if}
    <div class="volume">
      <IconButton icon={silent ? "muted" : "volume"} pressed={silent}
        label={silent ? t("取消静音", "Unmute") : t("静音", "Mute")}
        onclick={toggleMute} />
      {#if level !== "tight"}
        <div class="volume-rail">
          <Slider value={volume} label={t("音量", "Volume")} step={0.02}
            valueText={silent ? t("已静音", "Muted") : `${Math.round(volume * 100)}%`}
            oninput={value => playback.setVolume(value)} oncommit={value => playback.setVolume(value)} />
        </div>
      {/if}
    </div>
  </div>
</Capsule>
</div>

<style>
  .fit { width: 100%; display: flex; justify-content: center; }
  :global(.player) {
    width: 100%; max-width: var(--player-width);
    height: var(--player-height);
    gap: var(--space-2) !important;
    padding-inline: 8px !important;
  }
  .transport, .tools { display: flex; align-items: center; gap: 0; flex: none; }
  /* Cover on the left; title + artist above, progress rail below, both aligned to the text. */
  .now {
    flex: 1; min-width: 0; height: 100%;
    display: grid; grid-template-columns: 36px minmax(0, 1fr); grid-template-rows: auto auto;
    column-gap: 10px; align-content: center;
  }
  .now.idle { display: flex; align-items: center; justify-content: center; }
  /* The mark is white on transparent: shown as-is on dark, inverted to ink on light. */
  .profile { height: 30px; width: auto; opacity: .8; filter: invert(1) brightness(.35); }
  :global([data-theme="dark"]) .profile { filter: none; }

  .cover { grid-row: 1 / 3; align-self: center; cursor: pointer; }
  .meta {
    display: grid; min-width: 0; line-height: 1.2;
    border: 0; padding: 0; background: none; text-align: left; cursor: pointer;
  }
  .meta:focus-visible { outline: none; text-decoration: underline; text-underline-offset: 3px; }
  .title { font-weight: 600; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .artist { font-size: var(--text-sm); color: var(--ink-2); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .artist.error { color: var(--danger); }
  .progress { grid-column: 2; margin-top: 3px; }
  .progress :global(.slider) { height: 10px; display: block; }

  .volume { display: flex; align-items: center; }
  .anchor { position: relative; }
  .volume-rail { width: 96px; padding: 0 6px 0 2px; }
  :global(.player.compact) .volume-rail { width: 72px; }

  .menu {
    position: absolute; right: 0; bottom: calc(100% + 8px + var(--capsule-pad)); z-index: 40;
    min-width: 210px; padding: 6px; border-radius: var(--radius-md); display: grid;
    background: var(--glass-strong); border: 1px solid var(--glass-line); box-shadow: var(--glass-shadow);
    backdrop-filter: blur(var(--blur)) saturate(var(--saturate));
    -webkit-backdrop-filter: blur(var(--blur)) saturate(var(--saturate));
  }
  .menu button {
    display: flex; align-items: center; gap: 10px; padding: 8px 10px; border: 0; border-radius: var(--radius-sm);
    background: none; text-align: left; cursor: pointer; white-space: nowrap;
  }
  .menu button:hover:not(:disabled), .menu button:focus-visible { background: var(--hover); outline: none; }
  .menu button:disabled { opacity: .4; cursor: default; }
  .menu .state { margin-left: auto; padding-left: 12px; color: var(--ink-3); font-size: var(--text-sm); }
  .menu button[aria-checked="true"] .state { color: var(--selected); }
  .menu-volume { display: flex; align-items: center; gap: 10px; padding: 8px 10px; }
  .menu hr { border: 0; border-top: 1px solid var(--line); margin: 4px 6px; }
</style>
