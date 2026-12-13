<script lang="ts">
  // Windows: the window has no system frame (it matches the macOS overlay title bar), so the
  // interface draws the caption buttons in the top-right corner, sized and coloured like Windows 11's.
  import { onDestroy, onMount } from "svelte";
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import { t } from "../i18n";

  const appWindow = getCurrentWindow();
  let maximized = $state(false);
  let unlisten: (() => void) | undefined;

  const refresh = async () => { maximized = await appWindow.isMaximized().catch(() => maximized); };
  onMount(async () => {
    await refresh();
    unlisten = await appWindow.onResized(() => void refresh());
  });
  onDestroy(() => unlisten?.());
</script>

<div class="controls" role="group" aria-label={t("窗口", "Window")}>
  <button type="button" aria-label={t("最小化", "Minimize")} title={t("最小化", "Minimize")}
    onclick={() => void appWindow.minimize()}>&#xE921;</button>
  <button type="button" aria-label={maximized ? t("还原", "Restore") : t("最大化", "Maximize")}
    title={maximized ? t("还原", "Restore") : t("最大化", "Maximize")}
    onclick={() => void appWindow.toggleMaximize()}>{maximized ? "" : ""}</button>
  <button type="button" class="close" aria-label={t("关闭", "Close")} title={t("关闭", "Close")}
    onclick={() => void appWindow.close()}>&#xE8BB;</button>
</div>

<style>
  .controls {
    position: fixed; top: 0; right: 0; z-index: 1000;
    display: flex; height: 32px;
  }
  button {
    width: 46px; height: 32px; padding: 0; border: 0; border-radius: 0;
    display: grid; place-items: center;
    background: transparent; color: var(--ink);
    font: 10px / 1 "Segoe Fluent Icons", "Segoe MDL2 Assets", sans-serif;
    cursor: default;
    transition: background-color var(--dur-fast) var(--ease);
  }
  button:hover { background: color-mix(in srgb, var(--ink) 9%, transparent); }
  button:active { background: color-mix(in srgb, var(--ink) 5%, transparent); }
  button.close:hover { background: #c42b1c; color: #fff; }
  button.close:active { background: #c84031; color: #fff; }
  button:focus-visible { outline-offset: -2px; }
</style>
