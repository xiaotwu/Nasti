<script lang="ts">
  // Settings (design §7): categories on the left, every section in one column on the right.
  // Scrolling moves the gold marker; clicking a neighbouring category scrolls there in ~180 ms,
  // any other jumps straight there (and every click jumps with reduced motion).
  import { onMount, untrack } from "svelte";
  import { boot } from "../../state/boot.svelte";
  import Icon from "../../components/Icon.svelte";
  import Segmented from "../../components/Segmented.svelte";
  import Slider from "../../components/Slider.svelte";
  import Switch from "../../components/Switch.svelte";
  import { language, t } from "../../i18n";
  import { playback } from "../../state/playback.svelte";
  import { phoneLink } from "../../state/link.svelte";
  import { settings, transitionRange } from "../../state/settings.svelte";
  import { shortcutActions, type ShortcutAction } from "../../state/shortcut-bindings";
  import { ui } from "../../state/ui.svelte";
  import { theme, type ThemePreference } from "../../theme/theme.svelte";
  import pkg from "../../../package.json";
  import ShortcutRow from "./ShortcutRow.svelte";
  import Equalizer from "./Equalizer.svelte";
  import { sound, type SoundPreset } from "../../state/sound.svelte";
  import { mib, vault } from "../../state/vault.svelte";
  import { tools } from "../../state/tools.svelte";
  import { toolsInstallCommand } from "../../state/platform";
  import { updates } from "../../state/updates.svelte";
  import { backend } from "../../state/backend";

  const sections = [
    { id: "appearance", label: t("外观", "Appearance") },
    { id: "playback", label: t("播放", "Playback") },
    { id: "interaction", label: t("交互", "Interaction") },
    { id: "shortcuts", label: t("快捷键", "Shortcuts") },
    { id: "sound", label: t("声音", "Sound") },
    { id: "performance", label: t("性能", "Performance") },
    { id: "library", label: t("曲库", "Library") },
    { id: "about", label: t("关于", "About") },
  ] as const;
  type SectionId = typeof sections[number]["id"];

  const shortcutNames: Record<ShortcutAction, string> = {
    "play-toggle": t("播放或暂停", "Play or pause"), previous: t("上一首", "Previous"), next: t("下一首", "Next"),
    "seek-backward": t("后退 5 秒", "Back 5 seconds"), "seek-forward": t("前进 5 秒", "Forward 5 seconds"),
    "volume-down": t("调低音量", "Volume down"), "volume-up": t("调高音量", "Volume up"), mute: t("静音", "Mute"),
    search: t("搜索", "Search"), overview: t("曲库总览", "Library overview"), settings: t("设置", "Settings"),
    locate: t("定位到正在播放", "Show what’s playing"),
  };

  const themes: { id: ThemePreference; label: string }[] = [
    { id: "light", label: t("浅色", "Light") }, { id: "dark", label: t("深色", "Dark") }, { id: "system", label: t("跟随系统", "System") },
  ];

  // Kept per session so a theme change or a trip to another page comes back to the same place.
  let scroller = $state<HTMLElement>();
  let active = $state<SectionId>(remembered.section);

  // The installed app's version; the interface package's until the host answers.
  let version = $state(pkg.version);
  // Decision D16: looking at About is seeing the update; its dot goes away.
  $effect(() => { if (active === "about") updates.markSeen(); });

  onMount(() => {
    void backend().app.version().then(value => (version = value)).catch(() => {});
    void tools.check();
    if (scroller) scroller.scrollTop = remembered.scrollTop;
    return () => { if (scroller) remembered.scrollTop = scroller.scrollTop; };
  });

  // Asked to open at a section (e.g. About, from a sign-in problem's "Check for updates").
  $effect(() => {
    const target = ui.settingsSection;
    if (!target || !scroller || !sections.some(section => section.id === target)) return;
    untrack(() => go(target as SectionId));
    ui.settingsSection = null;
  });

  function onScroll() {
    if (!scroller) return;
    remembered.scrollTop = scroller.scrollTop;
    if (jumping) return;
    // The marker follows the last section whose heading has reached the top of the column
    // (short sections such as Sound would lose it to the next one with a lower line).
    const line = scroller.getBoundingClientRect().top + 48;
    let current: SectionId = sections[0].id;
    for (const section of sections) {
      const heading = scroller.querySelector<HTMLElement>(`#settings-${section.id}`);
      if (heading && heading.getBoundingClientRect().top <= line) current = section.id;
    }
    if (scroller.scrollTop + scroller.clientHeight >= scroller.scrollHeight - 2) current = sections[sections.length - 1].id;
    active = current;
    remembered.section = current;
  }

  let jumping = false;

  function go(id: SectionId) {
    const heading = scroller?.querySelector<HTMLElement>(`#settings-${id}`);
    if (!scroller || !heading) return;
    const from = sections.findIndex(s => s.id === active);
    const to = sections.findIndex(s => s.id === id);
    // Position within the scroller (offsetTop would count the page's own top padding too).
    const target = scroller.scrollTop + heading.getBoundingClientRect().top - scroller.getBoundingClientRect().top - 8;
    if (Math.abs(from - to) !== 1 || settings.reducedMotion) {
      scroller.scrollTop = target;
    } else {
      const start = scroller.scrollTop;
      const began = performance.now();
      jumping = true;
      const step = (now: number) => {
        const p = Math.min(1, (now - began) / 180);
        scroller!.scrollTop = start + (target - start) * (1 - (1 - p) ** 3);
        if (p < 1) requestAnimationFrame(step);
        else jumping = false;
      };
      requestAnimationFrame(step);
    }
    active = id;
    remembered.section = id;
  }

  function setLanguage(value: "zh" | "en") {
    if (value === language) return;
    localStorage.setItem("nasti.language", value);
    location.reload();
  }

  const qualities = [
    { id: "performance", label: t("性能", "Performance") }, { id: "balanced", label: t("均衡", "Balanced") },
    { id: "high", label: t("高", "High") }, { id: "ultra", label: t("极高", "Ultra") },
  ] as const;
  const volume = $derived(playback.snapshot.volume);
  // Decision D20: the crossfade length on a 0–1 slider, in whole seconds.
  const secondsSpan = transitionRange.max - transitionRange.min;
  const transitionFraction = $derived((settings.transitionSec - transitionRange.min) / secondsSpan);
  const toSeconds = (fraction: number) => transitionRange.min + fraction * secondsSpan;
