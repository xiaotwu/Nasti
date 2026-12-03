# AGENTS.md — `nasti-ui` (rebuilt desktop interface)

Svelte 5 + TypeScript interface for the Nasti desktop host (rebuilt 2026-12; it replaced the earlier `prism-glass-ui`).

## Sources of truth

- Design: the maintainer's design decisions (the 2026-11-16 design and the rebuild decision log, kept locally and not published). Ask the maintainer before changing an approved design.
- Wire contract: `contracts/ipc-commands.ts` (read-only from here). 3D scene: `contracts/scene-bridge.ts`.

## Rules

- Colors, sizes, radii and durations come from `src/theme/tokens.css` only. No raw values in components.
- Warm gold (`--selected`) means selected. Emerald (`--playing`) means currently playing and nothing else.
- Every screen ships light and dark together and is reviewed in both.
- Copy goes through `t(zh, en)`; Chinese is primary.
- Global shortcuts never fire while focus is in a text field or slider.
- `vite.config.ts` serves `assets/foundry-art/` only, at `/foundry-art/`. Never widen it to `assets/`: that folder also holds local-only media.
- Browser preview data lives in `fixtures/` and must stay public-domain with generated covers.

## Layout

```
src/app/         shell: top bar (D4·B), player (D4·Z), bottom sides, shortcuts, actions
src/pages/       one folder per page
src/components/  shared controls
src/state/       account, library, playback, ui — one file each
src/ipc/         Backend interface; desktop (Tauri) and preview (mock) implementations
src/theme/       tokens and theme preference
fixtures/        mock YouTube library for the browser preview
```

## Verify

```bash
pnpm --filter @nasti/nasti-ui check
pnpm --filter @nasti/nasti-ui test    # shortcut bindings + Vitest state tests (tests/, fake host)
pnpm --filter @nasti/nasti-ui build
```

Then review in the browser preview (`pnpm --filter @nasti/nasti-ui dev`, port 1430) in light and dark, signed in and signed out.
