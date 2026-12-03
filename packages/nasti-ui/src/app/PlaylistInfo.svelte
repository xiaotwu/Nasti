<script lang="ts">
  // Design §3 "左下歌单信息": which playlist of how many, its name and owner — never the song.
  import { t } from "../i18n";
  import { library } from "../state/library.svelte";

  const pad = (n: number) => String(n).padStart(2, "0");
</script>

{#if library.current}
  <div class="info" aria-label={t(`第 ${library.column + 1} 个歌单，共 ${library.columns.length} 个`, `Playlist ${library.column + 1} of ${library.columns.length}`)}>
    <div class="count">
      <span class="label">{t("歌单 / 总数", "Playlist / Total")}</span>
      <span class="numbers"><b>{pad(library.column + 1)}</b><span class="total">/ {pad(library.columns.length)}</span></span>
    </div>
    <div class="name">
      <span class="title">{library.current.title}</span>
      <span class="owner">{library.current.subtitle ?? ""}</span>
    </div>
  </div>
{/if}

<style>
  .info { display: flex; align-items: flex-end; gap: var(--space-4); min-width: 0; }
  .count { display: grid; flex: none; }
  .label { font-size: var(--text-xs); color: var(--ink-3); letter-spacing: .04em; }
  .numbers { display: flex; align-items: baseline; gap: 6px; line-height: .9; }
  .numbers b { font-size: clamp(39.56px, calc(28.83px + 1.3417vw), 46px); font-weight: 600; letter-spacing: -.03em; font-variant-numeric: tabular-nums; }
  .total { font-size: var(--text-xl); color: var(--ink-3); font-variant-numeric: tabular-nums; }
  .name { display: grid; min-width: 0; padding-bottom: 2px; }
  .title { font-size: var(--text-lg); font-weight: 600; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .owner { font-size: var(--text-sm); color: var(--ink-3); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
</style>
