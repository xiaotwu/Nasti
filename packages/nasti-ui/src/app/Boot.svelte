<script lang="ts">
  // Startup animation, "prism reveal" (design §8), ported unchanged from the approved earlier interface (prism-glass-ui):
  //   0–0.4 s   a slash opens from its midpoint into the diamond
  //   0.4–1.4 s frosted to clear, with a slight parallax of Nasti and the view behind
  //   1.4–2.0 s the window folds back along the slash and the home page shows through.
  // One 1182 × 1330 atlas holds both themes (light on top). The composition is centred at 93%.
  // The first frame waits on the theme colour until the art decodes (at most 650 ms).
  import { onMount } from "svelte";
  import IconButton from "../components/IconButton.svelte";
  import { t } from "../i18n";
  import { boot } from "../state/boot.svelte";
  import { settings } from "../state/settings.svelte";
  import { theme } from "../theme/theme.svelte";

  const art = "/foundry-art/desktop/boot-prism-reveal.png";
  const reduced = settings.reducedMotion;
  let running = $state(false);
  let root = $state<HTMLElement>();
  let artwork = $state<HTMLImageElement>();

  onMount(() => {
    let timer = 0;
    const begin = () => {
      if (running) return;
      clearTimeout(timer);
      running = true;
      // Safety net: end even if animationend never arrives (hidden window, throttled timers).
      timer = window.setTimeout(() => boot.end(), reduced ? 250 : 3000);
    };
    root?.querySelector("button")?.focus({ preventScroll: true });
    if (reduced || !artwork) begin();
    else {
      timer = window.setTimeout(begin, 650);
      void artwork.decode().then(begin, begin);
    }
    return () => clearTimeout(timer);
  });

  // Esc skips (design §8). Captured first so no page underneath also reacts to it.
  function key(event: KeyboardEvent) {
    if (event.key !== "Escape") return;
    event.preventDefault();
    event.stopImmediatePropagation();
    boot.end();
  }
</script>

<svelte:window onkeydowncapture={key} />

