<script lang="ts">
  // Vault capacity panel (design §13, expanded view): usage ring, remaining and limit on the
  // left with "adjust limit"; every offline copy on the right with its kind and "remove".
  import { onMount } from "svelte";
  import Icon from "../../components/Icon.svelte";
  import Cover from "../../components/Cover.svelte";
  import { t } from "../../i18n";
  import { ui } from "../../state/ui.svelte";
  import { MAX_LIMIT, MIB, mib, vault } from "../../state/vault.svelte";

  onMount(() => { void vault.refresh(); });

  const used = $derived(vault.stats?.usedBytes ?? 0);
  const limit = $derived(vault.stats?.limitBytes ?? 0);
  const fraction = $derived(limit > 0 ? Math.min(1, used / limit) : 0);
  const circumference = 2 * Math.PI * 70;

  let editing = $state(false);
  let draft = $state(256);
  let limitError = $state<string | null>(null);
  function startEdit() { draft = Math.round(limit / MIB) || 256; limitError = null; editing = true; }
  async function saveLimit() {
    const bytes = Math.round(draft) * MIB;
    if (!Number.isFinite(draft) || draft < 1) { limitError = t("请输入有效的大小。", "Enter a valid size."); return; }
    if (bytes > MAX_LIMIT) { limitError = t("存储上限不得超过 2 GiB。", "The limit can’t exceed 2 GiB."); return; }
    limitError = await vault.setLimit(bytes);
    if (!limitError) editing = false;
  }
</script>

