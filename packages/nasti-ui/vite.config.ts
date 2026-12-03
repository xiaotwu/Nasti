import { defineConfig, type Plugin } from "vite";
import { svelte } from "@sveltejs/vite-plugin-svelte";
import { fileURLToPath } from "node:url";
import { cpSync, createReadStream, existsSync, statSync } from "node:fs";
import { extname, join, normalize, sep } from "node:path";

// Approved art lives in assets/foundry-art and is addressed as /foundry-art/... (the 3D package
// loads its cassette model from there too). Only that folder is public. The rest of assets/
// holds local-only media that must never reach a build.
const artRoot = fileURLToPath(new URL("../../assets/foundry-art/", import.meta.url));
const types: Record<string, string> = {
  ".png": "image/png", ".jpg": "image/jpeg", ".webp": "image/webp", ".svg": "image/svg+xml",
  ".glb": "model/gltf-binary", ".json": "application/json", ".ttf": "font/ttf", ".woff2": "font/woff2",
};

function foundryArt(): Plugin {
  return {
    name: "nasti-foundry-art",
    configureServer(server) {
      server.middlewares.use("/foundry-art", (request, response, next) => {
        const path = normalize(join(artRoot, decodeURIComponent((request.url ?? "/").split("?")[0])));
        if (!path.startsWith(artRoot.endsWith(sep) ? artRoot : artRoot + sep) || !existsSync(path) || !statSync(path).isFile()) return next();
        response.setHeader("Content-Type", types[extname(path).toLowerCase()] ?? "application/octet-stream");
        createReadStream(path).pipe(response);
      });
    },
    writeBundle(options) {
      cpSync(artRoot, join(options.dir!, "foundry-art"), { recursive: true });
    },
  };
}

export default defineConfig({
  base: "./",
  plugins: [svelte(), foundryArt()],
  publicDir: false,
  server: { host: "127.0.0.1", port: 1430, strictPort: true },
  build: { target: "safari16" },
});