</script>

<script module lang="ts">
  const remembered = { section: "appearance" as string, scrollTop: 0 } as { section: any; scrollTop: number };
</script>

<section class="settings" aria-label={t("设置", "Settings")}>
  <nav aria-label={t("设置分类", "Settings categories")}>
    <h1>{t("设置", "Settings")}</h1>
    {#each sections as section (section.id)}
      <button type="button" class:on={active === section.id} aria-current={active === section.id ? "true" : undefined}
        onclick={() => go(section.id)}>{section.label}{#if section.id === "about" && updates.badge}<span class="dot" aria-label={t("有可用更新", "Update available")}></span>{/if}</button>
    {/each}
  </nav>

  <div class="content" bind:this={scroller} onscroll={onScroll}>
    <h2 id="settings-appearance">{t("外观", "Appearance")}</h2>
    <div class="row">
      <div><strong>{t("界面主题", "Theme")}</strong><p>{t("设置应用的整体配色", "Colours for the whole app")}</p></div>
      <div class="themes" role="radiogroup" aria-label={t("界面主题", "Theme")}>
        {#each themes as option (option.id)}
          <button type="button" role="radio" aria-checked={theme.preference === option.id} class="theme {option.id}"
            onclick={() => theme.set(option.id)}>
            <span class="swatch" aria-hidden="true"><i></i><i></i><i></i></span>
            <span>{option.label}</span>
          </button>
        {/each}
      </div>
    </div>
    <div class="row">
      <div><strong>{t("语言", "Language")}</strong><p>{t("切换后界面会重新载入", "The interface reloads to switch")}</p></div>
      <Segmented label={t("语言", "Language")} value={language} onchange={setLanguage}
        options={[{ id: "zh", label: "简体中文" }, { id: "en", label: "English" }]} />
    </div>
    <div class="row">
      <div><strong>{t("远景剪影", "Background silhouette")}</strong><p>{t("在播放详情的歌词页右侧显示娜斯提远景剪影", "Show Nasti’s silhouette behind the lyrics")}</p></div>
      <Switch checked={settings.silhouette} label={t("远景剪影", "Background silhouette")} onchange={on => settings.setSilhouette(on)} />
    </div>

    <h2 id="settings-playback">{t("播放", "Playback")}</h2>
    <div class="row">
      <div><strong>{t("当前曲目播完后", "When a track ends")}</strong><p>{t("单曲循环时始终重播当前曲", "Repeat-one always plays it again")}</p></div>
      <Segmented label={t("当前曲目播完后", "When a track ends")} value={settings.afterEnd} onchange={value => settings.setAfterEnd(value)}
        options={[{ id: "next", label: t("继续下一首", "Play next") }, { id: "stop", label: t("停在当前曲", "Stop") }]} />
    </div>
    <div class="row">
      <div><strong>{t("显示歌词翻译", "Show lyric translations")}</strong><p>{t("有翻译时显示在每句歌词下方（来自网易云音乐）", "When available, under each lyric line (from NetEase Cloud Music)")}</p></div>
      <Switch checked={settings.lyricTranslations} label={t("显示歌词翻译", "Show lyric translations")} onchange={on => settings.setLyricTranslations(on)} />
    </div>

    {#if phoneLink.available}
      <div class="row">
        <div><strong>{t("iPhone 接力与遥控", "iPhone handoff and remote")}</strong>
          <p>{t("让同一网络里的 iPhone 找到这台 Mac。第一次连接时，两边核对同一组数字。如果 macOS 询问是否接受传入连接，请选「允许」。", "Lets an iPhone on the same network find this Mac. The first time, both show the same digits to compare. If macOS asks about incoming connections, choose Allow.")}{#if phoneLink.connected}{" "}{t("已连接。", "Connected.")}{/if}</p></div>
        <Switch checked={phoneLink.enabled} label={t("iPhone 接力与遥控", "iPhone handoff and remote")} onchange={on => phoneLink.set(on)} />
      </div>
      {#if phoneLink.enabled}
        {#each phoneLink.devices as device (device.id)}
          <div class="row sub">
            <div><strong>{device.name}</strong></div>
            <button type="button" class="outline" onclick={() => phoneLink.forget(device.id)}>{t("移除", "Remove")}</button>
          </div>
        {/each}
      {/if}
    {/if}

    <h2 id="settings-interaction">{t("交互", "Interaction")}</h2>
    <div class="row">
      <div><strong>{t("歌曲切换", "Switching tracks")}</strong><p>{t("档案阵列左右切换到首尾时", "Left/right in the archive at either end")}</p></div>
      <Segmented label={t("歌曲切换", "Switching tracks")} value={settings.wrapTracks ? "wrap" : "stop"}
        onchange={value => settings.setWrapTracks(value === "wrap")}
        options={[{ id: "wrap", label: t("循环", "Wrap") }, { id: "stop", label: t("首尾停止", "Stop at ends") }]} />
    </div>
    <div class="row">
      <div><strong>{t("歌单切换", "Switching playlists")}</strong><p>{t("档案阵列上下切换到首尾时", "Up/down in the archive at either end")}</p></div>
      <Segmented label={t("歌单切换", "Switching playlists")} value={settings.wrapPlaylists ? "wrap" : "stop"}
        onchange={value => settings.setWrapPlaylists(value === "wrap")}
        options={[{ id: "wrap", label: t("循环", "Wrap") }, { id: "stop", label: t("首尾停止", "Stop at ends") }]} />
    </div>
    <div class="row">
      <div><strong>{t("动态效果", "Motion")}</strong><p>{t("界面切换、内容过渡的动画效果；系统开启「减少动态效果」时同样生效", "Transitions and animation; the system’s Reduce Motion also applies")}</p></div>
      <Segmented label={t("动态效果", "Motion")} value={settings.motion} onchange={value => settings.setMotion(value)}
        options={[{ id: "standard", label: t("标准", "Standard") }, { id: "reduced", label: t("减少动态", "Reduced") }]} />
    </div>
    <div class="row">
      <div><strong>{t("开机动画", "Startup animation")}</strong><p>{t("重播「棱镜揭幕」，Esc 可随时跳过", "Replay the prism reveal; Esc skips it")}</p></div>
      <button type="button" class="outline" onclick={event => boot.replay(event.currentTarget)}><Icon name="retry" size="14px" />{t("重播", "Replay")}</button>
    </div>

    <h2 id="settings-shortcuts">{t("快捷键", "Shortcuts")}</h2>
    <div class="row head">
      <p>{t("Nasti 在前台时生效。方向键、回车和 Esc 用于档案阵列和页面导航，不可更改。", "Active while Nasti is in front. Arrow keys, Return and Esc navigate and can’t be changed.")}</p>
      <button type="button" class="outline" onclick={() => settings.resetShortcuts()}>{t("恢复默认", "Restore defaults")}</button>
    </div>
    <div class="shortcuts">
      {#each shortcutActions as action (action)}
        <ShortcutRow {action} label={shortcutNames[action]} names={shortcutNames} />
      {/each}
    </div>

    <h2 id="settings-sound">{t("声音", "Sound")}</h2>
    <div class="row">
      <div><strong>{t("主音量", "Volume")}</strong><p>{t("与底部播放器的音量同步", "Same as the player’s volume")}</p></div>
      <div class="volume">
        <button type="button" class="mute" aria-label={volume <= 0.001 ? t("取消静音", "Unmute") : t("静音", "Mute")}
          onclick={() => playback.toggleMute()}><Icon name={volume <= 0.001 ? "muted" : "volume"} /></button>
        <div class="rail"><Slider value={volume} label={t("主音量", "Volume")} step={0.02} valueText={`${Math.round(volume * 100)}%`}
          oninput={value => playback.setVolume(value)} oncommit={value => playback.setVolume(value)} /></div>
        <span class="percent">{Math.round(volume * 100)}%</span>
      </div>
    </div>

    <div class="row">
      <div><strong>{t("切歌过渡", "Track transitions")}</strong><p>{t("一首播完接下一首时的声音过渡；手动切歌和暂停只做很短的淡入淡出", "How one track gives way to the next; skips and pauses only fade briefly")}</p></div>
      <Segmented label={t("切歌过渡", "Track transitions")} value={settings.transition} onchange={value => settings.setTransition(value)}
        options={[{ id: "off", label: t("关闭", "Off") }, { id: "fade", label: t("渐入渐出", "Fade") }, { id: "crossfade", label: t("交叉淡化", "Crossfade") }]} />
    </div>
    {#if settings.transition !== "off"}
      <div class="row sub">
        <div><strong>{t("过渡时长", "Transition length")}</strong>
          <p>{settings.transition === "crossfade" ? t("交叉淡化时两首重叠的长度", "How long the two tracks overlap") : t("上一首淡出、下一首淡入各用的时间", "How long the fade out and the fade in each take")}</p></div>
        <div class="volume">
          <div class="rail"><Slider value={transitionFraction} label={t("过渡时长", "Transition length")} step={1 / secondsSpan}
            valueText={t(`${settings.transitionSec} 秒`, `${settings.transitionSec} s`)}
            oninput={value => settings.setTransitionSec(toSeconds(value))} oncommit={value => settings.setTransitionSec(toSeconds(value))} /></div>
          <span class="percent">{t(`${settings.transitionSec} 秒`, `${settings.transitionSec} s`)}</span>
        </div>
      </div>
    {/if}

    <div class="row">
      <div><strong>{t("音效", "Sound effect")}</strong><p>{t("对所有歌曲生效，包括离线副本和 MV", "Applies to everything played, saved copies and music videos included")}</p></div>
      <Segmented dense label={t("音效", "Sound effect")} value={sound.preset} onchange={(value: SoundPreset) => sound.choose(value)}
        options={[{ id: "original", label: t("原声", "Original") }, { id: "bass", label: t("低音增强", "Bass boost") },
          { id: "vocal", label: t("人声清晰", "Clear vocals") }, { id: "bright", label: t("明亮", "Bright") },
          { id: "wide", label: t("宽广立体声", "Wide stereo") }, { id: "night", label: t("夜间轻声", "Night") },
          { id: "custom", label: t("自定义", "Custom") }]} />
    </div>
    {#if sound.preset === "custom"}
      <div class="row sub eq-row">
        <div><strong>{t("均衡器", "Equaliser")}</strong>
          <p>{t("每段 ±12 dB，双击一段归零；整体偏高时会自动降一点总增益，避免爆音", "±12 dB per band, double-click a band to reset it; strong boosts lower the overall level a little to avoid clipping")}</p>
          <Equalizer />
          <div class="buttons eq-actions">
            <button type="button" class="outline" onclick={() => sound.startFrom("original")}>{t("归零", "Reset")}</button>
            {#if sound.basis}
              {@const basis = { bass: t("低音增强", "Bass boost"), vocal: t("人声清晰", "Clear vocals"), bright: t("明亮", "Bright"), night: t("夜间轻声", "Night") }[sound.basis]}
              <button type="button" class="outline" onclick={() => sound.basis && sound.startFrom(sound.basis)}>{t(`从「${basis}」开始`, `Start from ${basis}`)}</button>
            {/if}
          </div>
        </div>
      </div>
    {/if}

    <h2 id="settings-performance">{t("性能", "Performance")}</h2>
    <div class="row">
      <div><strong>{t("3D 画质", "3D quality")}</strong><p>{t("档案阵列的分辨率、帧率与光效", "Resolution, frame rate and lighting of the archive")}</p></div>
      <Segmented label={t("3D 画质", "3D quality")} value={settings.quality} onchange={value => settings.setQuality(value)} options={[...qualities]} />
    </div>
    <div class="row">
      <div><strong>{t("节能模式", "Power saving")}</strong><p>{t("降低分辨率与帧率，关闭地面网格和光晕，适合用电池播放", "Lower resolution and frame rate, no grid or glow — for battery listening")}</p></div>
      <Switch checked={settings.powerSaving} label={t("节能模式", "Power saving")} onchange={on => settings.setPowerSaving(on)} />
    </div>

    <h2 id="settings-library">{t("曲库", "Library")}</h2>
    <div class="row">
      <div><strong>{t("订阅公开歌单", "Subscribe to a public playlist")}</strong><p>{t("在搜索中粘贴 YouTube 歌单链接，预览后订阅", "Paste a YouTube playlist link into search, preview, then subscribe")}</p></div>
      <button type="button" class="outline" onclick={() => ui.toggle("search")}><Icon name="search" size="14px" />{t("打开搜索", "Open search")}</button>
    </div>
    <div class="row">
      <div><strong>{t("离线储藏库 Vault", "Offline Vault")}</strong>
        <p>{vault.stats ? t(`已用 ${mib(vault.stats.usedBytes)} / ${mib(vault.stats.limitBytes)} MiB · ${vault.items.length} 首可离线播放`, `${mib(vault.stats.usedBytes)} of ${mib(vault.stats.limitBytes)} MiB · ${vault.items.length} offline`) : t("下载的离线副本与容量", "Offline copies and storage")}</p></div>
      <button type="button" class="outline" onclick={() => ui.go("vault")}>{t("管理", "Manage")}</button>
    </div>

    <h2 id="settings-about">{t("关于", "About")}</h2>
    <div class="row"><div><strong>Nasti</strong><p>{t("莱茵生命声学工程终端", "Rhine Lab acoustic terminal")}</p></div><span class="value">{version}</span></div>
    <div class="row">
      <div><strong>{t("软件更新", "Software update")}</strong>
        <p aria-live="polite">{updates.message ?? t("从 GitHub Releases 获取已签名的新版本。", "Gets newer signed releases from GitHub Releases.")}</p></div>
      <div class="buttons">
        <button type="button" class="outline" disabled={updates.busy} onclick={() => updates.check()}>{t("检查更新", "Check for updates")}</button>
        {#if updates.available}
          <button type="button" class="outline primary" disabled={updates.busy} onclick={() => updates.install()}>{t("更新并重启", "Update and restart")}</button>
        {/if}
      </div>
    </div>
    <div class="row">
      <div><strong>{t("YouTube 组件", "YouTube tools")}</strong>
        <p>{tools.ready
          ? t("yt-dlp 与 deno 已就绪，用于解析和播放 YouTube。", "yt-dlp and deno are ready for YouTube playback.")
          : t(`未找到 ${tools.missing}。在「终端」运行 ${toolsInstallCommand}，装好后回到这里。`, `${tools.missing} not found. Run ${toolsInstallCommand} in Terminal, then come back here.`)}</p></div>
      <span class="value" class:missing={!tools.ready}>{tools.ready ? t("就绪", "Ready") : t("未安装", "Not installed")}</span>
    </div>
    <div class="row"><div><strong>{t("开源许可", "License")}</strong></div><span class="value">GPL-3.0-or-later</span></div>
    <div class="row last">
      <div><strong>{t("素材与致谢", "Credits")}</strong>
        <p>{t("三维阵列参考 LBEILC/RhineLabUI（MIT）；歌词来自 LRCLIB、YouTube Music 与网易云音乐；《明日方舟》相关设定与娜斯提立绘归原权利人所有，仅供个人非商业学习。",
          "3D archive after LBEILC/RhineLabUI (MIT); lyrics from LRCLIB, YouTube Music and NetEase Cloud Music; Arknights and Nasti artwork belong to their owners, for personal non-commercial use.")}</p></div>
    </div>
  </div>
</section>

<style>
  .settings {
    position: absolute; inset: 0; background: var(--bg);
    display: grid; grid-template-columns: minmax(170px, 220px) minmax(0, 1fr); gap: 0 var(--space-6);
    padding: 92px var(--shell-pad) calc(22px + var(--player-height) + 20px);
  }
  nav { display: grid; align-content: start; gap: 4px; border-right: 1px solid var(--line); padding-right: var(--space-4); }
  h1 { margin: 0 0 var(--space-4) 4px; font-size: var(--text-page); font-weight: 700; }
  nav button {
    position: relative; text-align: left; border: 0; background: none; cursor: pointer;
    padding: 10px 14px 10px 22px; border-radius: var(--radius-sm); font-size: var(--text-lg);
  }
  nav button:hover { background: var(--hover); }
  nav button.on { background: var(--selected-soft); font-weight: 600; }
  nav .dot { display: inline-block; width: 7px; height: 7px; margin-left: 8px; border-radius: 50%; background: var(--selected); vertical-align: middle; }
  nav button.on::before { content: ""; position: absolute; left: 6px; top: 9px; bottom: 9px; width: 3px; border-radius: 2px; background: var(--selected); }
  nav button:focus-visible { outline: none; box-shadow: inset 0 0 0 1.5px var(--focus); }

  .content { overflow-y: auto; min-height: 0; padding: 0 8px 40vh 0; scrollbar-width: thin; user-select: text; -webkit-user-select: text; }
  h2 { margin: 26px 0 6px; font-size: var(--text-section); font-weight: 700; }
  h2:first-child { margin-top: 0; }
  /* Narrow windows: the label keeps a readable width and the control wraps below it rather
     than squeezing the label into a column of single characters. */
  .row {
    display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: var(--space-3) var(--space-5);
    padding: 14px 0; border-bottom: 1px solid var(--line);
  }
  .row > :first-child { flex: 1 1 14em; min-width: 9em; }
  .row > :global(:last-child:not(:first-child)) { margin-left: auto; }
  .row.last { border-bottom: 0; }
  .row strong { font-size: var(--text-lg); font-weight: 600; }
  .row p { margin: 4px 0 0; color: var(--ink-3); font-size: var(--text-sm); max-width: 520px; }
  .row.head p { margin: 0; }
  .value { color: var(--ink-2); font-variant-numeric: tabular-nums; }
  .value.missing { color: var(--danger); }

  .themes { display: grid; grid-template-columns: repeat(3, minmax(0, 120px)); gap: clamp(8px, 1.2vw, var(--space-4)); max-width: 100%; }
  .theme { display: grid; justify-items: center; gap: 8px; border: 0; background: none; cursor: pointer; color: var(--ink-2); font-size: var(--text-md); }
  .swatch {
    width: 100%; aspect-ratio: 5 / 3; border-radius: 10px; border: 2px solid var(--line); display: grid;
    grid-template-columns: 22px 1fr; grid-template-rows: 1fr 1fr; gap: 6px 8px; padding: 12px; position: relative; overflow: hidden;
  }
  .swatch i { display: block; border-radius: 3px; }
  .swatch i:first-child { grid-row: 1 / 3; }
  .light .swatch { background: #f4f0e9; } .light .swatch i { background: #dcd5ca; }
  .dark .swatch { background: #2b2927; } .dark .swatch i { background: #4a4642; }
  .system .swatch { background: linear-gradient(135deg, #f4f0e9 50%, #2b2927 50%); } .system .swatch i { background: rgb(128 120 110 / .45); }
  .theme[aria-checked="true"] { color: var(--selected); font-weight: 600; }
  .theme[aria-checked="true"] .swatch { border-color: var(--selected); }
  .theme:focus-visible { outline: none; }
  .theme:focus-visible .swatch { box-shadow: 0 0 0 3px var(--focus); }

  .outline {
    display: inline-flex; align-items: center; gap: 6px; padding: 7px 16px; border-radius: var(--radius-md); cursor: pointer;
    border: 1px solid var(--line); background: var(--bg-raised); white-space: nowrap; font-size: var(--text-md);
  }
  .outline:hover:not(:disabled) { background: var(--hover); }
  .outline:disabled { opacity: .5; cursor: default; }
  .outline.primary { background: var(--primary); color: var(--primary-ink); border-color: transparent; }
  .outline.primary:hover:not(:disabled) { background: var(--primary); filter: brightness(1.06); }
  .buttons { display: flex; gap: var(--space-2); }

  .shortcuts { display: grid; }
  .volume { display: flex; align-items: center; gap: var(--space-3); width: min(320px, 45%); }
  .mute { width: 32px; height: 32px; display: grid; place-items: center; border: 0; border-radius: 50%; background: none; cursor: pointer; }
  .mute:hover { background: var(--hover); }
  .rail { flex: 1; }
  .row.sub { padding-left: var(--space-4); }
  .eq-row > div { flex-basis: 100%; }
  .eq-actions { margin-top: var(--space-3); }
  .percent { width: 40px; text-align: right; color: var(--ink-2); font-variant-numeric: tabular-nums; }
</style>
