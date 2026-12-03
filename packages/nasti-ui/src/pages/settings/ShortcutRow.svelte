<script lang="ts">
  // One shortcut (design §7): click the key chip, press the new chord. Esc cancels, × clears.
  // Reserved system/text keys and clashes with another action are refused with a note.
  import Icon from "../../components/Icon.svelte";
  import { t } from "../../i18n";
  import { settings } from "../../state/settings.svelte";
  import {
    conflictingShortcut, isReservedShortcut, readShortcut, type ShortcutAction,
  } from "../../state/shortcut-bindings";

  let { action, label, names }: { action: ShortcutAction; label: string; names: Record<ShortcutAction, string> } = $props();

  let recording = $state(false);
  let note = $state<string | null>(null);
  const chord = $derived(settings.shortcuts[action]);

  const isMac = navigator.platform.toLowerCase().includes("mac");
  function show(value: string | null): string {
    if (!value) return t("未设置", "Not set");
    return value.replace("Primary+", isMac ? "⌘" : "Ctrl+").replace("Meta+", "⌘").replace("Control+", isMac ? "⌃" : "Ctrl+")
      .replace("Alt+", isMac ? "⌥" : "Alt+").replace("Shift+", isMac ? "⇧" : "Shift+")
      .replace("Space", t("空格", "Space")).replace("Plus", "+")
      .replace("ArrowLeft", "←").replace("ArrowRight", "→").replace("ArrowUp", "↑").replace("ArrowDown", "↓");
  }

  function capture(event: KeyboardEvent) {
    if (!recording) return;
    event.preventDefault();
    event.stopPropagation();
    if (event.key === "Escape") { recording = false; note = null; return; }
    if (["Shift", "Control", "Alt", "Meta"].includes(event.key)) return;
    const next = readShortcut(event);
    if (!next) { note = t("这个按键不能用作快捷键。", "That key can’t be used."); return; }
    if (isReservedShortcut(next)) { note = t("这个组合留给系统或文字输入使用。", "That combination is reserved for the system or typing."); return; }
    const clash = conflictingShortcut(settings.shortcuts, action, next);
    if (clash) { note = t(`已被「${names[clash]}」使用。`, `Already used by “${names[clash]}”.`); return; }
    settings.bind(action, next);
    recording = false;
    note = null;
  }
</script>

<div class="row">
  <span class="label">{label}</span>
  <div class="controls">
    {#if note}<span class="note" role="status">{note}</span>{/if}
    <button type="button" class="chip" class:recording class:empty={!chord}
      aria-label={t(`${label}的快捷键：${show(chord)}，点按后按下新组合键`, `${label} shortcut: ${show(chord)}. Click, then press new keys.`)}
      onclick={() => { recording = !recording; note = null; }} onkeydown={capture}
      onblur={() => { recording = false; }}>
      {recording ? t("按下新按键…", "Press keys…") : show(chord)}
    </button>
    <button type="button" class="clear" aria-label={t(`清除${label}的快捷键`, `Clear ${label} shortcut`)}
      disabled={!chord} onclick={() => { settings.bind(action, null); note = null; }}>
      <Icon name="close" size="12px" />
    </button>
  </div>
</div>

<style>
  .row { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 6px var(--space-4); padding: 9px 0; border-bottom: 1px solid var(--line); }
  .label { font-size: var(--text-md); white-space: nowrap; }
  .controls { display: flex; align-items: center; gap: var(--space-2); margin-left: auto; }
  .note { font-size: var(--text-xs); color: var(--danger); }
  .chip {
    min-width: 92px; padding: 5px 12px; border-radius: var(--radius-sm); cursor: pointer; text-align: center;
    border: 1px solid var(--line); background: var(--bg-raised); font: 500 var(--text-sm) var(--font-mono);
  }
  .chip.empty { color: var(--ink-3); font-family: var(--font); }
  .chip.recording { border-color: var(--selected); color: var(--selected); background: var(--selected-soft); font-family: var(--font); }
  .clear { width: 26px; height: 26px; display: grid; place-items: center; border: 0; border-radius: 50%; background: none; color: var(--ink-3); cursor: pointer; }
  .clear:hover:not(:disabled) { background: var(--hover); color: var(--ink); }
  .clear:disabled { opacity: .3; cursor: default; }
</style>
