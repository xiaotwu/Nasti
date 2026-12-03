<script lang="ts">
  import { icons, type IconName } from "./icons";

  let { name, size = "var(--icon)" }: { name: IconName; size?: string } = $props();
  const icon = $derived(icons[name]);
</script>

<svg viewBox="0 0 24 24" style:width={size} style:height={size} aria-hidden="true"
  fill={"fill" in icon ? "currentColor" : "none"}
  stroke={"fill" in icon ? "none" : "currentColor"}
  stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round">
  <path d={icon.d} />
</svg>

<style>
  svg { display: block; flex: none; }
</style>
