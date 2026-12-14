const root = document.documentElement;
const chinese = root.lang === "zh-CN";
const word = (en, zh) => chinese ? zh : en;
const systemDark = matchMedia("(prefers-color-scheme: dark)");
const glyph = path => `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">${path}</svg>`;
const sun = glyph('<circle cx="12" cy="12" r="4"/><path d="M12 2v2m0 16v2M2 12h2m16 0h2M4.9 4.9l1.4 1.4m11.4 11.4 1.4 1.4m0-14.2-1.4 1.4M6.3 17.7l-1.4 1.4"/>');
const moon = glyph('<path d="M20.8 14.5A9 9 0 0 1 9.5 3.2 9 9 0 1 0 20.8 14.5Z"/>');

// Theme: follows the system until the visitor picks one. Picking the system's own theme
// clears the stored choice, so the page follows the system again.
const theme = document.querySelector("[data-theme-toggle]");
const isDark = () => root.dataset.theme ? root.dataset.theme === "dark" : systemDark.matches;
function showThemeButton() {
  const dark = isDark();
  theme.innerHTML = dark ? sun : moon;
  const label = dark ? word("Switch to light theme", "切换到浅色模式") : word("Switch to dark theme", "切换到深色模式");
  theme.setAttribute("aria-label", label);
  theme.title = label;
}
if (theme) {
  theme.hidden = false;
  showThemeButton();
  systemDark.addEventListener("change", showThemeButton);
  theme.addEventListener("click", () => {
    const next = isDark() ? "light" : "dark";
    const followsSystem = (next === "dark") === systemDark.matches;
    try {
      if (followsSystem) localStorage.removeItem("nasti-site-theme");
      else localStorage.setItem("nasti-site-theme", next);
    } catch { /* The choice lasts for this page only. */ }
    if (followsSystem) delete root.dataset.theme;
    else root.dataset.theme = next;
    showThemeButton();
  });
}

// Download: the buttons offer the Mac build, with Windows as the smaller link. A visitor on
// Windows gets the installer as the button and the Mac build as the link.
const onWindows = /windows/i.test(navigator.userAgentData?.platform || navigator.userAgent);
if (onWindows) {
  const installer = "https://github.com/xiaotwu/Nasti/releases/latest/download/Nasti-x64-setup.exe";
  const windowsMark = '<svg viewBox="0 0 24 24" fill="currentColor" aria-hidden="true"><path d="M3 5.1 10.4 4v7.2H3Zm8.3-1.2L21 2.5v8.7h-9.7ZM3 12.8h7.4V20L3 18.9Zm8.3 0H21v8.7l-9.7-1.4Z"/></svg>';
  document.querySelectorAll(".button.download").forEach(button => {
    button.href = installer;
    const platform = button.querySelector(".platform");
    if (platform) { platform.innerHTML = windowsMark; platform.setAttribute("aria-label", "Windows"); }
  });
  document.querySelectorAll("[data-other-platform]").forEach(line => {
    line.innerHTML = word("Also for ", "也有 ") +
      `<a href="https://github.com/xiaotwu/Nasti/releases/latest">${word("Apple Silicon Macs", "Apple 芯片 Mac 版")}</a>`;
  });
}

// Site search: runs in the browser over a fixed list of pages.
const trigger = document.querySelector("[data-search-trigger]");
if (trigger && typeof HTMLDialogElement !== "undefined") {
  const pages = [
    [word("Overview", "首页"), "./", "home nasti music player mac windows 娜斯提 音乐 播放器"],
    [word("Preview", "界面预览"), "./#preview", "screenshots archive detail lyrics viewer 截图 档案 详情 歌词 查看器"],
    [word("Features", "功能"), "./#features", "archive lyrics lrclib netease 360 viewer vault offline mv video 档案 歌词 网易云 查看器 离线 视频"],
    [word("Get Nasti", "下载 Nasti"), "./#get", "download dmg install apple silicon windows installer exe 下载 安装"],
    [word("Acknowledgements and license", "致谢与许可"), "./#credits", "license gpl hypergryph arknights rhinelabui credits 许可 鹰角 明日方舟 致谢"],
    [word("Install Nasti", "安装 Nasti"), "./guide.html#install-nasti", "get started mac windows installation dmg exe winget smartscreen download 下载 苹果 安装程序"],
    [word("Build your library", "建立曲库"), "./guide.html#build-your-library", "search subscribe playlists unlisted album 搜索 订阅 歌单 不公开 专辑"],
    [word("Google and YouTube", "Google 与 YouTube"), "./guide.html#youtube-music", "google sign in account sync 登录 账号 同步"],
    [word("Listening", "播放"), "./guide.html#listening", "lyrics mv video vault viewer 歌词 视频 离线 查看器"],
    [word("Updates and support", "更新与支持"), "./guide.html#updates-and-support", "github releases help issues 发行 帮助"],
    [word("Privacy policy", "隐私政策"), "./privacy.html", "google keychain tokens data lyrics lrclib netease retention deletion 数据 歌词 保留 删除"],
    [word("Terms of use", "使用条款"), "./terms.html", "license legal gpl service youtube 许可 法律"],
  ];
  const dialog = document.createElement("dialog");
  dialog.className = "search-dialog glass";
  dialog.setAttribute("aria-labelledby", "site-search-label");
  dialog.innerHTML = `<label id="site-search-label" for="site-search">${word("Search this site", "搜索本站")}</label><div class="search-field"><input type="search" id="site-search" autocomplete="off"><form method="dialog"><button aria-label="${word("Close search", "关闭搜索")}">Esc</button></form></div><ul></ul><p role="status"></p>`;
  document.body.append(dialog);
  const input = dialog.querySelector("input");
  const list = dialog.querySelector("ul");
  const status = dialog.querySelector('p[role="status"]');
  function showResults() {
    const words = input.value.trim().toLowerCase().split(/\s+/);
    const matches = pages.filter(([title, , keywords]) => words.every(term => (title + " " + keywords).toLowerCase().includes(term)));
    list.replaceChildren(...matches.map(([title, url]) => {
      const item = document.createElement("li");
      const anchor = document.createElement("a");
      anchor.href = url;
      anchor.textContent = title;
      anchor.addEventListener("click", () => dialog.close());
      item.append(anchor);
      return item;
    }));
    status.textContent = matches.length ? "" : word("No matching pages.", "没有匹配的页面。");
  }
  function openSearch() {
    if (dialog.open) return;
    input.value = "";
    showResults();
    dialog.showModal();
    input.focus();
  }
  input.addEventListener("input", showResults);
  input.addEventListener("keydown", event => {
    if (event.key === "ArrowDown") {
      const first = list.querySelector("a");
      if (first) { event.preventDefault(); first.focus(); }
    }
  });
  trigger.addEventListener("click", openSearch);
  trigger.hidden = false;
  document.addEventListener("keydown", event => {
    if ((event.metaKey || event.ctrlKey) && event.key.toLowerCase() === "k") {
      event.preventDefault();
      openSearch();
    }
  });
}
