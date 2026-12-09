<script lang="ts" generics="T extends string">
  // A few-way choice (design §7): the chosen segment is filled warm gold. `dense` fits more.
  let { options, value, label, onchange, dense = false }: {
    options: { id: T; label: string }[];
    value: T;
    label: string;
    onchange: (value: T) => void;
    /** Many options: narrower segments that wrap onto a second line when space runs out. */
    dense?: boolean;
  } = $props();

  function key(event: KeyboardEvent) {
    const at = options.findIndex(option => option.id === value);
    const step = event.key === "ArrowRight" ? 1 : event.key === "ArrowLeft" ? -1 : 0;
    if (!step) return;
    event.preventDefault();
    const next = options[(at + step + options.length) % options.length];
    onchange(next.id);
    (event.currentTarget as HTMLElement).querySelector<HTMLElement>(`[data-id="${next.id}"]`)?.focus();
  }
</script>

<div class="segmented" class:dense role="radiogroup" aria-label={label} tabindex="-1" onkeydown={key}>
  {#each options as option (option.id)}
    <button type="button" role="radio" data-id={option.id} aria-checked={option.id === value}
      tabindex={option.id === value ? 0 : -1} onclick={() => onchange(option.id)}>{option.label}</button>
  {/each}
</div>

<style>
  .segmented {
    display: inline-flex; padding: 3px; gap: 2px; border-radius: var(--radius-md);
    background: var(--hover); border: 1px solid var(--line);
  }
  button {
    min-width: 88px; padding: 6px 16px; border: 0; border-radius: calc(var(--radius-md) - 3px);
    background: transparent; color: var(--ink-2); cursor: pointer; font-size: var(--text-md); white-space: nowrap;
    transition: background var(--dur-fast) var(--ease), color var(--dur-fast) var(--ease);
  }
  button:hover { color: var(--ink); }
  .dense { flex-wrap: wrap; }
  .dense button { min-width: 0; padding: 6px 12px; }
  button[aria-checked="true"] { background: var(--selected); color: var(--primary-ink); font-weight: 600; }
  :global([data-theme="dark"]) button[aria-checked="true"] { color: #1b1a19; }
  button:focus-visible { outline: none; box-shadow: inset 0 0 0 1.5px var(--focus); }
</style>
