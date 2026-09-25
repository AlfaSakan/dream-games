# Standalone Games use Bevy, targeting WebAssembly, alongside the existing Authoritative Game pattern

The workspace previously contained only Authoritative Games (air-hockey, blackjack), where the Rust server owns simulation state and an external frontend renders it. We're adding a second, deliberately different pattern — Standalone Games — where a single Rust client owns both simulation and rendering, single-player only for now. We chose Bevy over macroquad despite its heavier compile times and more involved wasm build, because its ECS gives a natural foundation for adding networking/prediction later without a rewrite. WebAssembly/browser is a hard target (not native-only) so Standalone Games can ship through the same web delivery as the existing games; the wasm build is produced with Trunk, while day-to-day development runs a native binary (via a `dynamic_linking` dev feature) for fast iteration.

## Considered Options

- **macroquad**: simpler, much lighter wasm builds, but no built-in ECS — networking/multiplayer would require bolting on structure later.
- **ggez**: no official wasm support, ruled out immediately given the hard wasm requirement.
- **Ports of existing games to Bevy**: rejected — Authoritative Games remain server-authoritative permanently; there is no plan to migrate them to the Standalone pattern.

## Consequences

- `crates/shared` (the Protocol Crate) stays scoped to Authoritative Games; Standalone Games get their own protocol types if/when networking is added, rather than depending on it.
- New Standalone Game crates are expected to accept Bevy's heavier wasm compile/build times as a standing cost of the ECS-first choice.
