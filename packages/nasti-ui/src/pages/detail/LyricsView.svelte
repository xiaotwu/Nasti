<script lang="ts">
  // Lyrics tab (design §6): lines straight on the background, no panel or dividers.
  // Synced lyrics follow playback: the current line is full ink and kept in view; clicking a line
  // seeks there. After you scroll by hand, following pauses for a few seconds.
  import Icon from "../../components/Icon.svelte";
  import type { TrackItem } from "../../ipc/backend";
  import { t } from "../../i18n";
  import { lyrics } from "../../state/lyrics.svelte";
  import { playback } from "../../state/playback.svelte";
  import { settings } from "../../state/settings.svelte";

  let { track }: { track: TrackItem } = $props();

  const entry = $derived(lyrics.for(track));
  const result = $derived(entry?.status === "done" ? entry.result : null);
  const isPlaying = $derived(playback.track?.videoId === track.videoId);
  const current = $derived.by(() => {
    if (!result?.synced || !isPlaying) return -1;
    const position = playback.snapshot.positionMs;
    let index = -1;
    for (let i = 0; i < result.lines.length; i++) {
      if (result.lines[i].startMs <= position) index = i;
      else break;
    }
    return index;
  });

  let scroller = $state<HTMLElement>();
  let followPausedUntil = 0;
  const reduced = matchMedia("(prefers-reduced-motion: reduce)");

  // Keep the current line about 38% down the column.
  $effect(() => {
    const index = current;
    if (index < 0 || !scroller || performance.now() < followPausedUntil) return;
    const line = scroller.querySelector<HTMLElement>(`[data-line="${index}"]`);
    if (!line) return;
    const top = line.offsetTop - scroller.clientHeight * 0.38 + line.offsetHeight / 2;
    scroller.scrollTo({ top, behavior: reduced.matches ? "auto" : "smooth" });
  });

  // A new track starts from the top.
  $effect(() => {
    void track.videoId;
    scroller?.scrollTo({ top: 0 });
  });

  // The host names sources in Chinese; the English interface gets English names.
  const credit = (attribution: string) => t(attribution, attribution
    .replace("翻译：网易云音乐", "translation: NetEase Cloud Music")
    .replace("网易云音乐", "NetEase Cloud Music"));

  function pauseFollowing() {
    followPausedUntil = performance.now() + 4000;
  }

  function seek(index: number) {
    if (!result?.synced || !isPlaying || playback.snapshot.durationMs <= 0) return;
    followPausedUntil = 0;
    void playback.seek(result.lines[index].startMs / playback.snapshot.durationMs);
  }
</script>

{#if !entry || entry.status === "loading"}
  <p class="state">{t("正在读取歌词…", "Loading lyrics…")}</p>
{:else if entry.status === "error"}
  <div class="state">
    <p>{t("歌词暂时无法读取。", "Lyrics couldn’t be loaded.")}</p>
    <button type="button" class="retry" onclick={() => lyrics.retry(track)}>
      <Icon name="retry" size="14px" />{t("重试", "Retry")}
    </button>
  </div>
{:else if result && result.lines.length === 0}
  <div class="state">
    <p>{result.instrumental ? t("纯音乐，无歌词", "Instrumental") : t("暂无同步歌词", "No lyrics for this track")}</p>
    <button type="button" class="retry" onclick={() => lyrics.retry(track)}>
      <Icon name="retry" size="14px" />{t("重新查找", "Search again")}
    </button>
  </div>
{:else if result}
  <!-- Wheel / touch / keys only pause auto-follow; the region itself is not a control. -->
  <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
  <div class="scroller" class:plain={!result.synced} bind:this={scroller}
    onwheel={pauseFollowing} ontouchmove={pauseFollowing} onkeydown={pauseFollowing}
    role="region" aria-label={t("歌词", "Lyrics")} tabindex="-1">
    <ol>
      {#each result.lines as line, index (index)}
        <li data-line={index} class:current={index === current} class:past={current >= 0 && index < current}
          class:gap={!line.text}>
          {#if result.synced && isPlaying && line.text}
            <button type="button" onclick={() => seek(index)} aria-current={index === current ? "true" : undefined}>
              <span class="text">{line.text}</span>
              {#if line.translation && settings.lyricTranslations}<span class="translation">{line.translation}</span>{/if}
            </button>
          {:else}
            <span class="text">{line.text}</span>
            {#if line.translation && settings.lyricTranslations}<span class="translation">{line.translation}</span>{/if}
          {/if}
        </li>
      {/each}
    </ol>
    <p class="credit">
      {#if result.attribution}{t(`歌词来源：${credit(result.attribution)}`, `Lyrics: ${credit(result.attribution)}`)}<span aria-hidden="true"> · </span>{/if}
      <button type="button" class="again" onclick={() => lyrics.retry(track)}
        title={t("歌词不对或缺失时，重新向各来源查找", "If the lyrics are wrong or missing, ask the sources again")}>{t("重新查找", "Search again")}</button>
    </p>
  </div>
{/if}

<style>
  .state { margin: 0; padding-top: 18vh; color: var(--ink-3); font-size: var(--text-lg); }
  .state p { margin: 0 0 12px; }
  .retry {
    display: inline-flex; align-items: center; gap: 6px; padding: 6px 14px; cursor: pointer;
    border-radius: var(--radius-pill); border: 1px solid var(--line); background: transparent; font-size: var(--text-sm);
  }
  .retry:hover { background: var(--hover); }

  .scroller {
    height: 100%; overflow-y: auto; scrollbar-width: none; outline: none;
    padding: 30vh 0 40vh;
    mask-image: linear-gradient(transparent, #000 14%, #000 82%, transparent);
    -webkit-mask-image: linear-gradient(transparent, #000 14%, #000 82%, transparent);
    user-select: text; -webkit-user-select: text;
  }
  .scroller::-webkit-scrollbar { display: none; }
  ol { list-style: none; margin: 0; padding: 0; display: grid; gap: 26px; }

  li { color: var(--ink-3); transition: color var(--dur-slow) var(--ease), opacity var(--dur-slow) var(--ease); }
  li.past { opacity: .55; }
  li.current { color: var(--ink); opacity: 1; }
  li.gap { height: 4px; }
  button { all: unset; display: grid; gap: 6px; cursor: pointer; border-radius: var(--radius-sm); }
  button:hover .text { color: var(--ink-2); }
  li.current button:hover .text { color: var(--ink); }
  button:focus-visible { outline: 2px solid var(--focus); outline-offset: 6px; }
  .text { display: block; font-size: clamp(24.08px, calc(17.55px + 0.8167vw), 28px); line-height: 1.28; font-weight: 650; letter-spacing: -.01em; }
  .translation { display: block; font-size: var(--text-lg); line-height: 1.45; font-weight: 400; color: var(--ink-3); }
  li.current .translation { color: var(--ink-2); }

  /* Untimed lyrics read as a text, not a karaoke column. */
  .plain { padding-top: 6vh; }
  .plain ol { gap: 10px; }
  .plain .text { font-size: var(--text-xl); font-weight: 500; color: var(--ink-2); }
  .plain li.gap { height: 10px; }

  .credit { margin: 40px 0 0; font-size: var(--text-xs); color: var(--ink-3); letter-spacing: .02em; }
  .credit .again { display: inline; color: var(--ink-2); text-decoration: underline; text-underline-offset: 2px; }
  .credit .again:hover { color: var(--ink); }
</style>
