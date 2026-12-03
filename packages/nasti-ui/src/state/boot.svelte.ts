// Startup animation (design §8): plays on cold start and on replay from Settings. Esc skips at
// any point. With reduced motion it is a 120 ms fade from the theme colour instead.
import { tick } from "svelte";

class Boot {
  /** The boot screen is up (the shell underneath is inert). */
  active = $state(true);
  /** Set once the first (cold-start) boot has ended; the 3D archive initialises after it. */
  finished = $state(false);
  /** Each play gets a new key, so the component restarts its CSS animation from zero. */
  run = $state(0);
  private returnFocus: HTMLElement | null = null;

  /** Settings → Replay. Focus goes back to `from` when it ends or is skipped. */
  replay(from: HTMLElement | null): void {
    if (this.active) return;
    this.returnFocus = from;
    this.run += 1;
    this.active = true;
  }

  /** Ends the boot now: the animation finished, or Esc / Skip. */
  end(): void {
    if (!this.active) return;
    this.active = false;
    this.finished = true;
    const focus = this.returnFocus;
    this.returnFocus = null;
    // After the DOM update: until then the shell is still inert and cannot take focus.
    if (focus) void tick().then(() => focus.focus({ preventScroll: true }));
  }
}

export const boot = new Boot();
