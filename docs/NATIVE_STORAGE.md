# 桌面版更新与存储

在「设置 → 关于」检查更新。Nasti 匿名读取本项目的 GitHub Releases，显示可安装的较新 Apple Silicon 版本。点击「更新并重启」后应用负责下载、安装和重新打开。Beta 安装可接收包含更新资产的较新 Beta 和稳定版。正式发行版的检查范围不包含 Beta。

更新包限制为 96 MiB。Nasti 验证钉住公钥的签名、签名绑定的版本、内嵌应用的 Developer ID 和本机 Gatekeeper 策略，再以同卷原子交换替换当前应用。更新程序不提权。若无法写入当前应用目录、处在磁盘映像或隔离转移路径，或当前安装和准备目录跨卷，可使用发布页的签名 DMG 手动升级。老版本需要手动安装一次包含更新器的版本。

| 位置 | 内容与上限 |
| --- | --- |
| `~/.nasti/cache/<应用标识>/` | 应用管理的可重建缓存。`lyrics/` 保存查到的歌词（每首一个文件，有歌词的保留 90 天、无歌词的 3 天，最多 4000 首），删除后会重新查询。不在此持久化流媒体。 |
| `~/.nasti/tmp/<应用标识>/vault/` | Vault 正在写入或等待播放结束后释放的临时文件。与托管副本合计，沿用默认 256 MiB、最高 2 GiB 的 Vault 预算。 |
| `~/.nasti/tmp/<应用标识>/oauth/` | OAuth 客户端原子保存时的暂存位置。每个客户端输入限 64 KiB。 |
| `~/.nasti/tmp/<应用标识>/updater/` | 更新解包与短时旧应用副本。安装工作目录按逻辑字节限 256 MiB，仅在独占安装锁内清理应用明确标记的过期暂存。 |

曲库数据库、已存 Vault 媒体和 OAuth 客户端配置继续使用应用原有数据目录。YouTube 歌单快照与其同步时间保存在本机 SQLite。应用启动和运行时会清理已满 30 天的缓存。刷新令牌和频道 ID 保存在应用数据目录的受保护会话文件中，macOS 同时尝试写入钥匙串，Windows 用 DPAPI 按当前用户加密该文件。主窗口的大小、位置和是否最大化保存在应用数据目录的 `window-frame.json`，下次启动时恢复（标题栏不在任何已连接的显示器上时只恢复大小）。界面偏好、音量、播放设备和上次的收听位置（曲目、所在歌单、进度）保存在界面的本地存储里。升级沿用应用标识与数据目录。系统 WebKit 缓存由 macOS 管理。开发验收的 `NASTI_DATA_DIR` 使用该隔离目录下的 `.nasti`。

发版时，对已签名、公证和附票的 `Nasti.app` 制作 `Nasti.app.tar.gz`。用保管在本机的更新私钥对归档签名并绑定 SemVer，上传 `Nasti.app.tar.gz`、`Nasti.app.tar.gz.sig` 及引用该标签资产的 `latest.json`。正式公开前验证清单、资产哈希、原图标和启动目录。在 GitHub 匿名下载验证更新后保留验收凭证。

## Windows

Windows 11 及以上（x64）同样在「设置 → 关于」检查更新，读取同一份 `latest.json` 中的 `windows-x86_64` 平台。更新包是签名的安装程序 `Nasti-x64-setup.exe`（`hosts/windows-setup`）：Nasti 校验钉住公钥的签名和版本后停止播放，以被动模式（`/P /UPDATE /R`，附界面语言 `--lang`）运行安装程序。安装程序显示更新进度窗口，等 Nasti 退出后替换文件，完成后重新打开 Nasti，并删除更新器留在临时目录的下载。

安装在当前用户目录（默认 `%LOCALAPPDATA%\Programs\Nasti`），不需要管理员权限：开始菜单快捷方式、可选的桌面快捷方式，以及「设置 → 应用」中的卸载项（`HKCU\…\Uninstall\Nasti`）。卸载只移除程序、快捷方式和卸载项；曲库、Vault、设置和缓存保留。`/S` 静默安装或卸载。

`~/.nasti/` 下的缓存与临时目录和 macOS 相同（`~` 为用户目录）；会话文件和 `window-frame.json` 在应用数据目录（`%APPDATA%\dev.nasti.terminal.beta`）。Windows 不写入凭据管理器。WebView2 缓存由系统管理。

发版时用 `.\script\build_and_run.ps1 -Build -Release` 构建安装程序；设置 `TAURI_SIGNING_PRIVATE_KEY` 后，脚本用同一把更新私钥签名并绑定版本（`tauri signer sign --app-version`，Nasti 要求签名带版本）。上传 `.nasti-build\out\` 中的 `Nasti-x64-setup.exe`、`Nasti-x64-setup.exe.sig`，并在 `latest.json` 的 `platforms` 中加入引用该标签资产的 `windows-x86_64`。
