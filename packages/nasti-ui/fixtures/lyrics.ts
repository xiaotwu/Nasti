// Browser-preview lyrics. Public-domain texts only (Burns 1788, Schiller 1785, traditional);
// timings are made up for the preview. Keyed by track title in fixtures/library.ts.
import type { LyricLine, LyricsResult } from "../../../contracts/ipc-commands";

const synced = (rows: [number, string, string?][], durationSec: number): LyricLine[] =>
  rows.map(([start, text, translation], index) => ({
    startMs: start * 1000,
    endMs: (rows[index + 1]?.[0] ?? Math.min(start + 8, durationSec)) * 1000,
    text,
    translation: translation ?? null,
  }));

const auldLangSyne = synced([
  [6, "Should auld acquaintance be forgot,", "难道昔日的朋友就该被遗忘，"],
  [13, "And never brought to mind?", "从此不再想起？"],
  [20, "Should auld acquaintance be forgot,", "难道昔日的朋友就该被遗忘，"],
  [27, "And auld lang syne?", "连同往日的时光？"],
  [36, "For auld lang syne, my dear,", "为了往日的时光，亲爱的，"],
  [43, "For auld lang syne.", "为了往日的时光。"],
  [50, "We'll tak a cup o' kindness yet,", "让我们再举起一杯友谊之酒，"],
  [57, "For auld lang syne.", "为了往日的时光。"],
  [70, "We twa hae run about the braes,", "我们曾一起在山坡上奔跑，"],
  [77, "And pou'd the gowans fine;", "采摘美丽的雏菊；"],
  [84, "But we've wander'd mony a weary fit,", "可如今我们各自走了漫长的路，"],
  [91, "Sin' auld lang syne.", "自从往日的时光。"],
  [104, "For auld lang syne, my dear,", "为了往日的时光，亲爱的，"],
  [111, "For auld lang syne.", "为了往日的时光。"],
  [118, "We'll tak a cup o' kindness yet,", "让我们再举起一杯友谊之酒，"],
  [125, "For auld lang syne.", "为了往日的时光。"],
], 163);

const odeToJoy = synced([
  [12, "Freude, schöner Götterfunken,", "欢乐，美丽的神圣火花，"],
  [20, "Tochter aus Elysium,", "来自极乐世界的女儿，"],
  [28, "Wir betreten feuertrunken,", "我们满怀热情，"],
  [36, "Himmlische, dein Heiligtum!", "踏进你的天堂圣殿！"],
  [46, "Deine Zauber binden wieder,", "你的魔力重新连结"],
  [54, "Was die Mode streng geteilt;", "被习俗严格分开的一切；"],
  [62, "Alle Menschen werden Brüder,", "四海之内皆成兄弟，"],
  [70, "Wo dein sanfter Flügel weilt.", "在你温柔的羽翼停留之处。"],
], 260);

const greensleeves = [
  "Alas, my love, you do me wrong,",
  "To cast me off discourteously,",
  "For I have loved you well and long,",
  "Delighting in your company.",
  "",
  "Greensleeves was all my joy,",
  "Greensleeves was my delight,",
  "Greensleeves was my heart of gold,",
  "And who but my lady Greensleeves.",
].map(text => ({ startMs: 0, endMs: 0, text }));

const none = (instrumental: boolean): LyricsResult =>
  ({ source: instrumental ? "lrclib" : null, synced: false, instrumental, attribution: instrumental ? "LRCLIB" : null, lines: [] });

export function previewLyrics(title: string): LyricsResult | "error" {
  if (title === "友谊地久天长") return { source: "lrclib", synced: true, instrumental: false, attribution: "LRCLIB", lines: auldLangSyne };
  if (title === "欢乐颂") return { source: "lrclib", synced: true, instrumental: false, attribution: "LRCLIB", lines: odeToJoy };
  if (title === "绿袖子") return { source: "youtube-music", synced: false, instrumental: false, attribution: "Source: Traditional", lines: greensleeves };
  if (title === "梦幻曲") return "error";            // shows the failure state; retry then succeeds
  if (title.startsWith("Clair de Lune（")) return none(false); // no lyrics found anywhere
  return none(true);                                 // classical pieces: instrumental
}
