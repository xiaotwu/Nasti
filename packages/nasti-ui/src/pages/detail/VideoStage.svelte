<script lang="ts">
  // Video tab (design §6, decision D8). The poster shows first; "Play MV" swaps the song for its
  // video, which the host draws as a native surface over `.viewport`. Leaving the tab hands the
  // song back (state/mv.svelte.ts holds the rules).
  import { onDestroy } from "svelte";
  import Icon from "../../components/Icon.svelte";
  import type { TrackItem } from "../../ipc/backend";
  import { t } from "../../i18n";
  import { backend } from "../../state/backend";
  import { mv } from "../../state/mv.svelte";
  import { playback } from "../../state/playback.svelte";
  import { ui } from "../../state/ui.svelte";

  let { track }: { track: TrackItem } = $props();

  // Prefer the music video's own still once it is known. `hqdefault` exists for every video (a
  // missing `maxresdefault` answers 404 *with* a grey placeholder image, so it can't be detected);
  // its 4:3 letterbox bars fall outside the 16:9 frame under object-fit: cover.
  const isYoutubeId = (id: string | null) => Boolean(id && /^[\w-]{11}$/.test(id));
  const poster = $derived(isYoutubeId(mv.videoId) && mv.track?.videoId === track.videoId
    ? `https://i.ytimg.com/vi/${mv.videoId}/hqdefault.jpg`
    : track.thumbnailWideUrl ?? track.thumbnailSquareUrl);
  const showingVideo = $derived(mv.phase === "playing" && playback.snapshot.mode === "video");
  const preview = backend().kind === "preview";
  // Windows: the host plays the sound and gives the picture's address; the page draws it, muted,
  // following the host's clock. macOS draws a native surface over `.viewport` instead.
  const videoUrl = $derived(showingVideo ? playback.snapshot.videoUrl ?? null : null);
  let video = $state<HTMLVideoElement>();

  $effect(() => {
    const element = video;
    if (!element || !videoUrl) return;
    const { status, positionMs } = playback.snapshot;
    const target = positionMs / 1000;
    const drift = element.currentTime - target;
    if (status === "playing") {
      // Small drift is taken up by playing slightly faster or slower; a jump is a seek.
      if (Math.abs(drift) > 0.4) { element.currentTime = target; element.playbackRate = 1; }
      else element.playbackRate = Math.abs(drift) > 0.04 ? 1 - Math.max(-0.06, Math.min(0.06, drift * 0.5)) : 1;
      if (element.paused) void element.play().catch(() => {});
    } else {
      if (!element.paused) element.pause();
      if (status !== "loading" && Math.abs(drift) > 0.05) element.currentTime = target;
    }
  });

  $effect(() => { void mv.enter(track); });
  onDestroy(() => {
    void backend().playback.setVideoFrame(null).catch(() => {});
    void mv.leave();
  });

  // A side panel covers the stage: hand the song back, as when leaving the tab.
  $effect(() => { if (ui.panel && (mv.phase === "playing" || mv.phase === "preparing")) void mv.leave(); });
  // "Next" in the player (or the host) replaced the video with audio.
  $effect(() => { void playback.snapshot.mode; mv.noticeExternalSwitch(); });

  // Native surface placement. Hidden while a popover could overlap it (it draws above the page).
  let viewport = $state<HTMLElement>();
  let sent = "";
  function place() {
    const rect = showingVideo && !ui.popover && viewport ? viewport.getBoundingClientRect() : null;
    const frame = rect && rect.width > 2 && rect.height > 2
      ? { x: Math.round(rect.left), y: Math.round(rect.top), width: Math.round(rect.width), height: Math.round(rect.height) } : null;
    const key = JSON.stringify(frame);
    if (key === sent) return;
    sent = key;
    void backend().playback.setVideoFrame(frame).catch(() => {});
  }
  $effect(() => {
    void showingVideo; void ui.popover;
    place();
    if (!viewport) return;
    const observer = new ResizeObserver(place);
    observer.observe(viewport);
    window.addEventListener("resize", place);
    return () => { observer.disconnect(); window.removeEventListener("resize", place); };
  });

  const label = $derived(mv.phase === "error" ? t("重试 MV", "Retry music video") : t("从头播放 MV", "Play music video from the start"));
