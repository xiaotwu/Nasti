<script lang="ts">
  import { onMount } from "svelte";
  import { connectBackend } from "../ipc";
  import { t } from "../i18n";
  import { account } from "../state/account.svelte";
  import { setBackend } from "../state/backend";
  import { sound } from "../state/sound.svelte";
  import { library } from "../state/library.svelte";
  import { playlists } from "../state/playlists.svelte";
  import { playback } from "../state/playback.svelte";
  import { restoreSession, watchSession } from "../state/session.svelte";
  import { tools } from "../state/tools.svelte";
  import { updates } from "../state/updates.svelte";
  import { ui } from "../state/ui.svelte";
  import { theme } from "../theme/theme.svelte";
  import Home from "../pages/home/Home.svelte";
  import HeroCard from "../pages/home/HeroCard.svelte";
  import Detail from "../pages/detail/Detail.svelte";
  import Overview from "../pages/overview/Overview.svelte";
  import Viewer from "../pages/viewer/Viewer.svelte";
  import TopBar from "./TopBar.svelte";
  import Player from "./Player.svelte";
  import PlaylistInfo from "./PlaylistInfo.svelte";
  import ArchiveNav from "./ArchiveNav.svelte";
  import Locator from "./Locator.svelte";
  import PreviewToolbar from "./PreviewToolbar.svelte";
  import WindowControls from "./WindowControls.svelte";
  import { isWindows } from "../state/platform";
  import SceneHost from "./SceneHost.svelte";
  import SearchPanel from "../pages/search/SearchPanel.svelte";
  import SettingsPage from "../pages/settings/Settings.svelte";
  import VaultDrawer from "../pages/vault/VaultDrawer.svelte";
  import VaultPage from "../pages/vault/VaultPage.svelte";
  import Notices from "./Notices.svelte";
  import PhonePairing from "./PhonePairing.svelte";
  import { phoneLink } from "../state/link.svelte";
  import Boot from "./Boot.svelte";
  import { boot } from "../state/boot.svelte";
  import { vault } from "../state/vault.svelte";
  import { settings } from "../state/settings.svelte";
  import { readShortcut, shortcutAction } from "../state/shortcut-bindings";
  import { stepArchive } from "../state/archive";
  import { locator } from "../state/locate.svelte";
  import { back, openDetail, playSelected } from "./actions";

  let ready = $state(false);
  let overviewOpened = $state(false);
  $effect(() => { if (ui.route === "overview") overviewOpened = true; });
  let preview = $state(false);
  let desktop = $state(false);
  let withScene = $state(true);

  onMount(async () => {
    const backend = await connectBackend();
    setBackend(backend);
    preview = backend.kind === "preview";
    desktop = backend.kind === "desktop";
    if (preview) {
      // Comparison pages embed the preview with fixed options: ?theme=light&wordmark=mark&chrome=0
      const params = new URLSearchParams(location.search);
      const themeParam = params.get("theme");
      if (themeParam === "light" || themeParam === "dark") theme.preview(themeParam);
      const wordmark = params.get("wordmark");
      if (wordmark === "portrait" || wordmark === "mark" || wordmark === "text") ui.wordmark = wordmark;
      if (params.get("chrome") === "0") preview = false;
      if (params.get("scene") === "0") withScene = false;
      if (params.get("boot") === "0") boot.end();
    }
    await account.refresh();
    void tools.check();
    updates.watch();
    void vault.refresh();
    // Decision D17: volume and output device from the last session, then the host's state.
    void playback.restoreVolume().then(() => playback.sync());
    void sound.apply(); // Decision D21: the sound effect from the last session.
    const output = localStorage.getItem("nasti.output");
    // A device that is not connected now falls back to following the system; the choice is kept.
    if (output) void backend.playback.setOutput(output).catch(() => {});
    watchSession();
    void backend.playback.onRemoteSkip(direction => void (direction === "next" ? playback.next() : playback.previous()));
    void phoneLink.restore(); // Decision D36
    ready = true;
  });

  // Library follows the account (D2): signed in → YouTube columns, signed out → none (D3).
  $effect(() => {
    if (!ready) return;
    // Signed in: show the saved snapshot at once, then sync with YouTube in the background.
    if (account.status === "signed-in") {
      void library.refresh().then(() => restoreSession()).then(() => playlists.sync({ quiet: true })).then(() => account.refresh());
    } else if (account.status === "signed-out") { library.columns = []; library.loaded = true; restoreSession(); }
  });

  const showSides = $derived(ui.route === "home" && account.status === "signed-in" && library.columns.length > 0);

  function typing(target: EventTarget | null): boolean {
    if (!(target instanceof Element)) return false;
    return Boolean(target.closest("input, textarea, select, [contenteditable='true'], [role='slider']"));
  }

  function shortcut(event: KeyboardEvent) {
    if (event.defaultPrevented) return;
    // Text fields and sliders keep their own keys — Space in the search box types a space.
    if (typing(event.target)) return;
    const plain = !event.metaKey && !event.ctrlKey && !event.altKey && !event.shiftKey;
    const home = ui.route === "home" && !ui.panel;

    // Fixed navigation keys (not customizable).
    if (plain) {
      switch (event.key) {
        case "ArrowLeft": if (home) { event.preventDefault(); stepArchive(0, -1); } return;
        case "ArrowRight": if (home) { event.preventDefault(); stepArchive(0, 1); } return;
        case "ArrowUp": if (home) { event.preventDefault(); stepArchive(-1, 0); } return;
        case "ArrowDown": if (home) { event.preventDefault(); stepArchive(1, 0); } return;
        case "Enter":
          if (home && event.target === document.body) { const selected = library.selected; void playSelected(); openDetail(selected); }
          return;
        case "Escape":
          // Design §12: Esc leaves the viewer straight back to the same cassette's detail.
          if (ui.panel) ui.panel = null;
          else if (ui.route === "viewer") ui.go("detail");
          else if (ui.route !== "home") back();
          return;
      }
    }

    // Everything else follows Settings → Shortcuts.
    const chord = readShortcut(event);
    const action = chord && shortcutAction(settings.shortcuts, chord);
    if (!action) return;
    event.preventDefault();
    switch (action) {
      case "play-toggle": void playback.toggle(); break;
      case "previous": void playback.previous(); break;
      case "next": void playback.next(); break;
      case "seek-backward": void playback.nudge(-5000); break;
      case "seek-forward": void playback.nudge(5000); break;
      case "volume-down": void playback.setVolume(playback.snapshot.volume - 0.1); break;
      case "volume-up": void playback.setVolume(playback.snapshot.volume + 0.1); break;
      case "mute": void playback.toggleMute(); break;
      case "search": ui.toggle("search"); break;
      case "overview": ui.go(ui.route === "overview" ? "home" : "overview"); break;
      case "settings": ui.go(ui.route === "settings" ? "home" : "settings"); break;
      case "locate": locator.go(); break;
    }
  }
