<script lang="ts">
  // Decision D4 · layout B: wordmark left, global capsule centred, page context top-right.
  import Capsule from "../components/Capsule.svelte";
  import IconButton from "../components/IconButton.svelte";
  import { t } from "../i18n";
  import { ui, type DetailTab } from "../state/ui.svelte";
  import { updates } from "../state/updates.svelte";
  import { back } from "./actions";
  import AccountMenu from "./AccountMenu.svelte";
  import Wordmark from "./Wordmark.svelte";

  const tabs: { id: DetailTab; icon: "list" | "lyrics" | "video"; label: string }[] = [
    { id: "list", icon: "list", label: t("列表", "Track list") },
    { id: "lyrics", icon: "lyrics", label: t("歌词", "Lyrics") },
    { id: "video", icon: "video", label: t("视频", "Video") },
  ];
</script>

<!-- Windows: the bar's empty space moves the frameless window (double-click maximises). -->
<header class="top-bar" data-tauri-drag-region>
  <div class="brand"><Wordmark variant={ui.wordmark} /></div>

  <div class="centre">
    <Capsule label={t("全局", "Global")}>
      {#if ui.route !== "home"}
        <IconButton icon="back" label={t("返回档案阵列", "Back to archive")} onclick={back} />
        <span class="divider" aria-hidden="true"></span>
      {/if}
      <IconButton icon="search" label={t("搜索", "Search")}
        tone={ui.panel === "search" ? "selected" : "default"} pressed={ui.panel === "search"}
        onclick={() => ui.toggle("search")} />
      <IconButton icon="overview" label={t("曲库总览", "Library overview")}
        tone={ui.route === "overview" ? "selected" : "default"} pressed={ui.route === "overview"}
        onclick={() => ui.go(ui.route === "overview" ? "home" : "overview")} />
      <span class="badged">
        <IconButton icon="settings" label={updates.badge ? t("设置（有可用更新）", "Settings (update available)") : t("设置", "Settings")}
          tone={ui.route === "settings" ? "selected" : "default"} pressed={ui.route === "settings"}
          onclick={() => ui.go(ui.route === "settings" ? "home" : "settings")} />
        {#if updates.badge}<span class="dot" aria-hidden="true"></span>{/if}
      </span>
    </Capsule>
  </div>

  <div class="context">
    {#if ui.route === "detail"}
      <Capsule label={t("详情视图", "Detail view")}>
        {#each tabs as tab (tab.id)}
          <IconButton icon={tab.icon} label={tab.label}
            tone={ui.detailTab === tab.id ? "selected" : "default"} pressed={ui.detailTab === tab.id}
            onclick={() => (ui.detailTab = tab.id)} />
        {/each}
      </Capsule>
    {:else}
      <AccountMenu />
    {/if}
  </div>
</header>

<style>
  .top-bar {
    position: absolute; inset: 0 0 auto 0; z-index: 20;
    display: grid; grid-template-columns: 1fr auto 1fr; align-items: center;
    padding: 18px var(--shell-pad) 0;
    pointer-events: none;
  }
  .top-bar > * { pointer-events: auto; }
  .brand { justify-self: start; }
  /* Native window: start the wordmark after the macOS window buttons (at x 18–70, y 22). */
  :global(:root[data-titlebar="overlay"]) .brand { padding-left: 58px; }
  /* Windows: the bar is the title bar (it takes the pointer so it can be dragged), and the
     page context ends before the caption buttons (3 × 46 px). */
  :global(:root[data-titlebar="caption"]) .top-bar { pointer-events: auto; padding-right: calc(var(--shell-pad) + 138px); }
  .centre { justify-self: center; }
  .context { justify-self: end; }
  .divider { width: 1px; height: 18px; margin: 0 4px; background: var(--line); }
  /* Decision D16: a newer version waits in Settings → About (the same warm-gold dot as the account). */
  .badged { position: relative; display: inline-grid; }
  .dot {
    position: absolute; right: 5px; top: 5px; width: 7px; height: 7px; border-radius: 50%;
    background: var(--selected); box-shadow: 0 0 0 2px var(--bg-raised); pointer-events: none;
  }
</style>
