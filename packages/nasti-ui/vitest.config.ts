import { defineConfig } from "vitest/config";
import { svelte } from "@sveltejs/vite-plugin-svelte";

// Interface logic tests: the state modules (Svelte runes) against a fake host, in a DOM-like
// environment for localStorage, timers and matchMedia.
export default defineConfig({
  plugins: [svelte()],
  test: {
    environment: "happy-dom",
    include: ["tests/**/*.test.ts"],
    restoreMocks: true,
  },
});