</script>

<svelte:window onkeydown={shortcut} />

<div class="shell">
  <!-- Design §8: the boot screen covers everything; what is underneath stays inert until it ends. -->
  {#if boot.active}{#key boot.run}<Boot />{/key}{/if}
  <div class="stage" inert={boot.active}>
  {#if ready}
    <main>
      <!-- Design §8: on a cold start the 3D archive initialises after the opening ends. -->
      {#if withScene && boot.finished}<SceneHost />{/if}
      <!-- The detail page stays mounted under the viewer, so returning keeps its tab and the
           list or lyrics scroll position (design §12). The video tab steps out: its native
           surface would sit over the viewer. -->
      {#if ui.route === "detail" || (ui.route === "viewer" && ui.detailTab !== "video")}
        <div class="keep" class:away={ui.route === "viewer"}><Detail /></div>
      {/if}
      <!-- The overview stays mounted once opened, hidden when left: tearing down and rebuilding
           hundreds of rows on every visit stalled a frame. -->
      {#if overviewOpened}
        <div class="kept" class:gone={ui.route !== "overview"} inert={ui.route !== "overview"}><Overview /></div>
      {/if}
      {#if ui.route === "home"}<Home />{#if !ui.panel}<HeroCard />{/if}
      {:else if ui.route === "viewer"}<Viewer />
      {:else if ui.route === "vault"}<VaultPage />
      {:else if ui.route === "settings"}<SettingsPage />{/if}
    </main>

    <!-- Design §12: the viewer is a stage of its own, without the top bar or the player. -->
    {#if ui.route !== "viewer"}<TopBar />{/if}

    <footer class="bottom" class:with-sides={showSides} class:away={ui.route === "viewer"}>
      <div class="side left">{#if showSides}<PlaylistInfo />{/if}</div>
      <div class="centre"><Player /></div>
      <div class="side right">
        {#if showSides}<ArchiveNav />{#if ui.route === "home"}<div class="locate above"><Locator /></div>{/if}{/if}
      </div>
      <!-- The overview has no archive navigation: the cover sits in the player's row instead. -->
      {#if ui.route === "overview"}<div class="locate beside"><Locator /></div>{/if}
    </footer>

    {#if ui.panel === "search"}<SearchPanel />{/if}
    {#if ui.panel === "vault"}<VaultDrawer />{/if}
    <Notices />
    <PhonePairing />

    {#if preview}<PreviewToolbar />{/if}
    {#if desktop && isWindows}<WindowControls />{/if}
  {:else}
    <p class="loading">{t("正在连接…", "Connecting…")}</p>
  {/if}
  </div>
</div>

<style>
  .shell { position: relative; height: 100%; overflow: hidden; }
  .stage { position: absolute; inset: 0; }
  main { position: absolute; inset: 0; }
  .keep { position: absolute; inset: 0; pointer-events: none; }
  .kept { position: absolute; inset: 0; }
  /* Hidden pages skip style, layout and paint entirely. */
  .kept.gone { content-visibility: hidden; visibility: hidden; pointer-events: none; }
  .keep.away { visibility: hidden; }
  /* Playback carries on in the viewer: the player is hidden, not unmounted. */
  .bottom.away { visibility: hidden; }

  /* Design §3: playlist info and archive navigation flank the player at equal width and height,
     with the same gap; on narrow windows both move above the player. */
  .bottom {
    position: absolute; inset: auto 0 0 0; z-index: 10;
    display: grid; grid-template-columns: 1fr auto 1fr; align-items: center;
    column-gap: var(--space-6);
    padding: 0 var(--shell-pad) 22px;
    pointer-events: none;
  }
  .bottom > * { pointer-events: auto; min-width: 0; }
  .side { height: var(--player-height); display: flex; align-items: center; }
  .side.right { justify-content: flex-end; position: relative; }
  /* Decision D19: above the archive navigation on home; level with the player on the overview. */
  .locate { position: absolute; right: 0; }
  .locate.above { bottom: calc(100% + 12px); }
  .locate.beside { right: var(--shell-pad); bottom: calc(22px + (var(--player-height) - 42px) / 2); }
  .side.right :global(.nav) { width: 100%; max-width: 320px; }
  .centre { display: flex; justify-content: center; width: var(--player-width); }
  /* No playlist info / archive navigation beside it: one centred column, so a narrow window can
     never push the player off-centre (the three-column grid overflowed). */
  .bottom:not(.with-sides) { grid-template-columns: minmax(0, 1fr); }
  .bottom:not(.with-sides) .side { display: none; }
  .bottom:not(.with-sides) .centre { justify-self: center; width: min(var(--player-width), 100%); }

  @media (max-width: 1080px) {
    .bottom.with-sides {
      grid-template-columns: 1fr 1fr;
      grid-template-areas: "left right" "centre centre";
      row-gap: var(--space-3);
    }
    .with-sides .left { grid-area: left; }
    .with-sides .right { grid-area: right; }
    .with-sides .centre { grid-area: centre; justify-self: center; }
  }

  .loading { position: absolute; inset: 0; display: grid; place-items: center; color: var(--ink-3); margin: 0; }
</style>
