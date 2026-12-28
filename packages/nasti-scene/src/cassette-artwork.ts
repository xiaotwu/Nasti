import type { LabelStyle } from "./home-view";
import { coverCandidates, isPlaceholder, squareRect } from "./cover-art";
import * as THREE from "three";
import type { ThemeVariant, TrackItem } from "../../../contracts/ipc-commands";

export const CASE_WIDTH = 5;
export const CASE_HEIGHT = 3.7;
export const CASE_DEPTH = 0.31;

const palettes = {
  "light": {
    case: "#9b9385", bezel: "#f0e7d7", body: "#ded5c8", trim: "#9d9485",
    surface: "#f2eadf", surfaceEnd: "#d8cfc2", ink: "#292922", dim: "#504c43",
    grid: "#b7aa99", gridSoft: "#cfc3b3", fog: "#eae5df", glass: "#f6eee4",
  },
  "dark": {
    case: "#252525", bezel: "#484747", body: "#363739", trim: "#282828",
    surface: "#343433", surfaceEnd: "#202020", ink: "#efebe3", dim: "#d2cbc1",
    grid: "#4b4640", gridSoft: "#393733", fog: "#222120", glass: "#cdd1d1",
  },
} as const satisfies Record<ThemeVariant, Record<string, string>>;

export const cassettePalette = (theme: ThemeVariant) => palettes[theme];

export function faceKey(track: TrackItem) {
  return JSON.stringify([track.title, track.artists.map(artist => artist.name), track.album?.name, track.thumbnailSquareUrl]);
}

export type ArtworkContext = CanvasRenderingContext2D | OffscreenCanvasRenderingContext2D;

export function artworkCanvas(width: number, height: number) {
  if (typeof OffscreenCanvas !== "undefined") {
    const canvas = new OffscreenCanvas(width, height);
    const context = canvas.getContext("2d");
    if (context) return { canvas, context };
  }
  const canvas = document.createElement("canvas");
  canvas.width = width;
  canvas.height = height;
  const context = canvas.getContext("2d");
  if (!context) throw new Error("Cannot create cassette lettering canvas");
  return { canvas, context };
}

export function artworkTexture(canvas: HTMLCanvasElement | OffscreenCanvas) {
  const texture = new THREE.CanvasTexture(canvas);
  texture.colorSpace = THREE.SRGBColorSpace;
  texture.minFilter = THREE.LinearFilter;
  texture.magFilter = THREE.LinearFilter;
  texture.generateMipmaps = false;
  return texture;
}

const FONT = 'system-ui, "PingFang SC", "Hiragino Sans GB", "Microsoft YaHei", sans-serif';

function fitted(context: ArtworkContext, text: string, width: number) {
  if (context.measureText(text).width <= width) return text;
  const characters = Array.from(text);
  let low = 0;
  let high = characters.length - 1;
  while (low < high) {
    const middle = Math.ceil((low + high) / 2);
    if (context.measureText(characters.slice(0, middle).join("") + "…").width <= width) low = middle;
    else high = middle - 1;
  }
  return characters.slice(0, low).join("") + "…";
}

/** Rounded-rectangle clip for a square cover crop. */
function roundedClip(ctx: ArtworkContext, x: number, y: number, size: number, radius: number) {
  ctx.beginPath();
  ctx.moveTo(x + radius, y);
  ctx.arcTo(x + size, y, x + size, y + size, radius);
  ctx.arcTo(x + size, y + size, x, y + size, radius);
  ctx.arcTo(x, y + size, x, y, radius);
  ctx.arcTo(x, y, x + size, y, radius);
  ctx.closePath();
  ctx.clip();
}

/**
 * Archive label, layered (decision D11). Flat spine: the title in ink, then a dot and the artist,
 * lighter and smaller, on the same line. Raised (selected or hovered): a square cover, the title,
 * and "artist · album" beneath.
 */
