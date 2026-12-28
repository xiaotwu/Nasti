//! Messages the host sends to the interface, in the interface's language.
//!
//! The host and its crates write their messages in Chinese. Commands return `HostError`, which
//! the interface receives as text: when the interface is in English it gets the English
//! version from the table below (exact messages first, then templates with `{…}` parts, whose
//! filled-in parts are translated too). A message missing from the table goes out unchanged.

use crate::ui_locale::Language;
use serde::{Serialize, Serializer};

/// A command's error, sent to the interface in its language.
#[derive(Debug)]
pub(crate) struct HostError(pub(crate) String);

impl From<String> for HostError {
    fn from(message: String) -> Self {
        Self(message)
    }
}

impl From<&str> for HostError {
    fn from(message: &str) -> Self {
        Self(message.to_owned())
    }
}

impl Serialize for HostError {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&localize(&self.0, Language::current()))
    }
}

pub(crate) fn localize(message: &str, language: Language) -> String {
    match language {
        Language::Chinese => message.to_owned(),
        Language::English => english(message, 0),
    }
}

fn english(message: &str, depth: u8) -> String {
    if let Some((_, en)) = MESSAGES.iter().find(|(zh, _)| *zh == message) {
        return (*en).to_owned();
    }
    if depth < 2 {
        for (zh, en) in MESSAGES.iter().filter(|(zh, _)| zh.contains('{')) {
            if let Some(parts) = fill(zh, message) {
                return refill(en, parts.iter().map(|part| english(part, depth + 1)));
            }
        }
    }
    message.to_owned()
}

/// The parts of `message` that fill the `{…}` placeholders of `template`, if it matches.
fn fill<'a>(template: &str, message: &'a str) -> Option<Vec<&'a str>> {
    let literals = split_template(template);
    let (first, rest) = literals.split_first()?;
    let mut remaining = message.strip_prefix(first)?;
    let mut parts = Vec::new();
    for (index, literal) in rest.iter().enumerate() {
        let last = index == rest.len() - 1;
        let at = if last {
            remaining.len().checked_sub(literal.len()).filter(|&at| remaining[at..] == **literal)?
        } else if literal.is_empty() {
            return None;
        } else {
            remaining.find(literal)?
        };
        parts.push(&remaining[..at]);
        remaining = &remaining[at + literal.len()..];
    }
    remaining.is_empty().then_some(parts)
}

fn split_template(template: &str) -> Vec<&str> {
    let mut literals = Vec::new();
    let mut rest = template;
    while let Some(open) = rest.find('{') {
        literals.push(&rest[..open]);
        let close = rest[open..].find('}').map_or(rest.len(), |close| open + close + 1);
        rest = &rest[close..];
    }
    literals.push(rest);
    literals
}

fn refill(template: &str, parts: impl Iterator<Item = String>) -> String {
    let literals = split_template(template);
    let mut out = String::new();
    let mut parts = parts;
    for (index, literal) in literals.iter().enumerate() {
        out.push_str(literal);
        if index + 1 < literals.len() {
            out.push_str(&parts.next().unwrap_or_default());
        }
    }
    out
}

