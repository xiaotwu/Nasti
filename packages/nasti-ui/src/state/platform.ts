/** The desktop the interface runs on, where the hosts differ (window buttons, install hints). */
export const isWindows = typeof navigator !== "undefined" && /Windows/i.test(navigator.userAgent);

/** How to install the YouTube tools on this desktop. */
export const toolsInstallCommand = isWindows
  ? "winget install yt-dlp.yt-dlp DenoLand.Deno"
  : "brew install yt-dlp deno";
