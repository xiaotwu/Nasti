<script lang="ts">
  // Square cover art. Prefers borderless, high-resolution sources and crops whatever does not
  // fit (see nasti-scene cover-art.ts): small covers (lists, player) use YouTube's 16:9 320 px
  // shape; large ones try 1280 px, then fall back to the 4:3 shape with its black bands cropped.
  import { coverCandidates, isLetterboxed, isPlaceholder } from "@nasti/nasti-scene";

  let { src, size = "var(--cover-sm)", radius = "var(--radius-sm)" }:
    { src: string; size?: string; radius?: string } = $props();

  // Anything up to 96 px is a list or player thumbnail.
  const scale = $derived(/^\d+px$/.test(size) && parseInt(size) <= 96 ? "small" : "large");
  const candidates = $derived(coverCandidates(src, scale));
  let attempt = $state(0);
  let letterbox = $state(false);
  // A new track starts again from the best candidate.
  $effect(() => { void candidates; attempt = 0; letterbox = false; });
  const current = $derived(candidates[attempt] ?? "");

  function loaded(event: Event) {
    const image = event.currentTarget as HTMLImageElement;
    if (isPlaceholder(image) && attempt < candidates.length - 1) { attempt += 1; return; }
    letterbox = isLetterboxed(current, image);
  }
  function failed() {
    if (attempt < candidates.length - 1) attempt += 1;
  }
</script>

<span class="cover" style:width={size} style:height={size} style:border-radius={radius}>
  {#if current}
    <img src={current} alt="" draggable="false" loading="lazy" decoding="async" class:letterbox
      onload={loaded} onerror={failed} />
  {/if}
</span>

<style>
  .cover { display: block; flex: none; overflow: hidden; background: var(--hover); }
  img { display: block; width: 100%; height: 100%; object-fit: cover; }
  /* A 4:3 YouTube thumbnail of a 16:9 video: enlarge so the black bands fall outside the frame. */
  img.letterbox { transform: scale(1.3334); }
</style>
