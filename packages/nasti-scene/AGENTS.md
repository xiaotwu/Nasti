# AGENTS.md — `nasti-scene` (3D archive)

Three.js scene behind every page: the home archive, the extracted cassette on the detail page,
and the 360° viewer. The interface drives it through `contracts/scene-bridge.ts`.

## Contents

```
src/index.ts             scene controller: modes, camera, input, frame loop, hover reporting
src/home-view.ts          how the home archive is seen and dragged: the desktop's values and the phone's (D29)
src/archive-layout.ts    archive grid: columns are playlists, cassettes are tracks
src/archive-renderer.ts  instanced cassettes; label atlas updated tile by tile
src/cassette-study.ts    detail cassette and its six-group disassembly (design §12)
src/cassette-artwork.ts  palettes and archive labels (layered, decision D11)
src/cover-art.ts         cover sources and letterbox cropping, shared with the interface
src/quality.ts           quality presets
```

## Rules

- The cassette model and visuals are approved assets (`docs/RELEASE_FIDELITY_SHA256SUMS`).
- Stop drawing frames when the scene is covered (`setPowerSavingPaused`).

## Verify

```bash
pnpm --filter @nasti/nasti-scene test
```
