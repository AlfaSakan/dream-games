# Rust Skills - Claude Instructions

## CRITICAL: Negotiation Protocol Check (BEFORE ANY SKILL)

**STOP! Before loading ANY skill, check if negotiation is required:**

| Query Contains | Action |
|----------------|--------|
| "比较", "对比", "compare", "vs", "versus", "区别", "difference" | **MUST invoke rust-router FIRST** |
| "最佳实践", "best practice", "推荐", "recommend" | **MUST invoke rust-router FIRST** |
| Domain keyword + error (e.g., "交易系统 E0382", "web API Send") | **MUST invoke rust-router FIRST** |
| Two or more technologies (e.g., "tokio 和 async-std") | **MUST invoke rust-router FIRST** |

**When negotiation is required, your response MUST include:**

```markdown
## Negotiation Analysis

**Query Type:** [Comparative | Cross-domain | Synthesis | Ambiguous]
**Negotiation:** Enabled

### Source Assessment
[For each information source:]
- **Confidence:** HIGH | MEDIUM | LOW | UNCERTAIN
- **Gaps:** [What's missing]
- **Coverage:** [X]%

## Synthesized Answer
[Your answer]

**Overall Confidence:** [Level]
**Disclosed Gaps:** [What user should know is missing]
```

**DO NOT skip directly to tokio-basics, ratatui-*, or other specialized skills for comparison queries!**

---

## CRITICAL: Rust-Router First

**For ANY Rust-related question, ALWAYS invoke `rust-router` skill FIRST.**

This is NON-NEGOTIABLE. Do NOT:
- Use WebSearch for Rust questions
- Answer from memory without invoking skill
- Skip to specialized skills without checking router

### What Triggers Rust-Router?

ANY question containing:
- Rust, cargo, crate, rustc, Cargo.toml
- Question words + Rust context
- Error codes: E0XXX
- Code writing requests in Rust
- ANY question while in a Rust project (*.rs, Cargo.toml)

### Workflow

```
User Question
     |
[1] Invoke: Skill(rust-router)
     |
[2] Read rust-router content -> Identify category (m01-m15, etc.)
     |
[3] Invoke specialized skill if needed (e.g., m01-ownership)
     |
[4] Answer based on skill knowledge
```

## Routing Table (in rust-router)

| User Intent | Route To |
|-------------|----------|
| ownership/borrow/lifetime/E0382/E0597 | m01-ownership |
| Box/Rc/Arc/smart pointers | m02-resource |
| mut/Cell/RefCell/interior mutability | m03-mutability |
| generic/trait/E0277/E0308 | m04-zero-cost |
| newtype/type state/PhantomData | m05-type-driven |
| Result/Option/error handling/panic | m06-error-handling |
| async/await/concurrency/thread/Send/Sync | m07-concurrency |
| unsafe/FFI/raw pointer | unsafe-checker |
| domain model/DDD | m09-domain |
| performance/benchmark | m10-performance |
| crate/dependency/ecosystem | m11-ecosystem |
| RAII/Drop/resource lifecycle | m12-lifecycle |
| domain error/retry/circuit breaker | m13-domain-error |
| learning Rust/mental model/why | m14-mental-model |
| anti-pattern/code smell/common mistakes | m15-anti-pattern |
| Rust version/crate version/latest features | rust-learner |
| code style/naming/clippy | coding-guidelines |
| tokio related | tokio-* skills |

## Special Cases

### Rust Version / Crate Info
```
User: "What's new in latest Rust" / "tokio latest version"
-> Invoke: rust-learner
-> Use agent: rust-changelog / crate-researcher
-> DO NOT use WebSearch
```

### Writing Rust Code
```
User: "Help me write an async HTTP server"
-> Invoke: rust-router (identify: async + web)
-> Invoke: m07-concurrency + domain-web
-> Check rust-learner for latest patterns
-> Write code
```

### Error Debugging
```
User: "How to fix E0382"
-> Invoke: rust-router (identify: ownership error)
-> Invoke: m01-ownership
-> Explain fix patterns
```

## Agent Priority

After invoking skills, use these agents for live data:

| Need | Agent |
|------|-------|
| Rust release info | rust-changelog |
| Crate version/info | crate-researcher |
| API documentation | docs-researcher |
| Clippy lint details | clippy-researcher |

**Fallback to WebSearch ONLY if all agents fail.**

## Default Project Settings

When creating new Rust projects or Cargo.toml files, use these defaults:

```toml
[package]
edition = "2024"  # ALWAYS use latest stable edition
rust-version = "1.85"  # Minimum supported Rust version

[lints.rust]
unsafe_code = "warn"

[lints.clippy]
all = "warn"
pedantic = "warn"
```

**Rules:**
- ALWAYS use `edition = "2024"` (not 2021 or earlier)
- Include `rust-version` for MSRV clarity
- Enable clippy lints by default

