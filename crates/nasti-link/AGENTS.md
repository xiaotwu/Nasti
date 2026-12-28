# nasti-link

The link between an iPhone and this Mac on the same network (decision D36): finding, pairing once,
encrypted messages. `lib.rs` says what goes over it, `wire.rs` how keys are agreed on.

- The phone's side is in the iPhone app, which is not published yet. Changing the format breaks the link with it.
  Verify with `cargo test -p nasti-link`.
- Nobody comes in without a yes on both screens. A phone's message is data from outside: whoever acts on
  it (`packages/nasti-ui/src/state/link.svelte.ts`) checks it.
- The desktop turns it on only when asked to in Settings.