/// Chinese message → English. `{…}` marks a filled-in part (its name does not matter).
const MESSAGES: &[(&str, &str)] = &[
    ("无法开启 iPhone 连接：{error}", "The iPhone link could not be turned on: {error}"),
    // Library and playlists
    ("曲库数据库操作失败：{0}", "The library database failed: {0}"),
    ("YouTube 歌单超过会话快照容量", "This YouTube playlist is larger than a snapshot can hold."),
    ("无法清理旧版 YouTube 曲库记录，数据库正忙", "Couldn’t clear old YouTube library records; the database is busy."),
    ("已保存的在线曲目信息无效：{0}", "Saved online track information is invalid: {0}"),
    ("未知歌单。可导入内置歌单链接或 Internet Archive 专辑", "Unknown playlist."),
    ("请选择第 1 至第 9 列", "Choose a column from 1 to 9."),
    ("该列已有歌单", "That column already has a playlist."),
    ("九列均已使用", "All nine columns are in use."),
    ("曲目入列记录已变化，请重新选择", "The playlist entry changed. Choose it again."),
    ("歌单还未同步到曲库", "This playlist hasn’t been synced to your library yet."),
    ("曲库中没有这个媒体版本", "The library has no such version of this track."),
    ("这首授权曲目仅提供音频", "This track is audio only."),
    ("曲库正在另一个 Nasti 窗口中使用", "The library is in use by another Nasti window."),
    ("无法打开授权媒体目录：{0}", "Couldn’t open the media catalog: {0}"),
    ("授权媒体目录格式错误：{0}", "The media catalog is malformed: {0}"),
    ("授权媒体目录记录无效：{0}", "A media catalog record is invalid: {0}"),
    ("授权媒体目录中没有此曲目：{0}", "The media catalog has no such track: {0}"),
    ("所选曲目没有此媒体版本", "The selected track has no such version."),
    ("目录为空", "The catalog is empty."),
    // YouTube Data API
    ("请输入 YouTube Music 或 YouTube 的歌单链接或 ID", "Enter a YouTube Music or YouTube playlist link or ID."),
    ("请输入 YouTube Music 或 YouTube 的曲目链接或视频 ID", "Enter a YouTube Music or YouTube track link or video ID."),
    ("歌单名称不能为空", "The playlist name can’t be empty."),
    ("请先连接拥有该歌单的 YouTube 频道", "Connect the YouTube channel that owns this playlist first."),
    ("此 Google 帐号没有可用的 YouTube 频道", "This Google account has no YouTube channel."),
    ("授权返回了多个 YouTube 频道，请重新连接需要管理的频道", "Several YouTube channels were authorized. Reconnect with the channel you want to manage."),
    ("找不到该 YouTube 歌单，或当前帐号没有读取权限", "That YouTube playlist wasn’t found, or this account can’t read it."),
    ("找不到该入列记录，请刷新歌单后重试", "That playlist entry wasn’t found. Refresh the playlist and try again."),
    ("YouTube 未提供此条目的视频 ID，当前无法移动该条目", "YouTube gives no video ID for this entry, so it can’t be moved."),
    ("曲目位置无效，请刷新歌单后重试", "Invalid track position. Refresh the playlist and try again."),
    ("请在 YouTube 的歌单设置中把排序方式改为手动，再移动曲目", "Set the playlist’s order to Manual in YouTube, then move tracks."),
    ("YouTube Data API 不支持对这个歌单执行该操作", "The YouTube Data API doesn’t support this for this playlist."),
    ("YouTube 请求已达到配额或速率限制，请稍后重试", "YouTube’s request quota or rate limit was reached. Try again later."),
    ("YouTube 授权无效，请重新连接帐号", "YouTube authorization is no longer valid. Reconnect your account."),
    ("读取过程中歌单条目已变化，请重新刷新", "The playlist changed while it was being read. Refresh it."),
    ("YouTube 返回的数据格式无效", "YouTube returned data in an unexpected format."),
    ("无法连接 YouTube Data API", "Couldn’t reach the YouTube Data API."),
    ("YouTube 拒绝了请求（HTTP {status}，{reason}）", "YouTube refused the request (HTTP {status}, {reason})."),
    ("YouTube 已保存更改，歌单刷新失败。可重新读取歌单 {id}。{error}", "YouTube saved the change, but refreshing the playlist failed. Reload playlist {id}. {error}"),
    ("YouTube 已保存更改，列表暂未更新。请刷新歌单确认。", "YouTube saved the change, but the list hasn’t caught up. Refresh the playlist to check."),
    ("YouTube 已保存更改，本地更新失败。{error}", "YouTube saved the change, but updating the local copy failed. {error}"),
    ("YouTube 已删除歌单，本地副本清理失败。{error}", "YouTube deleted the playlist, but removing the local copy failed. {error}"),
    ("尚未配置 Google 登录客户端", "No Google sign-in client is configured."),
    ("Google 登录客户端 ID 无效", "The Google sign-in client ID is invalid."),
    ("部分订阅歌单已改为非公开", "Some subscribed playlists are no longer public."),
    ("只能订阅他人的公开或不公开列出的 YouTube 歌单", "You can only subscribe to other people’s public or unlisted YouTube playlists."),
    // Media, search and playback
    ("YouTube Music 正在搜索，请稍后重试", "YouTube Music is busy searching. Try again shortly."),
    ("YouTube Music 搜索暂不可用", "YouTube Music search is unavailable right now."),
    ("YouTube Music 返回了过大的搜索结果", "YouTube Music returned too large a result."),
    ("YouTube Music 返回了无效的搜索结果", "YouTube Music returned an invalid result."),
    ("YouTube 歌单 ID 无效", "Invalid YouTube playlist ID."),
    ("YouTube 正在处理其他请求，请稍后重试", "YouTube is busy with another request. Try again shortly."),
    ("无法读取这个 YouTube 歌单，它可能不是公开歌单", "This YouTube playlist couldn’t be read. It may not be public."),
    ("媒体模式无效", "Invalid media mode."),
    ("YouTube 解析状态不可用", "YouTube stream resolution is unavailable."),
    ("YouTube 视频 ID 无效", "Invalid YouTube video ID."),
    ("YouTube 暂未提供可在播放器内使用的媒体格式", "YouTube offers no format this player can use right now."),
    ("YouTube 媒体地址无效", "Invalid YouTube media address."),
    ("YouTube 上已无法播放这首（已下架、设为私享或有地区限制）", "This track is no longer playable on YouTube (removed, private or blocked in your region)."),
    ("均衡器需要 10 个频段", "The equaliser needs 10 bands."),
    ("均衡器数值无效", "Invalid equaliser value."),
    ("YouTube 媒体未提供可寻址长度", "YouTube media gave no seekable length."),
    ("YouTube 返回了不匹配的媒体范围", "YouTube returned a mismatched media range."),
    ("YouTube 媒体暂不可读（HTTP {}）", "YouTube media can’t be read right now (HTTP {})."),
    ("YouTube 返回了过大的歌单", "YouTube returned too large a playlist."),
    ("YouTube 返回了无效的歌单", "YouTube returned an invalid playlist."),
    ("YouTube 请求超时", "The YouTube request timed out."),
    ("未找到 yt-dlp，请先安装：brew install yt-dlp deno", "yt-dlp wasn’t found. Install it first: brew install yt-dlp deno"),
    ("未找到 yt-dlp，请先安装：winget install yt-dlp.yt-dlp DenoLand.Deno", "yt-dlp wasn’t found. Install it first: winget install yt-dlp.yt-dlp DenoLand.Deno"),
    ("YouTube 视频音轨暂不可用", "The video’s audio track is unavailable right now."),
    ("YouTube 媒体暂不可用", "YouTube media is unavailable right now."),
    ("YouTube 媒体已变化，请重新播放", "The YouTube media changed. Play it again."),
    ("无法创建 YouTube 播放会话", "Couldn’t start a YouTube playback session."),
    ("无法创建 YouTube 视频的音轨", "Couldn’t prepare the video’s audio track."),
    ("原生播放桥已关闭", "The native player has closed."),
    ("媒体播放失败", "The media couldn’t play."),
    ("授权曲目缺少有效媒体地址", "The track has no valid media address."),
    ("原生播放状态读取失败", "Couldn’t read the native player’s state."),
    ("已切换到另一首曲目", "Switched to another track."),
    ("授权曲目地址无效", "Invalid track address."),
    ("视频音轨地址无效", "Invalid video audio address."),
    ("曲目标识无效", "Invalid track ID."),
    ("媒体切换已取消", "The media switch was cancelled."),
    ("媒体暂时无法准备", "The media can’t be prepared right now."),
    ("媒体准备超时", "Preparing the media timed out."),
    ("媒体切换标识无效", "Invalid media switch ID."),
    ("媒体还未就绪", "The media isn’t ready yet."),
    ("音量值无效", "Invalid volume."),
    ("无法读取播放设备", "Couldn’t read the playback devices."),
    ("播放设备标识无效", "Invalid playback device."),
    ("播放设备已断开", "The playback device was disconnected."),
    ("视频画面仅支持主窗口", "Video can only show in the main window."),
    ("视频画面坐标无效", "Invalid video frame."),
    ("原生视频画面不可用", "Native video is unavailable."),
    ("此版本的原生播放桥支持 macOS", "This native player supports macOS only."),
    ("歌词服务暂时无法连接", "The lyrics services can’t be reached right now."),
    // Vault and Internet Archive
    ("Vault 存储操作失败：{0}", "A Vault storage operation failed: {0}"),
    ("无效的曲目 ID", "Invalid track ID."),
    ("Vault 已达存储上限。可移除下载，或在设置中提高上限", "Vault is full. Remove downloads, or raise the limit in Settings."),
    ("存储上限不得超过 2 GiB", "The storage limit can’t exceed 2 GiB."),
    ("存储上限不得小于已下载大小", "The storage limit can’t be lower than what is already downloaded."),
    ("Vault 暂时不可用，请重启应用", "Vault is unavailable. Restart the app."),
    ("Vault 临时目录与离线储藏库不在同一卷，无法安全写入", "Vault’s temporary folder is on a different volume, so it can’t write safely."),
    ("下载的大小或校验和与授权曲目记录不符", "The download’s size or checksum doesn’t match the track record."),
    ("请使用 Internet Archive 的 /details/ 专辑链接", "Use an Internet Archive /details/ album link."),
    ("该专辑缺少 unfoundsound 厂牌记录、可用的许可或公开 MP3", "This album lacks an unfoundsound label record, a usable license or public MP3s."),
    ("Internet Archive 请求过多，请稍后重试", "Too many Internet Archive requests. Try again later."),
    ("无法连接 Internet Archive", "Couldn’t reach Internet Archive."),
    ("Internet Archive 返回的目录数据无效", "Internet Archive returned invalid catalog data."),
    ("Internet Archive 曲目文件信息无效", "Internet Archive track file information is invalid."),
    ("无法连接 Internet Archive 音源", "Couldn’t reach the Internet Archive audio."),
    ("Internet Archive 未返回与已登记曲目匹配的音频", "Internet Archive returned audio that doesn’t match the track."),
    // Updates
    ("Nasti 正在检查或安装更新", "Nasti is already checking for or installing an update."),
    ("可用更新已变更，请重新检查更新", "The available update changed. Check for updates again."),
    ("更新包的签名或签名版本无效", "The update’s signature or signed version is invalid."),
    ("无法完成 Nasti 更新安装", "Couldn’t finish installing the update."),
    ("应用内更新当前仅支持 Apple Silicon Mac", "In-app updates support Apple silicon Macs only."),
    ("应用内更新当前仅支持 x64 版 Windows", "In-app updates support x64 Windows only."),
    ("无法启动 Nasti 更新安装程序", "Couldn’t start the Nasti update installer."),
    ("无法初始化更新连接", "Couldn’t set up the update connection."),
    ("GitHub 发行列表无效", "GitHub’s release list is invalid."),
    ("GitHub 发行列表超出检查范围，请稍后重试", "GitHub’s release list is too long to check. Try again later."),
    ("更新清单大小与 GitHub 发行记录不符", "The update manifest’s size doesn’t match the GitHub release."),
    ("GitHub 更新清单无效", "The GitHub update manifest is invalid."),
    ("更新清单与 GitHub 发行记录不符", "The update manifest doesn’t match the GitHub release."),
    ("更新源无效", "Invalid update source."),
    ("无法初始化 Nasti 更新器", "Couldn’t set up the updater."),
    ("更新包大小与 GitHub 发行记录不符", "The update’s size doesn’t match the GitHub release."),
    ("无法连接 GitHub 检查或下载更新", "Couldn’t reach GitHub to check for or download updates."),
    ("GitHub 暂时限制更新请求，请稍后重试", "GitHub is limiting update requests. Try again later."),
    ("无法读取 GitHub 更新文件", "Couldn’t read the update from GitHub."),
    ("GitHub 更新文件超出大小上限", "The update from GitHub is too large."),
    ("读取 GitHub 更新文件时连接中断", "The connection dropped while downloading the update."),
    ("无法读取 Nasti 应用版本", "Couldn’t read Nasti’s version."),
    ("更新包不是当前 Nasti 应用", "The update isn’t this Nasti app."),
    ("更新包未通过 Nasti Developer ID 签名校验", "The update failed Nasti’s Developer ID signature check."),
    ("macOS 未接受此更新包", "macOS didn’t accept this update."),
    ("无法读取 Nasti 更新工作目录", "Couldn’t read the update work folder."),
    ("无法清理上次更新的临时文件", "Couldn’t clear the last update’s temporary files."),
    ("无法计量 Nasti 更新工作目录", "Couldn’t measure the update work folder."),
    ("Nasti 更新临时目录已达容量上限", "The update work folder is full."),
    ("无法创建 Nasti 更新工作目录", "Couldn’t create the update work folder."),
    ("无法标记 Nasti 更新工作目录", "Couldn’t mark the update work folder."),
    ("无法定位当前 Nasti", "Couldn’t locate the installed Nasti."),
    ("请先用 DMG 将 Nasti 安装到应用程序文件夹", "Install Nasti in the Applications folder from the DMG first."),
    ("无法读取当前 Nasti", "Couldn’t read the installed Nasti."),
    ("当前安装与更新工作目录不在同一磁盘。请使用 DMG 更新", "Nasti is on a different disk from its update folder. Update with the DMG."),
    ("无法锁定 Nasti 更新工作目录", "Couldn’t lock the update work folder."),
    ("另一个 Nasti 实例正在安装更新", "Another Nasti is installing an update."),
    ("更新版本编号无效", "Invalid update version."),
    ("当前应用版本编号无效", "Invalid app version."),
    ("当前安装的 Nasti 已更新，请重新打开应用", "Nasti has been updated. Reopen the app."),
    ("无法计量当前 Nasti 安装", "Couldn’t measure the installed Nasti."),
    ("当前应用超过自动更新容量上限。请使用 DMG 更新", "Nasti is too large to update in place. Update with the DMG."),
    ("无法解包通过签名校验的 Nasti 更新", "Couldn’t unpack the verified update."),
    ("更新包内的版本号不匹配", "The update’s version doesn’t match."),
    ("无法替换当前 Nasti。请用 DMG 更新后重新打开", "Couldn’t replace Nasti. Update with the DMG, then reopen it."),
    ("更新已安装，请重新打开 Nasti", "The update is installed. Reopen Nasti."),
    // Google sign-in
    ("请先连接 Google 账号", "Connect a Google account first."),
    ("尚未配置 Google 桌面 OAuth 客户端", "No Google desktop OAuth client is set up."),
    ("无法初始化 Google 授权连接", "Couldn’t set up the Google sign-in connection."),
    ("Google OAuth 客户端已配置", "A Google OAuth client is already set up."),
    ("缺少 Google OAuth 客户端", "The Google OAuth client is missing."),
    ("缺少 Google 持久授权", "Google’s lasting authorization is missing."),
    ("无法打开本机授权回调", "Couldn’t open the local sign-in callback."),
    ("无法读取本机授权回调地址", "Couldn’t read the local sign-in callback address."),
    ("Google 授权码已过期，请重新连接", "The Google authorization code expired. Connect again."),
    ("Google 未返回持久授权，请重新同意歌单权限", "Google returned no lasting authorization. Grant playlist access again."),
    ("暂时无法联系 Google 撤销授权，请重试", "Couldn’t reach Google to revoke access. Try again."),
    ("Google 未能确认授权已撤销，请重试", "Google didn’t confirm the access was revoked. Try again."),
    ("Google 授权已撤销。无法移除钥匙串条目，请重试移除", "Google access was revoked, but the Keychain entry couldn’t be removed. Try again."),
    ("无法编码 Google 会话", "Couldn’t save the Google session."),
    ("无法移除 Google 授权", "Couldn’t remove the Google authorization."),
    ("暂时无法连接 Google 授权服务", "Couldn’t reach Google sign-in right now."),
    ("Google 返回的授权信息无法读取", "Google’s authorization reply couldn’t be read."),
    ("Google 登录凭据已失效，请更新 Nasti 后重新登录", "Nasti’s Google sign-in no longer works. Update Nasti, then sign in again."),
    ("Google 授权已过期，请重新连接", "Your Google authorization has expired. Connect again."),
    ("暂时无法查找 MV", "The music video can’t be looked up right now."),
    ("Google 授权请求失败（HTTP {}）", "The Google authorization request failed (HTTP {})."),
    ("无法读取本地 Google 会话", "Couldn’t read the saved Google session."),
    ("无法读取会话权限", "Couldn’t read the session’s permissions."),
    ("本地 Google 会话文件权限必须为 0600", "The saved Google session file must have permissions 0600."),
    ("本地 Google 会话文件无效", "The saved Google session file is invalid."),
    ("无法定位应用数据目录", "Couldn’t find the app data folder."),
    ("无法创建受保护的 Google 配置", "Couldn’t create the protected Google settings."),
    ("无法保存 Google 配置", "Couldn’t save the Google settings."),
    ("无法更新 Google 配置", "Couldn’t update the Google settings."),
    ("找不到 Google 桌面 OAuth 客户端 JSON", "The Google desktop OAuth client JSON wasn’t found."),
    ("无法读取 Google 桌面 OAuth 客户端 JSON", "Couldn’t read the Google desktop OAuth client JSON."),
    ("Google 桌面 OAuth 客户端 JSON 文件无效", "The Google desktop OAuth client JSON is invalid."),
    ("请选择从 Google Cloud 下载的 Desktop app OAuth 客户端 JSON", "Choose the Desktop app OAuth client JSON downloaded from Google Cloud."),
    ("Google 桌面 OAuth 客户端 JSON 缺少客户端 ID", "The Google desktop OAuth client JSON has no client ID."),
    ("Google 尚未授予歌单权限，请重新连接", "Google hasn’t granted playlist access. Connect again."),
    ("本机授权回调已关闭", "The local sign-in callback closed."),
    ("等待 Google 授权超时，请重试", "Waiting for Google sign-in timed out. Try again."),
    ("未授予 Google 歌单权限", "Playlist access wasn’t granted."),
    ("无法打开此 YouTube 链接", "Couldn’t open this YouTube link."),
    ("无法打开系统浏览器", "Couldn’t open the web browser."),
    ("此宿主尚未接入系统浏览器", "This build can’t open the web browser."),
    ("钥匙串中的 Google 授权记录无效", "The Google authorization in Keychain is invalid."),
    ("无法读取钥匙串中的 Google 授权", "Couldn’t read the Google authorization from Keychain."),
    ("无法将 Google 授权保存在钥匙串", "Couldn’t save the Google authorization in Keychain."),
    ("无法移除钥匙串中的 Google 授权", "Couldn’t remove the Google authorization from Keychain."),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_messages_and_templates_turn_english() {
        assert_eq!(localize("YouTube 请求超时", Language::English), "The YouTube request timed out.");
        assert_eq!(localize("YouTube 请求超时", Language::Chinese), "YouTube 请求超时");
        assert_eq!(
            localize("YouTube 拒绝了请求（HTTP 403，forbidden）", Language::English),
            "YouTube refused the request (HTTP 403, forbidden)."
        );
        // A filled-in part is itself translated when it is a known message.
        assert_eq!(
            localize("YouTube 已保存更改，本地更新失败。YouTube 请求超时", Language::English),
            "YouTube saved the change, but updating the local copy failed. The YouTube request timed out."
        );
        assert_eq!(localize("Something new", Language::English), "Something new");
    }

    #[test]
    fn every_template_has_matching_placeholders() {
        for (zh, en) in MESSAGES {
            assert_eq!(split_template(zh).len(), split_template(en).len(), "{zh}");
        }
    }

    #[test]
    fn host_errors_serialize_in_the_interface_language() {
        // One test owns the global language switch, so both cases run in order.
        let error = HostError::from("音量值无效");
        Language::set_current(Language::Chinese);
        assert_eq!(serde_json::to_string(&error).unwrap(), "\"音量值无效\"");
        Language::set_current(Language::English);
        assert_eq!(serde_json::to_string(&error).unwrap(), "\"Invalid volume.\"");
        Language::set_current(Language::Chinese);
    }

    /// Text that is not a message from a command: native menus and the sign-in page (already
    /// bilingual), and words the lyrics code matches or credits.
    const NOT_MESSAGES: &[&str] = &[
        "娜斯提 · Nasti", "授权已返回 Nasti。可关闭此页。", "未授予 Nasti 歌单权限。可关闭此页。", "无效的授权回调。",
        "伴奏", "纯音乐", "网易云音乐", "翻译：网易云音乐", "{source} · 翻译：网易云音乐",
    ];

    /// Every Chinese string in the host and its crates (outside tests) must be in the table, so the
    /// English interface never shows an untranslated message. Add new messages to `MESSAGES`.
    #[test]
    fn every_chinese_message_has_an_english_version() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let mut files = Vec::new();
        for dir in ["src", "src/playback_windows", "../../../crates/nasti-account/src", "../../../crates/nasti-library/src", "../../../crates/nasti-media/src"] {
            for entry in std::fs::read_dir(root.join(dir)).unwrap().flatten() {
                let path = entry.path();
                let name = path.file_name().unwrap().to_string_lossy().into_owned();
                if path.extension().is_some_and(|ext| ext == "rs") && name != "host_messages.rs" && name != "ui_locale.rs" {
                    files.push(path);
                }
            }
        }
        let mut missing = Vec::new();
        for path in files {
            // A Windows checkout may have CRLF line endings.
            let source = std::fs::read_to_string(&path).unwrap().replace("\r\n", "\n");
            let code = source.split("#[cfg(test)]\nmod tests").next().unwrap();
            for line in code.lines().filter(|line| !line.trim_start().starts_with("//")) {
                for literal in string_literals(line) {
                    let chinese = literal.chars().any(|c| ('\u{4e00}'..='\u{9fff}').contains(&c));
                    if chinese && !NOT_MESSAGES.contains(&literal.as_str()) && !MESSAGES.iter().any(|(zh, _)| *zh == literal) {
                        missing.push(format!("{}: {literal}", path.display()));
                    }
                }
            }
        }
        assert!(missing.is_empty(), "add English for:\n{}", missing.join("\n"));
    }

    fn string_literals(line: &str) -> Vec<String> {
        let mut out = Vec::new();
        let mut chars = line.chars().peekable();
        while let Some(c) = chars.next() {
            if c != '"' {
                continue;
            }
            let mut literal = String::new();
            while let Some(c) = chars.next() {
                match c {
                    '\\' => { if let Some(next) = chars.next() { literal.push(next); } }
                    '"' => break,
                    _ => literal.push(c),
                }
            }
            out.push(literal);
        }
        out
    }
}