<section class="vault-page" aria-label={t("离线储藏库", "Offline Vault")}>
  <header>
    <button type="button" class="back" onclick={() => { ui.go("home"); ui.panel = "vault"; }}>
      <Icon name="back" size="13px" />{t("返回抽屉", "Back to drawer")}
    </button>
    <h1>{t("离线储藏库", "Offline Vault")}</h1>
  </header>

  <div class="layout">
    <div class="card">
      <h2>{t("储藏空间", "Storage")}</h2>
      <div class="ring">
        <svg viewBox="0 0 160 160" aria-hidden="true">
          <circle cx="80" cy="80" r="70" class="track-ring" />
          <circle cx="80" cy="80" r="70" class="fill-ring" stroke-dasharray={circumference}
            stroke-dashoffset={circumference * (1 - fraction)} transform="rotate(-90 80 80)" />
        </svg>
        <div class="figure"><b>{mib(used)}</b><span>{t("已用 MiB", "MiB used")}</span></div>
      </div>
      <dl>
        <dt>{t("剩余额度", "Remaining")}</dt><dd>{mib(Math.max(0, limit - used))} MiB</dd>
        <dt>{t("存储上限", "Limit")}</dt><dd>{mib(limit)} MiB</dd>
      </dl>
      {#if editing}
        <form class="limit" onsubmit={event => { event.preventDefault(); void saveLimit(); }}>
          <label>
            <input type="number" min="1" max="2048" step="1" bind:value={draft} aria-label={t("存储上限（MiB）", "Limit (MiB)")} />
            <span>MiB</span>
          </label>
          <button type="submit" class="filled">{t("保存", "Save")}</button>
          <button type="button" class="plain" onclick={() => (editing = false)}>{t("取消", "Cancel")}</button>
        </form>
        <p class="hint" class:error={limitError}>{limitError ?? t("最多 2048 MiB；不能低于已用空间。", "Up to 2048 MiB, and not below what is used.")}</p>
      {:else}
        <button type="button" class="plain" onclick={startEdit}>{t("调整上限", "Adjust limit")}</button>
      {/if}
    </div>

    <div class="copies">
      <div class="head">
        <h2>{t("离线副本", "Offline copies")}</h2>
        <span>{t(`${vault.items.length} 首可离线播放`, `${vault.items.length} available offline`)}</span>
      </div>
      <ol>
        {#each vault.items as item (item.track.videoId)}
          <li>
            <Cover src={item.track.thumbnailSquareUrl} size="52px" radius="6px" />
            <div class="text">
              <strong>{item.track.title}</strong>
              <span>{item.track.artists.map(a => a.name).join(", ")}</span>
            </div>
            <span class="kind">{item.track.isVaultVideoDownloaded ? t("音频与视频", "Audio and video") : t("音频", "Audio")}</span>
            <span class="size">{mib(item.bytes)} MiB</span>
            <button type="button" class="plain" onclick={() => vault.remove(item.track.videoId)}>{t("移除离线副本", "Remove offline copy")}</button>
          </li>
        {:else}
          <li class="empty">{t("还没有离线副本。", "No offline copies yet.")}</li>
        {/each}
      </ol>
      <p class="note">{t("移除副本会保留曲库与歌单中的曲目。", "Removing a copy keeps the track in your library and playlists.")}</p>
    </div>
  </div>
</section>

<style>
  .vault-page { position: absolute; inset: 0; background: var(--bg); padding: 92px var(--shell-pad) calc(22px + var(--player-height) + 20px); overflow-y: auto; }
  header { display: flex; align-items: center; gap: var(--space-4); margin-bottom: var(--space-6); }
  h1 { margin: 0; font-size: var(--text-page); font-weight: 700; }
  .back {
    display: inline-flex; align-items: center; gap: 6px; padding: 6px 14px; cursor: pointer; font-size: var(--text-sm);
    border-radius: var(--radius-pill); border: 1px solid var(--line); background: var(--bg-raised);
  }
  .back:hover { background: var(--hover); }
  .layout { display: grid; grid-template-columns: minmax(240px, 320px) minmax(0, 1fr); gap: var(--space-6); align-items: start; }
  .card { padding: var(--space-5); border-radius: 16px; border: 1px solid var(--line); background: var(--bg-raised); }
  h2 { margin: 0; font-size: var(--text-lg); font-weight: 700; }
  .ring { position: relative; width: 160px; height: 160px; margin: var(--space-5) auto; }
  .ring svg { width: 100%; height: 100%; }
  .track-ring { fill: none; stroke: var(--track); stroke-width: 7; }
  .fill-ring { fill: none; stroke: var(--ink-2); stroke-width: 7; stroke-linecap: round; transition: stroke-dashoffset var(--dur-slow) var(--ease); }
  .figure { position: absolute; inset: 0; display: grid; place-content: center; text-align: center; }
  .figure b { font-size: clamp(30.96px, calc(22.56px + 1.05vw), 36px); font-weight: 700; letter-spacing: -.02em; font-variant-numeric: tabular-nums; }
  .figure span { font-size: var(--text-sm); color: var(--ink-3); }
  dl { display: grid; grid-template-columns: 1fr auto; margin: 0 0 var(--space-4); }
  dt, dd { margin: 0; padding: 10px 0; border-top: 1px solid var(--line); font-size: var(--text-sm); }
  dt { color: var(--ink-2); }
  dd { font-weight: 600; font-variant-numeric: tabular-nums; }
  .plain, .filled {
    padding: 6px 14px; border-radius: var(--radius-pill); cursor: pointer; font-size: var(--text-sm); white-space: nowrap;
    border: 1px solid var(--line); background: var(--bg-raised);
  }
  .plain:hover { background: var(--hover); }
  .filled { background: var(--primary); color: var(--primary-ink); border-color: transparent; }
  .limit { display: flex; align-items: center; gap: var(--space-2); }
  .limit label { display: flex; align-items: center; gap: 6px; }
  .limit input { width: 84px; padding: 6px 8px; border-radius: var(--radius-sm); border: 1px solid var(--line); background: var(--bg); font: inherit; color: var(--ink); }
  .hint { margin: 8px 0 0; font-size: var(--text-xs); color: var(--ink-3); }
  .hint.error { color: var(--danger); }

  .copies .head { display: flex; justify-content: space-between; align-items: baseline; padding-bottom: var(--space-3); border-bottom: 1px solid var(--line); }
  .copies .head span { font-size: var(--text-xs); color: var(--ink-3); }
  ol { list-style: none; margin: 0; padding: 0; }
  li { display: grid; grid-template-columns: 52px minmax(0, 1fr) auto auto auto; align-items: center; gap: var(--space-4); padding: 12px 0; border-bottom: 1px solid var(--line); content-visibility: auto; contain-intrinsic-size: auto 77px; }
  li.empty { display: block; color: var(--ink-3); }
  .text { display: grid; min-width: 0; gap: 2px; }
  .text strong { white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .text span { font-size: var(--text-sm); color: var(--ink-2); }
  .kind, .size { font-size: var(--text-sm); color: var(--ink-3); white-space: nowrap; }
  .note { margin: var(--space-4) 0 0; font-size: var(--text-sm); color: var(--ink-3); }
</style>
