// Cover art sources shared by the interface and the 3D cassette.
//
// YouTube video thumbnails come in several shapes: `mqdefault` (320×180) and `maxresdefault` /
// `hq720` (1280×720) are 16:9 with no borders; `default`, `hqdefault` (480×360) and `sddefault`
// (640×480) are 4:3, so a 16:9 video sits between black bands. Covers prefer the borderless
// shapes, at a size fitting where they are shown, and crop the bands off when only a 4:3 shape
// exists. YouTube Music album art (googleusercontent) is square and can be asked for at any size.

export type CoverScale = "small" | "large";

const YOUTUBE_THUMBNAIL = /^(https:\/\/i\d?\.ytimg\.com\/vi(?:_webp)?\/[\w-]{6,}\/)(default|mqdefault|hqdefault|sddefault|maxresdefault|hq720)\.(jpg|webp)(\?.*)?$/;
const GOOGLE_ART_SIZE = /=w\d+-h\d+/;
/** YouTube serves a 120 px grey placeholder (with a 404) for a size that does not exist. */
const PLACEHOLDER_WIDTH = 120;
const LETTERBOXED = new Set(["default", "hqdefault", "sddefault"]);

/** Sources to try in order for a cover shown at `scale` (small: lists and the player). */
export function coverCandidates(source: string, scale: CoverScale): string[] {
  const youtube = YOUTUBE_THUMBNAIL.exec(source);
  if (youtube) {
    const base = youtube[1].replace("/vi_webp/", "/vi/");
    return scale === "small"
      ? [`${base}mqdefault.jpg`, `${base}hqdefault.jpg`]
      : [`${base}maxresdefault.jpg`, `${base}hq720.jpg`, `${base}hqdefault.jpg`];
  }
  if (source.includes("googleusercontent.com") && GOOGLE_ART_SIZE.test(source)) {
    const side = scale === "small" ? 240 : 1200;
    return [source.replace(GOOGLE_ART_SIZE, `=w${side}-h${side}`)];
  }
  return source ? [source] : [];
}

/** Whether a loaded image is YouTube's "no such size" placeholder (try the next candidate). */
export function isPlaceholder(image: { naturalWidth: number }): boolean {
  return image.naturalWidth > 0 && image.naturalWidth <= PLACEHOLDER_WIDTH;
}

/** A 4:3 YouTube thumbnail whose picture is a 16:9 band between black bands. */
export function isLetterboxed(source: string, image: { naturalWidth: number; naturalHeight: number }): boolean {
  const youtube = YOUTUBE_THUMBNAIL.exec(source);
  return Boolean(youtube && LETTERBOXED.has(youtube[2])
    && Math.abs(image.naturalWidth / image.naturalHeight - 4 / 3) < .02);
}

/** The part of the image that is picture (without letterbox bands), as a source rectangle. */
export function pictureRect(source: string, image: { naturalWidth: number; naturalHeight: number }) {
  const width = image.naturalWidth;
  const height = isLetterboxed(source, image) ? width * 9 / 16 : image.naturalHeight;
  return { x: 0, y: (image.naturalHeight - height) / 2, width, height };
}

/** The centred square within the picture, for square covers. */
export function squareRect(source: string, image: { naturalWidth: number; naturalHeight: number }) {
  const picture = pictureRect(source, image);
  const side = Math.min(picture.width, picture.height);
  return { x: picture.x + (picture.width - side) / 2, y: picture.y + (picture.height - side) / 2, size: side };
}