export function paintArchiveLabel(
  ctx: ArtworkContext, x: number, y: number, width: number, height: number,
  theme: ThemeVariant, style: LabelStyle, track?: TrackItem, raised = false, cover?: HTMLImageElement,
) {
  ctx.clearRect(x, y, width, height);
  if (!track) return;
  ctx.save();
  ctx.translate(x, y);
  const palette = cassettePalette(theme);
  const artist = track.artists.map(item => item.name).join(" / ");
  const pad = 16;
  ctx.textBaseline = "middle";
  if (!raised) {
    ctx.font = `620 ${style.title}px ` + FONT;
    ctx.fillStyle = palette.ink;
    const title = fitted(ctx, track.title, (width - pad * 2) * (artist ? .66 : 1));
    ctx.fillText(title, pad, height * .52);
    if (artist) {
      const after = pad + ctx.measureText(title).width;
      ctx.font = `480 ${style.artist}px ` + FONT;
      ctx.fillStyle = palette.dim;
      ctx.globalAlpha = .78;
      ctx.fillText(fitted(ctx, "·  " + artist, width - after - pad - 10), after + 10, height * .54);
    }
    ctx.restore();
    return;
  }
  let left = pad;
  if (cover) {
    const size = height - 18;
    const square = squareRect(cover.src, cover);
    ctx.save();
    roundedClip(ctx, 9, 9, size, 8);
    ctx.drawImage(cover, square.x, square.y, square.size, square.size, 9, 9, size, size);
    ctx.restore();
    left = 9 + size + 14;
  }
  ctx.fillStyle = palette.ink;
  ctx.font = `660 ${style.raisedTitle}px ` + FONT;
  ctx.fillText(fitted(ctx, track.title, width - left - pad), left, height * style.raisedTitleAt);
  ctx.fillStyle = palette.dim;
  ctx.font = `500 ${style.raisedNote}px ` + FONT;
  const subtitle = [artist, track.album?.name].filter(Boolean).join("  ·  ");
  ctx.fillText(fitted(ctx, subtitle, width - left - pad), left, height * style.raisedNoteAt);
  ctx.restore();
}

export class CoverImages {
  private readonly images = new Map<string, { result: Promise<HTMLImageElement | null>; cancel: () => void }>();

  /** The best available large cover for `source` (see cover-art.ts); `image.src` names the one used. */
  async load(source: string): Promise<HTMLImageElement | null> {
    for (const candidate of coverCandidates(source, "large")) {
      const image = await this.loadOne(candidate);
      if (image && !isPlaceholder(image)) return image;
    }
    return null;
  }

  private loadOne(source: string): Promise<HTMLImageElement | null> {
    if (!source) return Promise.resolve(null);
    const base = new URL(document.baseURI);
    let url: URL;
    try { url = new URL(source, base); }
    catch { return Promise.resolve(null); }
    const packaged = ["tauri:", "file:"].includes(url.protocol) && url.protocol === base.protocol && url.host === base.host;
    if (!packaged && !["http:", "https:", "blob:", "data:"].includes(url.protocol)) return Promise.resolve(null);
    const existing = this.images.get(url.href);
    if (existing) {
      this.images.delete(url.href);
      this.images.set(url.href, existing);
      return existing.result;
    }
    if (this.images.size >= 32) {
      const oldest = this.images.keys().next().value;
      if (oldest !== undefined) {
        this.images.get(oldest)?.cancel();
        this.images.delete(oldest);
      }
    }
    const image = new Image();
    if ((url.protocol === "https:" || url.protocol === "http:") && url.origin !== base.origin) {
      image.crossOrigin = "anonymous";
    }
    let cancel = () => {};
    const result = new Promise<HTMLImageElement | null>((resolve) => {
      // Decode before handing it over: drawing an undecoded HD JPEG would decode it in-frame.
      image.onload = () => { cancel = () => {}; void image.decode().catch(() => {}).then(() => resolve(image)); };
      image.onerror = () => { cancel = () => {}; resolve(null); };
      cancel = () => {
        image.onload = null;
        image.onerror = null;
        image.removeAttribute("src");
        resolve(null);
      };
      image.src = url.href;
    });
    this.images.set(url.href, { result, cancel: () => cancel() });
    return result;
  }

  dispose() {
    for (const image of this.images.values()) image.cancel();
    this.images.clear();
  }
}