</script>

<div class="stage">
  <div class="viewport" bind:this={viewport} class:live={showingVideo && !videoUrl}>
    {#if videoUrl}
      <!-- svelte-ignore a11y_media_has_caption -->
      <video bind:this={video} src={videoUrl} muted playsinline disablepictureinpicture preload="auto"></video>
    {:else if !showingVideo || ui.popover || preview}
      <img src={poster} alt="" draggable="false" class:dim={mv.phase === "none" || mv.phase === "unknown" || mv.phase === "offline"} />
    {/if}

    {#if mv.phase === "ready" || mv.phase === "error"}
      <button type="button" class="play" onclick={() => mv.start()}>
        <Icon name={mv.phase === "error" ? "retry" : "play"} size="16px" />{label}
      </button>
    {:else if mv.phase === "unknown"}
      <button type="button" class="play" onclick={() => mv.retryLookup()}>
        <Icon name="retry" size="16px" />{t("重新查找", "Search again")}
      </button>
    {:else if showingVideo && preview}
      <span class="badge">{t("MV 播放中 · 浏览器预览没有画面", "Music video playing · no picture in the browser preview")}</span>
    {/if}
  </div>

  <p class="note" class:error={mv.phase === "error"} aria-live="polite">
    {#if mv.phase === "resolving"}{t("正在查找 MV…", "Looking for the music video…")}
    {:else if mv.phase === "none"}{t("此曲暂无 MV", "This track has no music video")}
    {:else if mv.phase === "unknown"}{t("暂时查不到 MV，可以重新查找。", "The music video couldn’t be looked up. You can search again.")}
    {:else if mv.phase === "offline"}{t("离线，MV 未下载", "Offline. The music video isn’t downloaded.")}
    {:else if mv.phase === "preparing"}{t("正在准备 MV…", "Preparing the music video…")}
    {:else if mv.phase === "returning"}{t("正在恢复歌曲…", "Restoring the song…")}
    {:else if mv.phase === "error"}{t("MV 播放失败，已恢复原来的歌曲。", "The music video couldn’t play; the song is back.")}
    {:else if mv.phase === "ready"}{t("MV 与歌曲版本时长不同，将从头播放；离开视频页会回到歌曲原来的位置。", "The video plays from the start; leaving this tab returns to the song where it was.")}
    {/if}
  </p>
</div>

<style>
  .stage { padding-top: 8vh; }
  .viewport {
    position: relative; aspect-ratio: 16 / 9; border-radius: var(--radius-md); overflow: hidden;
    background: #000;
  }
  .viewport:not(.live) { background: var(--hover); }
  /* The native video surface is square-cornered; match it while it is showing. */
  .viewport.live { border-radius: 0; }
  img { width: 100%; height: 100%; object-fit: cover; display: block; transition: opacity var(--dur-med) var(--ease); }
  video { width: 100%; height: 100%; object-fit: contain; display: block; background: #000; }
  img.dim { opacity: .35; filter: grayscale(.6); }
  .play, .badge {
    position: absolute; left: 50%; top: 50%; transform: translate(-50%, -50%);
    display: inline-flex; align-items: center; gap: 8px; padding: 10px 18px; white-space: nowrap;
    border-radius: var(--radius-pill); background: var(--glass-strong); color: var(--ink); box-shadow: var(--glass-shadow);
    backdrop-filter: blur(var(--blur)); -webkit-backdrop-filter: blur(var(--blur));
  }
  .play { border: 0; cursor: pointer; font-size: var(--text-md); }
  .play:hover { background: var(--bg-raised); }
  .badge { font-size: var(--text-sm); color: var(--ink-2); }
  .note { margin: 12px 2px 0; font-size: var(--text-sm); color: var(--ink-3); min-height: 1.4em; }
  .note.error { color: var(--danger); }
</style>
