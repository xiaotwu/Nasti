<script lang="ts">
  // Range slider on a native <input type="range">: arrow keys step, Home/End reach the ends,
  // and assistive tech reads it as a slider. While dragging, the shown value follows the
  // pointer and `commit` fires on release, so a polling playback clock can't fight the thumb.
  let {
    value, label, tone = "ink", step = 0.01, valueText, oncommit, oninput, onkeydown, disabled = false,
  }: {
    value: number;
    label: string;
    /** `playing` = emerald, for playback progress only (design §2). */
    tone?: "ink" | "playing";
    step?: number;
    valueText?: string;
    oncommit?: (value: number) => void;
    oninput?: (value: number) => void;
    onkeydown?: (event: KeyboardEvent) => void;
    disabled?: boolean;
  } = $props();

  let dragging = $state<number | null>(null);
  const shown = $derived(dragging ?? value);

  function input(event: Event & { currentTarget: HTMLInputElement }) {
    dragging = Number(event.currentTarget.value);
    oninput?.(dragging);
  }
  function change(event: Event & { currentTarget: HTMLInputElement }) {
    const next = Number(event.currentTarget.value);
    dragging = null;
    oncommit?.(next);
  }
</script>

<input type="range" min="0" max="1" {step} value={shown} {disabled}
  class="slider {tone}" style:--fill="{shown * 100}%"
  aria-label={label} aria-valuetext={valueText}
  oninput={input} onchange={change} {onkeydown}
  onblur={() => (dragging = null)} />

<style>
  .slider {
    --thumb: 12px;
    --rail: var(--progress-height);
    appearance: none; -webkit-appearance: none;
    width: 100%; height: 16px; margin: 0; background: none; cursor: grab;
  }
  .slider:active { cursor: grabbing; }
  .slider:disabled { cursor: default; opacity: .4; }
  .slider::-webkit-slider-runnable-track {
    height: var(--rail); border-radius: var(--rail);
    background: linear-gradient(90deg, var(--rail-fill) var(--fill), var(--track) var(--fill));
  }
  .slider::-webkit-slider-thumb {
    -webkit-appearance: none; appearance: none;
    width: var(--thumb); height: var(--thumb); border-radius: 50%;
    margin-top: calc((var(--rail) - var(--thumb)) / 2);
    background: var(--rail-fill); border: 0;
    transform: scale(0); transition: transform var(--dur-fast) var(--ease);
  }
  .slider:hover::-webkit-slider-thumb,
  .slider:active::-webkit-slider-thumb,
  .slider:focus-visible::-webkit-slider-thumb { transform: scale(1); }
  .slider:focus-visible { outline: none; }
  .slider:focus-visible::-webkit-slider-runnable-track { box-shadow: 0 0 0 3px var(--hover); }
  .ink { --rail-fill: var(--track-fill); }
  .playing { --rail-fill: var(--playing); }
</style>
