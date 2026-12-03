// Progressive list rendering: a long list (hundreds of tracks) is built over several frames
// instead of in one, so opening it does not stall a frame. Rows below the fold fill in long
// before they can be scrolled to; nothing changes visually.

import { untrack } from "svelte";

const FIRST = 48;
const STEP = 96;

/**
 * How many rows to render now. Starts at `FIRST` (or `minimum()`, when a row further down must
 * exist at once, e.g. one to scroll to), then grows by `STEP` per frame until `size()`.
 * Starts over only when `identity()` changes (another playlist), not when the same list is
 * refreshed after an edit, so a deep scroll position is kept. Call during component setup.
 */
export function progressiveCount(identity: () => string, size: () => number, minimum: () => number = () => 0) {
  let count = $state(FIRST);
  let building = false;
  $effect(() => {
    identity();
    count = Math.max(FIRST, untrack(minimum));
    building = true;
    let frame = 0;
    const grow = () => {
      if (count >= untrack(size)) { building = false; return; }
      count += STEP;
      frame = requestAnimationFrame(grow);
    };
    frame = requestAnimationFrame(grow);
    return () => cancelAnimationFrame(frame);
  });
  // Once built, a list that grows (a track added) shows its new rows at once.
  $effect(() => {
    const total = size();
    if (!building) untrack(() => { if (count < total) count = total; });
  });
  return { get value() { return count; } };
}
