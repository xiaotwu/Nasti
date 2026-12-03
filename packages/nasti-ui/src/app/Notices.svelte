<script lang="ts">
  import { fly } from "svelte/transition";
  import Icon from "../components/Icon.svelte";
  import { t } from "../i18n";
  import { ui } from "../state/ui.svelte";
</script>

<div class="notices" aria-live="polite">
  {#each ui.notices as notice (notice.id)}
    <div class="notice" class:error={notice.tone === "error"} role={notice.tone === "error" ? "alert" : "status"}
      transition:fly={{ y: 10, duration: 160 }}>
      <span>{notice.text}</span>
      {#each notice.actions ?? [] as action (action.label)}
        <button type="button" class="action" class:primary={action.primary}
          onclick={() => { ui.dismiss(notice.id); action.run(); }}>{action.label}</button>
      {/each}
      <button type="button" class="close" aria-label={t("关闭提示", "Dismiss")} onclick={() => ui.dismiss(notice.id)}><Icon name="close" size="12px" /></button>
    </div>
  {/each}
</div>

<style>
  /* Just above the player, centred: side drawers (search, Vault) own the top right. */
  .notices {
    position: absolute; left: 50%; transform: translateX(-50%); z-index: 60;
    bottom: calc(22px + var(--player-height) + 12px);
    display: grid; gap: 8px; justify-items: center; pointer-events: none;
  }
  .notice {
    pointer-events: auto; display: flex; align-items: center; gap: 10px; max-width: 360px;
    padding: 10px 10px 10px 14px; border-radius: var(--radius-md); font-size: var(--text-sm);
    background: var(--glass-strong); border: 1px solid var(--glass-line); box-shadow: var(--glass-shadow);
    border-left: 3px solid var(--ink-3);
    backdrop-filter: blur(var(--blur)) saturate(var(--saturate));
    -webkit-backdrop-filter: blur(var(--blur)) saturate(var(--saturate));
  }
  .notice.error { border-left-color: var(--danger); }
  .notice:has(.action) { border-left-color: var(--selected); }
  .close { border: 0; background: none; color: var(--ink-3); cursor: pointer; display: grid; padding: 4px; border-radius: 50%; }
  .close:hover { background: var(--hover); color: var(--ink); }
  .action {
    border: 1px solid var(--line); background: transparent; color: var(--ink); cursor: pointer; white-space: nowrap;
    padding: 4px 12px; border-radius: var(--radius-pill); font-size: var(--text-sm);
  }
  .action:hover { background: var(--hover); }
  .action.primary { background: var(--primary); color: var(--primary-ink); border-color: transparent; }
  .action.primary:hover { filter: brightness(1.06); background: var(--primary); }
</style>
