<script lang="ts">
  // Playback detail (design §6): the extracted 3D cassette on the left (app/SceneHost), the
  // list / lyrics / video stage on the right. Tabs live in the top bar (decision D4).
  import Cover from "../../components/Cover.svelte";
  import IconButton from "../../components/IconButton.svelte";
  import { activeScene } from "../../state/archive";
  import type { TrackItem } from "../../ipc/backend";
  import { t } from "../../i18n";
  import { focusArchive } from "../../state/archive";
  import { library } from "../../state/library.svelte";
  import { playback } from "../../state/playback.svelte";
  import { ui } from "../../state/ui.svelte";
  import { settings } from "../../state/settings.svelte";
  import { theme } from "../../theme/theme.svelte";
  import AddToPlaylist from "./AddToPlaylist.svelte";
  import LyricsView from "./LyricsView.svelte";
  import TrackList from "./TrackList.svelte";
  import VideoStage from "./VideoStage.svelte";

  const track = $derived(ui.detailTrack ?? playback.track ?? library.selected);

  // Where the detail track lives: its library column (so it has a cassette), else the play queue.
  const home = $derived.by(() => {
    if (!track) return null;
    const key = track.entryId ?? track.videoId;
    const order = [library.column, ...library.columns.keys()];
    for (const column of order) {
      const index = library.columns[column]?.tracks.findIndex(item => (item.entryId ?? item.videoId) === key) ?? -1;
      if (index >= 0) return { column, index };
    }
    return null;
  });
  const list = $derived(home ? library.columns[home.column].tracks : playback.queue.length ? playback.queue : track ? [track] : []);
  const listKey = $derived(home ? library.columns[home.column].playlistId : "queue");
  const artist = $derived(track?.artists.map(a => a.name).join(", ") ?? "");

  function select(next: TrackItem) {
    ui.detailTrack = next;
    const index = list.findIndex(item => (item.entryId ?? item.videoId) === (next.entryId ?? next.videoId));
    if (home && index >= 0) focusArchive(home.column, index);
  }

  // Design §11: the far silhouette shows on the lyrics tab only, and hides while a side panel is open.
  const silhouette = $derived(ui.detailTab === "lyrics" && settings.silhouette && !ui.panel);
</script>

{#if track}
  <section class="detail" aria-label={t("播放详情", "Now playing")}>
    {#if silhouette}
      <img class="silhouette {theme.resolved}" alt="" draggable="false"
        src={theme.resolved === "dark" ? "/foundry-art/desktop/silhouette-dark.webp" : "/foundry-art/desktop/silhouette-light.webp"} />
    {/if}

    <!-- A track outside the library has no cassette in the archive; show its cover instead,
         over a quiet backdrop (the archive would otherwise show through, labels and all). -->
    {#if !home}
      <div class="backdrop" aria-hidden="true"></div>
      <div class="sleeve">
        <Cover src={track.thumbnailSquareUrl} size="min(34vw, 46vh)" radius="14px" />
        <div class="caption">
          <strong>{track.title}</strong>
          <span>{[artist, track.album?.name].filter(Boolean).join(" · ")}</span>
        </div>
      </div>
    {/if}

    <div class="stage">
      {#if ui.detailTab === "lyrics"}<LyricsView {track} />
      {:else if ui.detailTab === "list"}<TrackList {list} {listKey} selected={track} onselect={select} />
      {:else}<VideoStage {track} />{/if}
    </div>

    <!-- Design §15: add the detail track to one of your playlists. -->
    <AddToPlaylist {track} />

    <!-- Design §12: the cassette side leads into the 360° viewer (only a library track has one). -->
    {#if home && activeScene()}
      <div class="inspect">
        <IconButton icon="explode" label={t("360° 档案拆解", "360° cassette inspection")} size="36px"
          onclick={() => ui.openViewer()} />
      </div>
    {/if}
  </section>
{/if}

<style>
  .detail { position: absolute; inset: 0; pointer-events: none; }
  .detail > * { pointer-events: auto; }

  /* Right stage: from ~56% across to the shell edge, between the top bar and the player. */
  .stage {
    position: absolute; z-index: 2; left: 56%; right: var(--shell-pad);
    top: 96px; bottom: calc(22px + var(--player-height) + 24px);
    min-width: 0;
  }

  /* The image carries its own backdrop: fade every edge so only the figure remains, low contrast. */
  .silhouette {
    position: absolute; z-index: 1; right: 0; bottom: 0; height: 92%; width: auto; pointer-events: none;
    mask-image: radial-gradient(ellipse 62% 58% at 62% 42%, #000 40%, transparent 100%);
    -webkit-mask-image: radial-gradient(ellipse 62% 58% at 62% 42%, #000 40%, transparent 100%);
    opacity: .8;
  }
  .silhouette.light { mix-blend-mode: multiply; }
  .silhouette.dark { mix-blend-mode: lighten; opacity: .55; }

  .inspect {
    position: absolute; z-index: 3; left: calc(var(--shell-pad) + 46px);
    bottom: calc(22px + var(--player-height) + 24px);
  }
  .inspect :global(.icon-button) {
    background: var(--glass-strong); border: 1px solid var(--glass-line); box-shadow: var(--glass-shadow);
    backdrop-filter: blur(var(--blur)) saturate(var(--saturate));
    -webkit-backdrop-filter: blur(var(--blur)) saturate(var(--saturate));
  }

  .backdrop { position: absolute; inset: 0; background: var(--bg); opacity: .94; pointer-events: none; }
  .sleeve {
    position: absolute; z-index: 2; left: var(--shell-pad); width: calc(52% - var(--shell-pad)); top: 96px;
    bottom: calc(22px + var(--player-height) + 24px);
    display: grid; place-content: center; justify-items: center; gap: 18px;
  }
  .sleeve :global(.cover) { box-shadow: 0 24px 60px rgb(0 0 0 / .22); }
  .caption { display: grid; gap: 4px; text-align: center; max-width: 34vw; }
  .caption strong { font-size: var(--text-xl); }
  .caption span { color: var(--ink-2); }

  @media (max-width: 900px) {
    .stage { left: 50%; }
  }
</style>
