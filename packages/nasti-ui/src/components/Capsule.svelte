<script lang="ts">
  import type { Snippet } from "svelte";

  let { children, label, round = false, class: className = "" }:
    { children: Snippet; label?: string; round?: boolean; class?: string } = $props();
</script>

<div class="capsule {className}" class:round role={label ? "group" : undefined} aria-label={label}>
  {@render children()}
</div>

<style>
  .capsule {
    display: flex; align-items: center; gap: 2px;
    padding: var(--capsule-pad);
    border-radius: var(--radius-pill);
    background: var(--glass);
    border: 1px solid var(--glass-line);
    box-shadow: var(--glass-shadow);
    backdrop-filter: blur(var(--blur)) saturate(var(--saturate));
    -webkit-backdrop-filter: blur(var(--blur)) saturate(var(--saturate));
  }
  .round { padding: var(--capsule-pad); }
</style>
