<script lang="ts">
  // An iPhone asks to be let in (decision D36): the same six digits are on its screen.
  import { fade } from "svelte/transition";
  import { t } from "../i18n";
  import { phoneLink } from "../state/link.svelte";

  let refuse = $state<HTMLButtonElement>();
  $effect(() => { if (phoneLink.asking) refuse?.focus(); });

  function key(event: KeyboardEvent) {
    if (event.key !== "Escape") return;
    event.stopPropagation();
    void phoneLink.answer(false);
  }
</script>

{#if phoneLink.asking}
  <div class="scrim" transition:fade={{ duration: 120 }}>
    <div class="card" role="alertdialog" aria-modal="true" aria-labelledby="pairing-title" aria-describedby="pairing-note" tabindex="-1" onkeydown={key}>
      <h2 id="pairing-title">{t(`「${phoneLink.asking.name}」想连接这台 Mac`, `“${phoneLink.asking.name}” wants to connect to this Mac`)}</h2>
      <p class="code" aria-label={phoneLink.asking.code.split("").join(" ")}>{phoneLink.asking.code.slice(0, 3)} {phoneLink.asking.code.slice(3)}</p>
      <p id="pairing-note">{phoneLink.answered
        ? t("等待在 iPhone 上确认…", "Waiting for the iPhone to confirm…")
        : t("确认 iPhone 上显示的是同一组数字。连接后，它可以看到并控制这里的播放。", "Check that the iPhone shows the same digits. Once connected, it can see and control what plays here.")}</p>
      <div class="buttons">
        <button type="button" bind:this={refuse} onclick={() => phoneLink.answer(false)}>{t("取消", "Cancel")}</button>
        <button type="button" class="primary" disabled={phoneLink.answered} onclick={() => phoneLink.answer(true)}>{t("数字一致，允许", "They match, allow")}</button>
      </div>
    </div>
  </div>
{/if}

<style>
  .scrim { position: absolute; inset: 0; z-index: 90; display: grid; place-items: center; background: rgb(0 0 0 / .35); }
  .card {
    width: min(420px, calc(100% - 48px)); padding: 26px; display: grid; gap: var(--space-3); text-align: center;
    border-radius: var(--radius-md); background: var(--bg-raised); border: 1px solid var(--line); box-shadow: var(--glass-shadow);
  }
  h2 { margin: 0; font-size: var(--text-section); }
  p { margin: 0; color: var(--ink-2); font-size: var(--text-md); line-height: 1.5; }
  .code { font-size: 40px; font-weight: 600; letter-spacing: .08em; color: var(--ink); font-variant-numeric: tabular-nums; user-select: text; -webkit-user-select: text; }
  .buttons { display: flex; justify-content: center; gap: var(--space-3); margin-top: var(--space-2); }
  button { padding: 9px 18px; border-radius: var(--radius-md); border: 1px solid var(--line); background: transparent; cursor: pointer; font-size: var(--text-md); }
  button:hover:not(:disabled) { background: var(--hover); }
  button:focus-visible { outline: 2px solid var(--focus); outline-offset: 2px; }
  .primary { background: var(--primary); color: var(--primary-ink); border-color: transparent; }
  .primary:hover:not(:disabled) { background: var(--primary); filter: brightness(1.06); }
  .primary:disabled { opacity: .5; cursor: default; }
</style>
