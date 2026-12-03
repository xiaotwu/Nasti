// Recognise a YouTube / YouTube Music playlist link or bare playlist ID.
const idPattern = /^(PL|OL|RD|UU|FL|LL|VL)[\w-]{10,}$/;

export function playlistReference(input: string): string | null {
  const text = input.trim();
  if (idPattern.test(text)) return text.replace(/^VL/, "");
  try {
    const url = new URL(text);
    const host = url.hostname.replace(/^(www|m|music)\./, "");
    if (host !== "youtube.com" && host !== "youtu.be") return null;
    const list = url.searchParams.get("list");
    return list && idPattern.test(list) ? list.replace(/^VL/, "") : null;
  } catch {
    return null;
  }
}
