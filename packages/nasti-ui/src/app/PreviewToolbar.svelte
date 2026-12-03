<script lang="ts">
  // Browser preview only: flip the mock account and theme without opening Settings.
  import { account } from "../state/account.svelte";
  import { theme, type ThemePreference } from "../theme/theme.svelte";

  const themes: { id: ThemePreference; label: string }[] = [
    { id: "system", label: "跟随系统" }, { id: "light", label: "浅色" }, { id: "dark", label: "深色" },
  ];
</script>

<div class="toolbar" role="toolbar" aria-label="预览控制">
  <span class="tag">预览</span>
  <button type="button" aria-pressed={account.status === "signed-in"} disabled={account.busy}
    onclick={() => (account.status === "signed-in" ? account.disconnect() : account.connect())}>
    {account.status === "signed-in" ? "已登录" : "未登录"}
  </button>
  {#each themes as option (option.id)}
    <button type="button" aria-pressed={theme.preference === option.id} onclick={() => theme.set(option.id)}>{option.label}</button>
  {/each}
</div>

<style>
  .toolbar {
    position: fixed; left: 50%; top: 74px; transform: translateX(-50%); z-index: 50;
    display: flex; align-items: center; gap: 2px; padding: 3px;
    font-size: var(--text-xs); border-radius: var(--radius-pill);
    border: 1px dashed var(--ink-3); background: var(--bg-raised); opacity: .9;
  }
  .tag { padding: 0 8px; color: var(--ink-3); }
  button { border: 0; background: none; border-radius: var(--radius-pill); padding: 3px 9px; cursor: pointer; color: var(--ink-2); }
  button[aria-pressed="true"] { background: var(--ink); color: var(--bg); }
</style>
