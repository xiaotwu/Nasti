<script lang="ts">
  let { checked, label, onchange, disabled = false }:
    { checked: boolean; label: string; onchange: (checked: boolean) => void; disabled?: boolean } = $props();
</script>

<button type="button" role="switch" aria-checked={checked} aria-label={label} {disabled}
  class="switch" class:on={checked} onclick={() => onchange(!checked)}>
  <span class="knob"></span>
</button>

<style>
  .switch {
    position: relative; width: 42px; height: 24px; flex: none; padding: 0; cursor: pointer;
    border-radius: 12px; border: 1px solid var(--line); background: var(--track);
    transition: background var(--dur-fast) var(--ease);
  }
  .switch.on { background: var(--selected); border-color: transparent; }
  .switch:disabled { opacity: .45; cursor: default; }
  .knob {
    position: absolute; top: 2px; left: 2px; width: 18px; height: 18px; border-radius: 50%;
    background: #fff; box-shadow: 0 1px 3px rgb(0 0 0 / .25); transition: transform var(--dur-fast) var(--ease);
  }
  .on .knob { transform: translateX(18px); }
  .switch:focus-visible { outline: 2px solid var(--focus); outline-offset: 2px; }
</style>
