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

# Scaffold a new Standalone Game Crate from crates/_template-standalone-game,
# normalizing <name> to a kebab-case crate name and registering it as a
# workspace member. Never touches an existing crates/<name>.
new-game name:
    #!/usr/bin/env bash
    set -euo pipefail
    slug=$(echo "{{name}}" | tr '[:upper:]' '[:lower:]' | sed -E 's/[^a-z0-9]+/-/g; s/^-+//; s/-+$//')
    if [[ ! "$slug" =~ ^[a-z][a-z0-9-]*$ ]]; then
        echo "just: '{{name}}' does not normalize to a valid crate name (got '$slug')" >&2
        exit 1
    fi
    dest="crates/$slug"
    if [ -e "$dest" ]; then
        echo "just: $dest already exists" >&2
        exit 1
    fi

    tmp=$(mktemp -d)
    trap 'rm -rf "$tmp"' EXIT
    cp -r crates/_template-standalone-game/. "$tmp/"

    title=$(echo "$slug" | awk -F- '{ for (i = 1; i <= NF; i++) $i = toupper(substr($i, 1, 1)) substr($i, 2) } 1' OFS=' ')

    sed -i.bak "s/^name = \"template-standalone-game\"/name = \"$slug\"/" "$tmp/Cargo.toml"
    sed -i.bak "s/Standalone Game Template/$title/" "$tmp/index.html"
    sed -i.bak "s/Standalone Game Template/$title/" "$tmp/src/main.rs"
    rm -f "$tmp/Cargo.toml.bak" "$tmp/index.html.bak" "$tmp/src/main.rs.bak"

    mv "$tmp" "$dest"

    awk -v ins="    \"crates/$slug\"," '
        /"crates\/_template-standalone-game",/ { print ins }
        { print }
    ' Cargo.toml > Cargo.toml.new
    mv Cargo.toml.new Cargo.toml

    sed -i.bak "s#^default-members = \[\(.*\)\]#default-members = [\1, \"crates/$slug\"]#" Cargo.toml
    rm -f Cargo.toml.bak

    echo "Created $dest (registered as workspace member \"crates/$slug\")"