<section class="boot" class:light={theme.resolved === "light"} class:reduced class:running bind:this={root}
  aria-label={t("开机动画", "Startup animation")}>
  <div class="backdrop" onanimationend={() => { if (running) boot.end(); }}></div>
  {#if !reduced}
    <div class="composition" aria-hidden="true">
      <div class="aperture">
        <div class="moving"><img class="artwork" bind:this={artwork} src={art} alt="" fetchpriority="high" draggable="false" /></div>
      </div>
      <svg class="frame" viewBox="0 0 1182 665" fill="none">
        <path class="edge" d="M720 5.5 1047 332.5 720 659.5 393 332.5Z" />
        <path class="slashes" d="M932 158 990 100M450 547 506 491" />
      </svg>
      <div class="hand"><img class="artwork" src={art} alt="" draggable="false" /></div>
      <div class="wordmark"><img class="artwork" src={art} alt="" draggable="false" /></div>
      <span class="trace"></span>
    </div>
  {/if}
  <span class="skip">
    <IconButton icon="next" label={t("跳过开机动画（Esc）", "Skip startup animation (Esc)")} onclick={() => boot.end()} />
  </span>
</section>

<style>
  /* Colours (--boot-*) come from the tokens; the atlas holds light on top, dark below. */
  .boot {
    --boot-atlas-top: -100%; --boot-duration: 2000ms;
    position: absolute; inset: 0; z-index: 100; color: var(--boot-ink); overflow: hidden;
  }
  .boot.light { --boot-atlas-top: 0%; }
  .backdrop { position: absolute; inset: 0; background: var(--boot-bg); animation: boot-backdrop var(--boot-duration) linear both; }
  .composition {
    position: absolute; top: 50%; left: 50%;
    /* Keep the image in proportion and retain the wordmark and prism at shorter widths. */
    width: min(calc(100vh * 1182 / 665), 110vw); aspect-ratio: 1182 / 665;
    transform: translate(-50%, -50%) scale(.93); overflow: hidden;
  }
  @media (max-aspect-ratio: 1617 / 1000) {
    .composition {
      /* Blend the atlas edge into the backdrop when the window is taller. */
      -webkit-mask-image: linear-gradient(transparent, black 2px, black calc(100% - 2px), transparent);
      mask-image: linear-gradient(transparent, black 2px, black calc(100% - 2px), transparent);
    }
  }
  .artwork { position: absolute; top: var(--boot-atlas-top); left: 0; display: block; width: 100%; height: 200%; max-width: none; }
  .aperture, .hand, .wordmark { position: absolute; inset: 0; }
  .aperture {
    /* The aperture and outline share a 654 × 654 px diamond in the 1182 × 665 reference. */
    --prism-outline: polygon(60.914% .827%, 88.579% 50%, 60.914% 99.173%, 33.249% 50%);
    --prism-slice: polygon(76.565% 21.805%, 76.734% 22.105%, 45.262% 78.045%, 45.093% 77.744%);
    --prism-center: polygon(61% 49.7%, 61.2% 49.9%, 61% 50.2%, 60.8% 49.9%);
    animation: boot-aperture var(--boot-duration) cubic-bezier(.35,.1,.28,1) both;
  }
  .moving { position: absolute; inset: 0; overflow: hidden; animation: boot-depth var(--boot-duration) ease-out both; }
  .wordmark { clip-path: inset(44% 74% 46.5% 7%); animation: boot-wordmark var(--boot-duration) ease-in-out both; }
  .wordmark::after {
    /* The Rhine Lab mark over the final I of the atlas wordmark; masks out the caption below. */
    content: ""; position: absolute; top: 44.81%; left: 23.52%; width: 1.95%; aspect-ratio: 255 / 118;
    background: var(--boot-ink);
    -webkit-mask: url("/foundry-art/desktop/rhine-lab-mark-white.png") center top / 100% auto no-repeat;
    mask: url("/foundry-art/desktop/rhine-lab-mark-white.png") center top / 100% auto no-repeat;
  }
  .frame { position: absolute; inset: 0; width: 100%; height: 100%; animation: boot-frame var(--boot-duration) ease-in-out both; }
  .edge { stroke: var(--boot-edge); stroke-width: 1.4; opacity: .8; }
  .slashes { stroke: var(--boot-ink); opacity: .72; }
  .hand {
    /* Only the source hand and pen cross the left edge of the aperture. */
    clip-path: polygon(
      19.29% 26.02%, 20.64% 24.96%, 23.10% 24.81%, 27.07% 25.56%, 26.31% 23.76%, 26.48% 22.26%,
      27.16% 21.95%, 29.19% 23.76%, 30.63% 25.11%, 31.64% 25.71%, 32.49% 26.77%, 32.49% 29.32%,
      32.99% 30.83%, 33.93% 33.53%, 34.94% 34.89%, 35.62% 36.69%, 39.51% 41.50%, 41.79% 44.96%,
      42.55% 56.69%, 40.52% 56.09%, 37.74% 50.53%, 35.68% 46.62%, 33.57% 42.41%, 32.32% 40.45%,
      30.71% 38.80%, 29.36% 37.44%, 27.33% 36.24%, 25.38% 35.79%, 24.28% 33.83%, 24.20% 31.43%,
      23.10% 30.08%, 22.93% 28.87%, 22.08% 27.82%, 20.05% 27.22%);
    animation: boot-hand var(--boot-duration) ease-in-out both;
  }
  .trace {
    position: absolute; top: 50%; left: 60.914%; width: 48%; height: 1px; background: var(--boot-ink);
    animation: boot-trace var(--boot-duration) ease-in-out both;
  }
  .skip { position: absolute; z-index: 2; right: var(--shell-pad); bottom: 19px; }
  .skip :global(.icon-button) { color: var(--boot-ink); }

  /* Held on the first frame until the art has decoded. */
  .boot:not(.running) * { animation-play-state: paused; }
  /* Reduced motion (design §8): no composition, a 120 ms fade from the theme colour. */
  .reduced .backdrop { animation: boot-fade 120ms linear both; }

  @keyframes boot-backdrop { 0%, 70% { opacity: 1; } 100% { opacity: 0; } }
  @keyframes boot-aperture {
    0% { clip-path: var(--prism-center); opacity: 0; }
    12% { clip-path: var(--prism-slice); opacity: .65; }
    20%, 70% { clip-path: var(--prism-outline); opacity: 1; }
    94% { clip-path: var(--prism-slice); opacity: .48; }
    100% { clip-path: var(--prism-center); opacity: 0; }
  }
  @keyframes boot-depth {
    0%, 20% { filter: blur(12px); transform: translate(-.65%, .55%) scale(1.025); }
    67%, 100% { filter: none; transform: none; }
  }
  @keyframes boot-wordmark { 0%, 17% { opacity: 0; } 38%, 70% { opacity: 1; } 88%, 100% { opacity: 0; } }
  @keyframes boot-frame { 0%, 17% { opacity: 0; } 30%, 70% { opacity: 1; } 81%, 100% { opacity: 0; } }
  @keyframes boot-hand { 0%, 35% { opacity: 0; } 62%, 70% { opacity: 1; } 82%, 100% { opacity: 0; } }
  @keyframes boot-trace {
    0% { opacity: 0; transform: translate(-50%, -50%) rotate(-45deg) scaleX(.015); }
    12% { opacity: .62; transform: translate(-50%, -50%) rotate(-45deg) scaleX(1); }
    20%, 82% { opacity: 0; transform: translate(-50%, -50%) rotate(-45deg) scaleX(1); }
    92% { opacity: .5; transform: translate(-50%, -50%) rotate(-45deg) scaleX(.75); }
    100% { opacity: 0; transform: translate(-50%, -50%) rotate(-45deg) scaleX(.015); }
  }
  @keyframes boot-fade { to { opacity: 0; } }
</style>
