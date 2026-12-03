<script lang="ts" module>
  import type { IconName } from "./icons";
  export interface MenuItem {
    label: string;
    icon?: IconName;
    /** Destructive actions read in the danger colour. */
    danger?: boolean;
    disabled?: boolean;
    onselect: () => void;
  }
</script>

<script lang="ts">
  // A "⋯"-style menu: a trigger icon button and a small glass list beside it. Closes on choice,
  // outside click or Esc, and gives focus back to the trigger.
  import Icon from "./Icon.svelte";
  import IconButton from "./IconButton.svelte";

  let { icon = "more", label, items, placement = "below-end", size, open = $bindable(false) }: {
    icon?: IconName;
    label: string;
    items: MenuItem[];
    placement?: "below-end" | "below-start" | "above-start" | "above-end";
    size?: string;
    open?: boolean;
  } = $props();

  let root = $state<HTMLElement>();

  function outside(event: PointerEvent) {
    if (open && root && !root.contains(event.target as Node)) open = false;
  }

  function key(event: KeyboardEvent) {
    if (event.key === "Escape" && open) {
      event.stopPropagation();
      open = false;
      root?.querySelector<HTMLElement>(".trigger button")?.focus();
    }
  }

  function choose(item: MenuItem) {
    open = false;
    item.onselect();
  }

  $effect(() => {
    if (open) root?.querySelector<HTMLElement>(".menu button:not(:disabled)")?.focus();
  });
  // Listen for outside clicks only while open: a long list has one of these per row.
  $effect(() => {
    if (!open) return;
    window.addEventListener("pointerdown", outside);
    return () => window.removeEventListener("pointerdown", outside);
  });
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class="anchor" bind:this={root} onkeydown={key}>
  <span class="trigger">
    <IconButton {icon} {label} {size} aria-haspopup="menu" aria-expanded={open} onclick={() => (open = !open)} />
  </span>
  {#if open}
    <div class="menu {placement}" role="menu" aria-label={label}>
      {#each items as item (item.label)}
        <button type="button" role="menuitem" class:danger={item.danger} disabled={item.disabled} onclick={() => choose(item)}>
          {#if item.icon}<Icon name={item.icon} size="14px" />{/if}{item.label}
        </button>
      {/each}
    </div>
  {/if}
</div>

<style>
  .anchor { position: relative; display: inline-flex; }
  .menu {
    position: absolute; z-index: 40; min-width: 180px; padding: 6px; border-radius: var(--radius-md); display: grid;
    background: var(--glass-strong); border: 1px solid var(--glass-line); box-shadow: var(--glass-shadow);
    backdrop-filter: blur(var(--blur)) saturate(var(--saturate));
    -webkit-backdrop-filter: blur(var(--blur)) saturate(var(--saturate));
  }
  .below-end { top: calc(100% + 6px); right: 0; }
  .below-start { top: calc(100% + 6px); left: 0; }
  .above-start { bottom: calc(100% + 6px); left: 0; }
  .above-end { bottom: calc(100% + 6px); right: 0; }
  button {
    display: flex; align-items: center; gap: 10px; padding: 8px 10px; border: 0; border-radius: var(--radius-sm);
    background: none; text-align: left; cursor: pointer; white-space: nowrap; font-size: var(--text-md);
  }
  button:hover:not(:disabled), button:focus-visible { background: var(--hover); outline: none; }
  button:disabled { opacity: .4; cursor: default; }
  .danger { color: var(--danger); }
</style>