## Agent skills

### Issue tracker

Issues live as GitHub issues in this repo (via the `gh` CLI). See `docs/agents/issue-tracker.md`.

### Domain docs

Single-context: `CONTEXT.md` + `docs/adr/` at the repo root. See `docs/agents/domain.md`.

## Known Issues & Fixes: crypt-crawler (Bevy) resource usage

`crates/crypt-crawler` is a 2D ASCII Classic Roguelike on Bevy 0.16. It went through four rounds of resource-usage debugging; each fix's root cause is non-obvious from the symptom alone, so it's recorded here to avoid re-diagnosing from scratch.

1. **High CPU usage.**
   Root cause: no frame-rate limiter anywhere — `WindowPlugin` never set `present_mode`, and there was no cap on the render/update loop, so Bevy ran `Update` continuously as fast as possible (including while idle on the "You died" screen). Two secondary causes on top: `sync_tile_glyphs` re-stringified the entire tile grid every turn because it gated on `level.is_changed()` (which fires on *any* field change, not just layout changes); and `spawn_floating_damage_text` spawned/despawned a brand-new entity per hit instead of reusing a pool.
   Fix: added `bevy_framepace` (`FramepacePlugin` + `FramepaceSettings { limiter: Limiter::from_framerate(60.0) }`); gated `sync_tile_glyphs` on a `Local<Option<u32>>` compared against a `layout_generation: u32` field on the `Level` resource (bumped only when a brand-new dungeon is generated, not on `step()`); pre-spawned a fixed `FLOATING_TEXT_CAP` pool of hidden `FloatingDamageText` entities and toggled `Visibility` instead of spawn/despawn.

2. **High memory usage (~250MB) after the CPU fix.**
   Root cause: `bevy = "0.16.1"` with no `default-features = false` pulls in Bevy's *entire* default feature set — `bevy_audio` (rodio/cpal), `bevy_gilrs` (gamepad), `bevy_pbr`/`bevy_gltf`/`bevy_scene`/`bevy_animation` (3D/PBR + model loading + skeletal animation), `bevy_ui`/`bevy_picking`/`bevy_a11y` (retained-mode UI + accessibility) — none of which crypt-crawler uses (it only touches `Camera2d`, `Text2d`, solid-color `Sprite`, `Transform`, `Visibility`, `ButtonInput<KeyCode>`). Every one of those subsystems still initializes its own resources/caches at startup even when unused.
   Fix: `bevy = { version = "0.16.1", default-features = false, features = ["bevy_asset", "bevy_winit", "bevy_render", "bevy_core_pipeline", "bevy_sprite", "bevy_text", "default_font", "multi_threaded", "x11"] }`. No code changes needed — `DefaultPlugins` conditionally includes plugins via Bevy's own `#[cfg(feature = ...)]`.

3. **Stutter/jank after adding bevy_framepace.**
   Root cause: `WindowPlugin`'s `Window` defaulted to `PresentMode::AutoVsync`. Once `bevy_framepace` was added, two independent frame-pacing mechanisms fought each other — VSync locking presentation to the display refresh, `bevy_framepace` independently sleeping the main thread to hit 60 FPS — a combination documented as causing jank in the Bevy community/issue tracker.
   Fix: set `present_mode: PresentMode::AutoNoVsync` on the `Window` so `bevy_framepace` is the sole pacing authority. Safe for this game since it's static ASCII content — tearing risk is negligible.

4. **Floating damage-number animation appearing "stuck"/not disappearing, even after the VSync fix.**
   Root cause: `WinitSettings::desktop_app()` (added during fix #1 to save power when unfocused) sets `focused_mode: UpdateMode::Reactive`, **not** `Continuous` — confirmed via `bevy_winit` docs, contrary to the initial assumption when it was added. In `Reactive` mode, the entire `Update` schedule (including `Timer`-driven animation systems like `animate_floating_damage_text`/`tick_damage_flash`) only runs on a `wait` timeout or a new window/device/user event — *even while the window is focused and being played*. Between key presses, per-frame animation timers simply stop ticking, so a damage number freezes instead of drifting/fading over its 0.75s lifetime.
   Fix: replaced `WinitSettings::desktop_app()` with an explicit `WinitSettings { focused_mode: UpdateMode::Continuous, unfocused_mode: UpdateMode::reactive_low_power(Duration::from_millis(100)) }` — keeps the power-saving behavior only when the window is *not* focused, restores full per-frame updates while playing.

**Lesson:** when tuning Bevy's frame-pacing/power-saving knobs (`WinitSettings`, `PresentMode`, frame limiters), verify each one's actual documented behavior rather than assuming from its name — `desktop_app()` sounds like it should keep things smooth while focused, but its `focused_mode` is `Reactive`, which breaks any system that needs to tick every frame (timers, drift/fade animations).
