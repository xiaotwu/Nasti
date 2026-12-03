<script lang="ts">
  // Top-left wordmark (gap list B1). Text is live type in theme ink so it reads on both themes;
  // the old lockup baked pale letters into the image and vanished on light backgrounds.
  import { theme } from "../theme/theme.svelte";

  export type WordmarkVariant = "portrait" | "mark" | "text";
  let { variant = "portrait" }: { variant?: WordmarkVariant } = $props();
</script>

<div class="wordmark v-{variant}" role="img" aria-label="Nasti">
  {#if variant === "portrait"}
    <span class="portrait"><img src="/foundry-art/desktop/header-lockup-transparent.webp" alt="" draggable="false" /></span>
  {:else if variant === "mark"}
    <img class="mark" alt="" draggable="false"
      src={theme.resolved === "dark" ? "/foundry-art/desktop/rhine-lab-mark-white.png" : "/foundry-art/desktop/rhine-lab-mark-black.png"} />
  {/if}
  <span class="name">NASTI</span>
  {#if variant !== "mark"}
    <!-- Rhine Lab mark as a superscript on the final I (design §9); the caption under the rings is cropped. -->
    <span class="rhine" aria-hidden="true">
      <img alt="" draggable="false"
        src={theme.resolved === "dark" ? "/foundry-art/desktop/rhine-lab-mark-white.png" : "/foundry-art/desktop/rhine-lab-mark-black.png"} />
    </span>
  {/if}
</div>

<style>
  .wordmark { display: flex; align-items: center; color: var(--ink); height: 52px; }
  .name { font-weight: 300; letter-spacing: .42em; font-size: 19px; line-height: 1; margin-right: -.42em; }
  /* 255×145 source: the rings fill the top ~74%; show only that band, about 22 px wide. */
  .rhine { align-self: flex-start; margin: 11px 0 0 7px; width: 22px; height: 9.5px; overflow: hidden; opacity: .78; }
  .rhine img { display: block; width: 22px; height: auto; }

  /* Portrait: crop the character from the approved lockup; the baked pale letters stay hidden. */
  .portrait { display: block; height: 52px; width: 42px; overflow: hidden; margin-right: 16px; }
  .portrait img { height: 52px; width: auto; display: block; margin-left: -4px; }

  /* Crop the "RHINE·LAB" caption under the rings; the name beside it carries the text. */
  .mark { height: 26px; width: auto; margin-right: 12px; clip-path: inset(0 0 24% 0); margin-bottom: -6px; }
  .mark ~ .name { font-weight: 700; letter-spacing: .3em; margin-right: -.3em; font-size: 18px; }

  .v-text .name { font-size: 22px; }
</style>
