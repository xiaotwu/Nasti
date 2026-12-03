<script lang="ts">
  import type { HTMLButtonAttributes } from "svelte/elements";
  import Icon from "./Icon.svelte";
  import type { IconName } from "./icons";

  let {
    icon, label, pressed, tone = "default", size = "var(--icon-button)", iconSize, ...rest
  }: {
    icon: IconName;
    label: string;
    pressed?: boolean;
    /** `selected` = warm gold (design §2). `muted` = low-emphasis toggle that is off. */
    tone?: "default" | "selected" | "muted" | "primary";
    size?: string;
    iconSize?: string;
  } & HTMLButtonAttributes = $props();
</script>

<button type="button" class="icon-button {tone}" aria-label={label} title={label}
  aria-pressed={pressed} style:--size={size} {...rest}>
  <Icon name={icon} size={iconSize} />
</button>

<style>
  .icon-button {
    width: var(--size); height: var(--size);
    display: grid; place-items: center;
    border: 0; padding: 0; border-radius: var(--radius-pill);
    background: transparent; color: var(--ink);
    cursor: pointer;
    transition: background var(--dur-fast) var(--ease), color var(--dur-fast) var(--ease);
  }
  .icon-button:hover:not(:disabled) { background: var(--hover); }
  .icon-button:active:not(:disabled) { background: var(--press); }
  .icon-button:disabled { opacity: .35; cursor: default; }
  .muted { color: var(--ink-3); }
  .selected, .selected:hover:not(:disabled) { background: var(--selected-soft); color: var(--selected); }
  .primary { background: var(--primary); color: var(--primary-ink); }
  .primary:hover:not(:disabled) { background: var(--primary); opacity: .88; }
  /* Focus shows as an inner fill so capsules keep a clean outline (design §17). */
  .icon-button:focus-visible { outline: none; box-shadow: inset 0 0 0 1.5px var(--focus); }
</style>
