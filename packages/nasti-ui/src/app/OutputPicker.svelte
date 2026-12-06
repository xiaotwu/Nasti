<script lang="ts">
  // Output device menu (design §17): opens upward 8 px above the player. "Follow system" keeps
  // macOS's choice; picking a device routes only Nasti there.
  import { onMount, tick } from "svelte";
  import { fly } from "svelte/transition";
  import Icon from "../components/Icon.svelte";
  import type { PlaybackOutputs } from "../ipc/backend";
  import { t } from "../i18n";
  import { backend } from "../state/backend";

  let { onclose }: { onclose: () => void } = $props();
  let outputs = $state<PlaybackOutputs | null>(null);
  let error = $state(false);
  let menu = $state<HTMLElement>();

  onMount(async () => {
    try { outputs = await backend().playback.outputs(); }
    catch { error = true; }
    await tick();
    menu?.querySelector<HTMLElement>("[aria-checked='true']")?.focus();
  });

  async function choose(id: string | null) {
    try {
      outputs = await backend().playback.setOutput(id);
      // Decision D17: the choice is used again at the next launch (if that device is connected).
      if (id) localStorage.setItem("nasti.output", id);
      else localStorage.removeItem("nasti.output");
      onclose();
    }
    catch { error = true; }
  }

  function keydown(event: KeyboardEvent) {
    const items = [...(menu?.querySelectorAll<HTMLElement>("[role='menuitemradio']") ?? [])];
    const at = items.indexOf(document.activeElement as HTMLElement);
    if (event.key === "Escape") { event.stopPropagation(); onclose(); }
    else if (event.key === "ArrowDown" || event.key === "ArrowUp") {
      event.preventDefault();
      items[(at + (event.key === "ArrowDown" ? 1 : -1) + items.length) % items.length]?.focus();
    }
  }

  const defaultName = $derived(outputs?.devices.find(d => d.id === outputs?.defaultDeviceId)?.name);
</script>

<!-- svelte-ignore a11y_interactive_supports_focus -->
<div class="menu" role="menu" tabindex="-1" aria-label={t("播放设备", "Output device")} bind:this={menu} onkeydown={keydown}
  transition:fly={{ y: 6, duration: 120 }}>
  {#if error}
    <p class="note">{t("无法读取播放设备。", "Could not read output devices.")}</p>
  {:else if !outputs}
    <p class="note">{t("正在读取…", "Loading…")}</p>
  {:else if !outputs.supported}
    <p class="note">{t("此平台由系统选择播放设备。", "This platform chooses the output device.")}</p>
  {:else}
    <button type="button" role="menuitemradio" aria-checked={outputs.selectedDeviceId === null} onclick={() => choose(null)}>
      <span class="check"><Icon name="output" size="14px" /></span>
      <span class="name">{t("跟随系统", "Follow system")}{#if defaultName}<small>{defaultName}</small>{/if}</span>
    </button>
    <hr />
    {#each outputs.devices as device (device.id)}
      <button type="button" role="menuitemradio" aria-checked={outputs.selectedDeviceId === device.id} onclick={() => choose(device.id)}>
        <span class="check"></span>
        <span class="name">{device.name}</span>
      </button>
    {/each}
  {/if}
</div>

<style>
  .menu {
    position: absolute; right: 0; bottom: calc(100% + 8px + var(--capsule-pad)); z-index: 40;
    min-width: 230px; padding: 6px; border-radius: var(--radius-md);
    background: var(--glass-strong); border: 1px solid var(--glass-line); box-shadow: var(--glass-shadow);
    backdrop-filter: blur(var(--blur)) saturate(var(--saturate));
    -webkit-backdrop-filter: blur(var(--blur)) saturate(var(--saturate));
  }
  button {
    display: flex; align-items: center; gap: 8px; width: 100%; padding: 7px 10px 7px 6px;
    border: 0; border-radius: var(--radius-sm); background: none; text-align: left; cursor: pointer;
  }
  button:hover, button:focus-visible { background: var(--hover); outline: none; }
  button[aria-checked="true"] { background: var(--selected-soft); color: var(--selected); }
  .check { width: 16px; display: grid; place-items: center; color: var(--ink-3); }
  button[aria-checked="true"] .check { color: var(--selected); }
  .name { display: grid; }
  small { font-size: var(--text-xs); color: var(--ink-3); }
  hr { border: 0; border-top: 1px solid var(--line); margin: 4px 6px; }
  .note { margin: 8px 10px; color: var(--ink-3); font-size: var(--text-sm); }
</style>
