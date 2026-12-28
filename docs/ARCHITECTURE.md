# Nasti 工程架构

本文描述 Nasti 现在的工程结构和各部分的职责，取代早期面向多 Agent 分工写的规划文档。界面与交互以维护者保存的设计定稿和重建决策记录为准（文中的 D1、D2 等编号即指这些决策，未随源码发布）；打包与发布遵循[发布保真规范](RELEASE_FIDELITY_SPEC.md)。

## 模块

```
packages/nasti-ui       界面（Svelte 5 + TypeScript）：页面、播放器、设置、浏览器预览
packages/nasti-scene    3D 档案场景（three.js）：首页阵列、详情档案、360° 拆解查看器、封面来源
crates/nasti-library    曲库数据与服务：SQLite 曲库、YouTube Data API、歌单快照、歌词
crates/nasti-account    Google 账号与 YouTube 歌单：登录授权、同步、编辑
crates/nasti-link       与 iPhone 接力和遥控：同一网络内发现、配对、加密通信（仅 macOS，默认关闭）
crates/nasti-media      播放媒体：本地 Range 代理、yt-dlp 解析与缓存、Vault 离线副本、YouTube Music 搜索
hosts/macos             桌面宿主（Tauri 2，macOS 与 Windows 11 共用）：界面命令、原生播放、Google 登录、应用更新
hosts/windows-setup     Windows 安装程序：安装、应用内更新的安装步骤与卸载（Rust + WebView2）
contracts/              界面与宿主之间的契约：IPC 命令与模型、3D 场景接口、曲库表结构
assets/foundry-art/     定稿美术：档案模型、开机画面、字标、剪影（哈希见 RELEASE_FIDELITY_SHA256SUMS）
hosts/foreman-specialist, qc-specialist, trimounts-liaison
                        预留的 Android、iOS/iPadOS、HarmonyOS 宿主目录（目前只有说明）
```

每个模块的 `AGENTS.md` 写明其内容、规则和验证命令。

## 数据流

- **曲库**：只来自 YouTube（决策 D2）。登录后，宿主读取账号的歌单和公开订阅，存入本机 SQLite 快照；界面先显示快照，再在后台与 YouTube 同步。未登录时首页显示装饰阵列和登录引导（D3）。
- **登录**：系统浏览器授权，回环地址回调，PKCE。发行版在构建时内置发行方客户端（D9）。
- **播放**：界面请求播放 → `nasti-media` 先找 Vault 离线副本，没有才解析 YouTube 流 → 本地代理 `127.0.0.1/media/<token>/<session>` 按字节范围供给 → 原生播放器播放：macOS 用 AVPlayer，接入「正在播放」与控制中心；Windows 用 Symphonia 解码（含 YouTube 的分片 MP4）、WASAPI 输出，接入系统媒体控制（SMTC）。
  - 解析结果缓存到地址失效前；当前曲开始后依次预取下一首、上一首和再下一首，首页停留的档案也预取。
  - YouTube 新地址开放前会拒绝访问几秒，代理等待而不报错；播放途中地址过期、出错或断线时重新解析，并从断点接着播。
  - 解析依赖本机的 yt-dlp 和 Deno（macOS 用 Homebrew，Windows 用 winget 安装）。宿主调用 yt-dlp 时补上 Homebrew（Windows 上为 WinGet、Scoop、Chocolatey、Deno）目录，从 Finder 或开始菜单打开也能找到 Deno；「设置 → 关于」显示两者是否就绪，缺少时播放条也会提示。
- **歌词**：LRCLIB 优先，其次 YouTube Music，再次网易云音乐（D7、D13）。网易云的翻译放在每句下方，其他来源的同步歌词在双方逐句对得上时也借用它（设置里可关）；查到的结果保存在 `~/.nasti/cache/<应用标识>/lyrics/`，歌词页可「重新查找」（D14）。
- **MV**：曲目本身的视频，或严格匹配的官方 MV（D8）。macOS 由 AVPlayer 把画面画在原生图层上；Windows 由 WebView 的静音 `<video>` 播放同一地址，按原生播放器的时钟对齐（快照中的 `videoUrl`）。
- **更新**：「设置 → 关于」检查 GitHub Releases 上已签名的新版本，下载、校验后原位替换并重启（见[桌面版更新与存储](NATIVE_STORAGE.md)）。

## 界面与 3D

- 3D 场景挂在所有页面之下。被总览、设置、Vault 页遮住时只暂停绘制；详情页复用抽出的档案，曲库外的歌（如搜索结果）由场景单独生成一张临时档案，阵列不动（D15）；拆解查看器由详情页进入（设计 §12）。
- 界面通过 `contracts/scene-bridge.ts` 驱动场景；场景回报选中与悬停（悬浮英雄卡，D11）。
- 颜色、字号、圆角、时长只取自 `packages/nasti-ui/src/theme/tokens.css`。暖金表示选中，翠绿只表示正在播放。主题标识为 `light` / `dark`。
- 长列表分帧构建，并跳过屏幕外行的排版与绘制；档案标签逐块上传 GPU。

## 命名

- 目录、包、类型和接口使用直白的名称（如 `nasti-media`、`ArchiveScene`），不用设定代号，也不在名称里带版本号（如 `v1`、`v2`）。
- 数据格式或磁盘标记需要改名时，新版本仍识别旧值，保证原位升级。
- 应用标识 `dev.nasti.terminal.beta` 与数据目录不随代码改名变化。

## 平台

桌面端支持 macOS（Apple Silicon）和 Windows 11 及以上（x64），两者共用 `hosts/macos` 宿主，平台差异放在 `cfg(target_os)` 分支：

- **macOS**：原生播放在 `native/`（Objective-C 与 C），透明标题栏，`.app` 与 DMG。
- **Windows**：原生播放在 `src/playback_windows/`（Rust：Symphonia 解码、WASAPI 输出、音效与频谱、SMTC），无边框窗口加界面自绘的标题栏按钮（`WindowControls.svelte`），自有安装程序 `hosts/windows-setup`（当前用户安装，界面沿用开机画面的定稿美术），WebView2。更早的 Windows 版本不支持。

移动端与鸿蒙端保留目录，接入时另行设计。

## 许可

`GPL-3.0-or-later`。角色与标识的权属及上游致谢见 `README.md` 与 `NOTICE.md`。
