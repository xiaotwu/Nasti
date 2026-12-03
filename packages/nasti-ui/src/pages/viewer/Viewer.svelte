<script lang="ts">
  // 360° cassette viewer (design §12, "central stage"): the detail cassette alone in the middle
  // (drawn by app/SceneHost), dragged to rotate and scrolled to zoom. Back to detail at the top
  // left with the title; the track name at the top right; assemble / disassemble in the middle
  // of the bottom and reset view at its right. Esc also returns (App shortcuts).
  import Segmented from "../../components/Segmented.svelte";
  import { t } from "../../i18n";
  import { activeScene } from "../../state/archive";
  import { ui } from "../../state/ui.svelte";
  import Icon from "../../components/Icon.svelte";

  const title = $derived(ui.detailTrack?.title ?? "");
</script>

<section class="viewer" aria-label={t("360° 档案拆解", "360° cassette inspection")}>
  <header>
    <button type="button" class="pill" onclick={() => ui.go("detail")}>
      <Icon name="back" size="14px" />{t("返回详情", "Back to detail")}
    </button>
    <h1>{t("档案拆解", "Cassette inspection")}</h1>
    <span class="track">{title}</span>
  </header>

  <footer>
    <span class="hint">{t("拖动旋转 · 滚动缩放", "Drag to rotate · Scroll to zoom")}</span>
    <div class="modes">
      <Segmented label={t("档案状态", "Cassette state")} value={ui.viewerExploded ? "open" : "closed"}
        options={[{ id: "closed", label: t("合拢", "Assemble") }, { id: "open", label: t("拆解", "Disassemble") }]}
        onchange={value => (ui.viewerExploded = value === "open")} />
    </div>
    <button type="button" class="pill" onclick={() => activeScene()?.resetView()}>{t("重置视角", "Reset view")}</button>
  </footer>
</section>

<style>
  /* The canvas underneath takes the drags and wheel; only the controls catch the pointer. */
  .viewer { position: absolute; inset: 0; pointer-events: none; }
  header, footer {
    position: absolute; left: var(--shell-pad); right: var(--shell-pad);
    display: grid; grid-template-columns: 1fr auto 1fr; align-items: center; gap: var(--space-4);
  }
  /* Below the macOS window buttons (the viewer has no top bar to sit under). */
  header { top: 60px; grid-template-columns: auto auto 1fr; }
  footer { bottom: 38px; }
  .pill {
    pointer-events: auto; justify-self: start; display: inline-flex; align-items: center; gap: 6px;
    padding: 9px 16px; border-radius: var(--radius-pill); cursor: pointer; font-size: var(--text-md);
    background: var(--glass-strong); border: 1px solid var(--glass-line); box-shadow: var(--glass-shadow);
    backdrop-filter: blur(var(--blur)) saturate(var(--saturate));
    -webkit-backdrop-filter: blur(var(--blur)) saturate(var(--saturate));
  }
  .pill:hover { background: var(--hover); }
  footer .pill { justify-self: end; }
  h1 { margin: 0 0 0 var(--space-3); font-size: var(--text-section); font-weight: 700; }
  .track { justify-self: end; color: var(--ink-2); font-size: var(--text-sm); min-width: 0; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .hint { color: var(--ink-3); font-size: var(--text-sm); }
  .modes { pointer-events: auto; }
</style>
