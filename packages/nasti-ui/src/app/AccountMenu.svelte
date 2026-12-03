<script lang="ts">
  import Capsule from "../components/Capsule.svelte";
  import IconButton from "../components/IconButton.svelte";
  import { t } from "../i18n";
  import { account } from "../state/account.svelte";
  import { backend } from "../state/backend";
  import { library } from "../state/library.svelte";
  import { playlists } from "../state/playlists.svelte";
  import { ui } from "../state/ui.svelte";

  const open = $derived(ui.panel === "account");
  // Signed in: the channel's avatar stands in for the generic icon (if it fails to load, the icon).
  let avatarFailed = $state(false);
  $effect(() => { void account.avatarUrl; avatarFailed = false; });
  const avatar = $derived(account.status === "signed-in" && account.avatarUrl && !avatarFailed ? account.avatarUrl : null);
  let trigger = $state<HTMLElement>();

  function keydown(event: KeyboardEvent) {
    if (event.key === "Escape" && open) {
      ui.panel = null;
      trigger?.querySelector("button")?.focus();
    }
  }
</script>

<svelte:window onkeydown={keydown} />

<div class="account" bind:this={trigger}>
  <Capsule round>
    {#if avatar}
      <button type="button" class="avatar" class:open aria-label={t("Google 账号", "Google account")}
        title={account.channelTitle ?? undefined} aria-pressed={open} aria-haspopup="dialog"
        onclick={() => ui.toggle("account")}>
        <img src={avatar} alt="" referrerpolicy="no-referrer" draggable="false" onerror={() => (avatarFailed = true)} />
      </button>
    {:else}
      <IconButton icon="account" label={t("Google 账号", "Google account")}
        tone={open ? "selected" : "default"} pressed={open} aria-haspopup="dialog"
        onclick={() => ui.toggle("account")} />
    {/if}
  </Capsule>
  {#if account.status === "signed-in"}<span class="dot" aria-hidden="true"></span>{/if}

  {#if open}
    <div class="menu" role="dialog" aria-label={t("Google 账号", "Google account")}>
      {#if account.status === "signed-in"}
        <p class="title">{t("已连接 YouTube Music", "Connected to YouTube Music")}</p>
        <p class="meta">{account.channelTitle ? `${account.channelTitle} · ` : ""}{t(`${library.columns.length} 个歌单`, `${library.columns.length} playlists`)}</p>
        <div class="actions">
          <button type="button" class="text" disabled={account.busy || playlists.isBusy("sync")} onclick={() => playlists.sync()}>{playlists.isBusy("sync") ? t("正在同步…", "Syncing…") : t("立即同步", "Sync now")}</button>
          <button type="button" class="text danger" disabled={account.busy} onclick={() => account.disconnect()}>{t("断开连接", "Disconnect")}</button>
        </div>
      {:else}
        <p class="title">{t("连接 Google 账号", "Connect a Google account")}</p>
        <p class="meta">{t("载入你在 YouTube Music 的歌单和订阅。", "Load your YouTube Music playlists and subscriptions.")}</p>
        {#if account.canConnect}
          <div class="actions">
            <button type="button" class="filled" disabled={account.busy} onclick={() => account.connect()}>
              {account.busy ? t("正在连接…", "Connecting…") : t("使用 Google 继续", "Continue with Google")}
            </button>
          </div>
          <p class="hint">{t("将在系统浏览器中完成 Google 授权。", "You’ll authorize in your web browser.")}</p>
        {:else}
          <!-- Decision D9: only builds without the publisher client show this fallback. -->
          <p class="hint">{t("此构建未内置 Google 客户端。请选择从 Google Cloud 下载的桌面版 OAuth 客户端 JSON。", "This build has no built-in Google client. Choose the desktop OAuth client JSON from Google Cloud.")}</p>
          <label class="file">
            <input type="file" accept="application/json,.json" disabled={account.busy}
              onchange={async event => { const file = event.currentTarget.files?.[0]; if (file) await account.configure(await file.text()); }} />
            {t("选择客户端 JSON…", "Choose client JSON…")}
          </label>
        {/if}
      {/if}
      {#if account.error}<p class="error" role="alert">{account.error}</p>{/if}
      <!-- The policy and terms are reachable before and after connecting (Google OAuth review). -->
      <p class="policies">
        <button type="button" class="link" onclick={() => void backend().account.openPolicy("privacy")}>{t("隐私政策", "Privacy Policy")}</button>
        <span aria-hidden="true">·</span>
        <button type="button" class="link" onclick={() => void backend().account.openPolicy("nastiTerms")}>{t("使用条款", "Terms of Use")}</button>
      </p>
    </div>
  {/if}
</div>

<style>
  .account { position: relative; }
  .avatar {
    width: var(--icon-button); height: var(--icon-button); padding: 3px; border: 0; border-radius: 50%;
    background: none; cursor: pointer; display: grid; place-items: center;
  }
  .avatar img { width: 100%; height: 100%; border-radius: 50%; object-fit: cover; display: block; }
  .avatar:hover img { filter: brightness(1.06); }
  /* Open: the same warm-gold ring the other toggles use for "selected". */
  .avatar.open { box-shadow: inset 0 0 0 2px var(--selected); }
  .avatar:focus-visible { outline: none; box-shadow: inset 0 0 0 2px var(--focus); }
  .dot {
    position: absolute; right: 7px; top: 7px; width: 7px; height: 7px; border-radius: 50%;
    background: var(--selected); box-shadow: 0 0 0 2px var(--bg-raised); pointer-events: none;
  }
  .menu {
    position: absolute; right: 0; top: calc(100% + 8px); width: 260px;
    padding: var(--space-4); border-radius: var(--radius-md);
    background: var(--glass-strong); border: 1px solid var(--glass-line); box-shadow: var(--glass-shadow);
    backdrop-filter: blur(var(--blur)) saturate(var(--saturate));
    -webkit-backdrop-filter: blur(var(--blur)) saturate(var(--saturate));
  }
  .title { margin: 0; font-size: var(--text-lg); font-weight: 600; }
  .meta { margin: var(--space-1) 0 0; color: var(--ink-2); }
  .actions { display: flex; gap: var(--space-2); margin-top: var(--space-4); }
  button.text, button.filled {
    border: 1px solid var(--line); border-radius: var(--radius-pill);
    padding: 6px 14px; background: transparent; cursor: pointer;
  }
  button.text:hover { background: var(--hover); }
  button.filled { background: var(--primary); color: var(--primary-ink); border-color: transparent; }
  button:disabled { opacity: .5; cursor: default; }
  .danger { color: var(--danger); }
  .error { color: var(--danger); font-size: var(--text-sm); margin: var(--space-3) 0 0; }
  .hint { margin: var(--space-2) 0 0; font-size: var(--text-xs); color: var(--ink-3); }
  .file {
    display: inline-block; margin-top: var(--space-3); padding: 6px 14px; cursor: pointer;
    border: 1px solid var(--line); border-radius: var(--radius-pill); font-size: var(--text-sm);
  }
  .file:hover { background: var(--hover); }
  .policies {
    display: flex; align-items: center; gap: var(--space-2);
    margin: var(--space-4) 0 0; padding-top: var(--space-3); border-top: 1px solid var(--line);
    font-size: var(--text-xs); color: var(--ink-3);
  }
  button.link { border: 0; padding: 0; background: none; color: var(--ink-2); font: inherit; cursor: pointer; }
  button.link:hover { color: var(--ink); text-decoration: underline; }
  button.link:focus-visible { outline: none; text-decoration: underline; color: var(--ink); }
  .file input { display: none; }
</style>
