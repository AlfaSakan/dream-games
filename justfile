set quiet

# Determine whether crates/<game> is a Standalone Game (bevy) or an
# Authoritative Game (axum) by inspecting its own Cargo.toml dependencies —
# not by name or a lookup table.
_pattern game:
    #!/usr/bin/env bash
    set -euo pipefail
    manifest="crates/{{game}}/Cargo.toml"
    if [ ! -f "$manifest" ]; then
        echo "just: no such game crate 'crates/{{game}}'" >&2
        exit 1
    fi
    if grep -qE '^bevy(\.[A-Za-z0-9_-]+)?[[:space:]]*=' "$manifest"; then
        echo standalone
    elif grep -qE '^axum(\.[A-Za-z0-9_-]+)?[[:space:]]*=' "$manifest"; then
        echo authoritative
    else
        echo "just: crates/{{game}}/Cargo.toml depends on neither bevy nor axum" >&2
        exit 1
    fi

# Run a game the way its pattern expects.
run game:
    #!/usr/bin/env bash
    set -euo pipefail
    pattern=$(just _pattern {{game}})
    if [ "$pattern" = standalone ]; then
        just dev {{game}}
    else
        cargo run -p {{game}}
    fi

# Build a game: cargo build for an Authoritative Game, a release Trunk
# wasm/HTML bundle (via the crate's own Trunk.toml) for a Standalone Game.
build game:
    #!/usr/bin/env bash
    set -euo pipefail
    pattern=$(just _pattern {{game}})
    if [ "$pattern" = standalone ]; then
        cd crates/{{game}} && trunk build --release
    else
        cargo build -p {{game}}
    fi

# Fast-iteration dev loop: cargo run for an Authoritative Game, the native
# binary with Bevy dynamic_linking enabled for a Standalone Game.
dev game:
    #!/usr/bin/env bash
    set -euo pipefail
    pattern=$(just _pattern {{game}})
    if [ "$pattern" = standalone ]; then
        cargo run --manifest-path crates/{{game}}/Cargo.toml --features dev
    else
        cargo run -p {{game}}
    fi
