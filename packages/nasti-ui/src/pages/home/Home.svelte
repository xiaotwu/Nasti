<script lang="ts">
  // The archive itself is the 3D scene behind every page (app/SceneHost). Home adds only the
  // signed-out entry over the decorative archive (decision D3).
  import { t } from "../../i18n";
  import { account } from "../../state/account.svelte";
  import { ui } from "../../state/ui.svelte";
</script>

<!-- Hidden while a side panel is open, so only one place asks you to start. -->
{#if account.status === "signed-out" && !ui.panel}
  <section class="home" aria-label={t("开始使用", "Get started")}>
    <div class="entry">
      <p class="lead">{t("连接 YouTube Music，把你的歌单排进档案阵列。", "Connect YouTube Music to file your playlists into the archive.")}</p>
      <div class="buttons">
        <button type="button" class="filled" disabled={account.busy}
          onclick={() => (account.canConnect ? account.connect() : ui.toggle("account"))}>
          {account.busy ? t("正在连接…", "Connecting…") : t("使用 Google 继续", "Continue with Google")}
        </button>
        <button type="button" class="plain" onclick={() => ui.toggle("search")}>{t("先搜索歌曲", "Search songs first")}</button>
      </div>
    </div>
  </section>
{/if}

<style>
  .home { position: absolute; inset: 0; display: grid; place-items: center; pointer-events: none; }
  .entry {
    pointer-events: auto; text-align: center; max-width: 440px;
    padding: var(--space-5) var(--space-6); border-radius: var(--radius-md);
    background: var(--glass); border: 1px solid var(--glass-line); box-shadow: var(--glass-shadow);
    backdrop-filter: blur(var(--blur)) saturate(var(--saturate));
    -webkit-backdrop-filter: blur(var(--blur)) saturate(var(--saturate));
  }
  .lead { margin: 0 0 var(--space-4); font-size: var(--text-lg); line-height: 1.5; }
  .buttons { display: flex; gap: var(--space-2); justify-content: center; }
  .buttons button { border-radius: var(--radius-pill); padding: 7px 16px; cursor: pointer; border: 1px solid var(--line); white-space: nowrap; }
  .filled { background: var(--primary); color: var(--primary-ink); border-color: transparent !important; }
  .plain { background: transparent; }
  .plain:hover { background: var(--hover); }
  button:disabled { opacity: .5; }
</style>
