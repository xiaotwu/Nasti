import { invoke } from "@tauri-apps/api/core";
import { getVersion } from "@tauri-apps/api/app";
import { listen } from "@tauri-apps/api/event";
import type { YoutubeReply, YoutubeRequest } from "../../../../contracts/ipc-commands";
import type { Backend, LinkEvent } from "./backend";
import { language } from "../i18n";
import { isWindows } from "../state/platform";

const command = <T>(name: string, args?: object): Promise<T> =>
  invoke<T>(name, args === undefined ? undefined : { args });

async function youtube(request: YoutubeRequest): Promise<YoutubeReply> {
  return command<YoutubeReply>("youtube_playlist_action", request);
}

export function desktopBackend(): Backend {
  // macOS: the native window draws its buttons over the top-left corner (overlay title bar).
  // Windows: the window has no frame; the interface draws the caption buttons top-right.
  document.documentElement.dataset.titlebar = isWindows ? "caption" : "overlay";
  // The native menu and window title follow the interface language.
  void invoke("ui_set_language", { language: language === "en" ? "en" : "zh-CN" }).catch(() => {});
  return {
    kind: "desktop",
    app: {
      version: () => getVersion(),
      checkUpdate: () => command("app_update_check"),
      installUpdate: version => command("app_update_install", { version }),
    },
    account: {
      async status() {
        const reply = await youtube({ action: "status" });
        if (reply.kind !== "status") throw new Error("Unexpected account reply");
        return reply.value;
      },
      async connect() { await youtube({ action: "connect" }); },
      async configure(json) { await youtube({ action: "configure", json }); },
      async disconnect() { await youtube({ action: "disconnect" }); },
      async openPolicy(page) { await youtube({ action: "openPolicy", page }); },
    },
    library: {
      columns: () => command("catalog_fetch_columns"),
      previewPlaylist: reference => command("catalog_preview_youtube_playlist", { reference }),
      async subscribe(reference) { await youtube({ action: "import", reference }); },
      async sync() { await youtube({ action: "sync" }); },
      async unsubscribe(playlistId) { await youtube({ action: "forget", playlistId }); },
      async create(title) {
        const reply = await youtube({ action: "create", title, description: "", privacy: "private" });
        if (reply.kind !== "playlist") throw new Error("Unexpected playlist reply");
        return reply.value.id;
      },
      async rename(playlistId, title) {
        // YouTube replaces the whole snippet: keep the description and privacy as they are.
        const reply = await youtube({ action: "cached", playlistId });
        if (reply.kind !== "playlist") throw new Error("Unexpected playlist reply");
        const { description, privacy } = reply.value;
        await youtube({ action: "update", playlistId, title, description, privacy });
      },
      async remove(playlistId) { await youtube({ action: "delete", playlistId }); },
      async addTrack(playlistId, videoId) {
        const reply = await youtube({ action: "add", playlistId, reference: videoId });
        if (reply.kind !== "playlist") throw new Error("Unexpected playlist reply");
        // The new entry is the one the refreshed playlist has that a video match finds last.
        const entry = [...reply.value.items].reverse().find(item => item.videoId === videoId);
        if (!entry) throw new Error("Unexpected playlist reply");
        return entry.entryId;
      },
      async removeEntry(playlistId, entryId) { await youtube({ action: "remove", playlistId, entryId }); },
      async moveEntry(playlistId, entryId, position) { await youtube({ action: "move", playlistId, entryId, position }); },
    },
    link: isWindows ? null : {
      setEnabled: enabled => command("link_set_enabled", { enabled }),
      publish: state => command("link_publish", state),
      answer: allow => command("link_answer", { allow }),
      devices: () => command("link_devices"),
      forget: id => command("link_forget", { id }),
      onEvent: handler => listen<LinkEvent>("phone-link", event => handler(event.payload)),
    },
    search: (query, filter) => command("catalog_search", { query, filter }),
    lyrics: lookup => command("lyrics_lookup", lookup),
    vault: {
      stats: () => command("vault_get_storage_stats"),
      list: () => command("vault_list_tracks"),
      download: (videoId, withVideo) => command("vault_download_track", { videoId, downloadMv: withVideo }),
      async remove(videoId) { await command("vault_remove_track", { videoId }); },
      async setLimit(limitBytes) { await command("vault_set_storage_limit", { limitBytes }); },
    },
    async musicVideo(track) {
      if (track.mvVideoId) return track.mvVideoId;
      return command<string | null>("catalog_find_music_video", {
        videoId: track.videoId, title: track.title, artist: track.artists.map(a => a.name).join(", "),
      });
    },
    playback: {
      tools: () => command("media_tools_status"),
      load: ({ videoId, title, artist, positionMs, autoplay = true }) =>
        command("playback_load", { videoId, mode: "audio", title, artist, positionMs, autoplay }),
      state: () => command("playback_get_state"),
      setPlaying: (playing, fadeMs) => command("playback_set_playing", { playing, fadeMs }),
      fade: (gain, durationMs) => command("playback_fade", { gain, durationMs }),
      crossfade: (switchId, durationMs) => command("playback_crossfade", { switchId, durationMs }),
      setSound: sound => command("playback_set_sound", sound),
      seek: positionMs => command("playback_seek", { positionMs }),
      setVolume: volume => command("playback_set_volume", { volume }),
      prepare: args => command("playback_prepare", args),
      commit: args => command("playback_commit", args),
      cancelPreparation: switchId => command("playback_cancel_preparation", { switchId }),
      preload: videoId => command("playback_preload", { videoId }),
      setVideoFrame: frame => command("playback_set_video_frame", { frame }),
      outputs: () => command("playback_list_outputs"),
      setOutput: deviceId => command("playback_set_output", { deviceId }),
      onRemoteSkip: handler => listen<"next" | "previous">("playback-remote", event => handler(event.payload)),
    },
  };
}
