#!/usr/bin/env bash
# Browser build: GPUI Web needs a pinned nightly (the web-threads backend
# uses nightly-only target features) and a wasm-bindgen CLI matching the
# version locked in Cargo.lock. Desktop builds stay on stable.
set -euo pipefail
cd "$(dirname "$0")/.."
command -v cargo >/dev/null || { echo 'Cargo is required to build WebAssembly' >&2; exit 1; }
export RUSTUP_TOOLCHAIN="${WASM_TOOLCHAIN:-nightly-2026-10-31}"
rustup target add wasm32-unknown-unknown
if [[ ! -f Cargo.lock ]]; then cargo generate-lockfile; fi

LOCKED_WASM_BINDGEN="$(python3 - <<'PY'
import re
txt = open("Cargo.lock").read()
m = re.search(r'\[\[package\]\]\nname = "wasm-bindgen"\nversion = "([^"]+)"', txt)
print(m.group(1) if m else "")
PY
)"
if [[ -z "$LOCKED_WASM_BINDGEN" ]]; then
  echo 'Could not find wasm-bindgen version in Cargo.lock' >&2; exit 1
fi
if ! command -v wasm-bindgen >/dev/null || [[ "$(wasm-bindgen --version)" != *"wasm-bindgen $LOCKED_WASM_BINDGEN"* ]]; then
  echo "Installing wasm-bindgen-cli $LOCKED_WASM_BINDGEN (must match Cargo.lock)..."
  cargo install wasm-bindgen-cli --version "$LOCKED_WASM_BINDGEN" --locked --force
fi

# --lib: the CLI binary (clap) is native-only and never built for wasm.
# CARGO_PROFILE_RELEASE_STRIP=false: the shared release profile strips the
# wasm target-features section, which wasm-bindgen needs to detect
# bulk-memory/atomics support in the output module.
CARGO_PROFILE_RELEASE_STRIP=false cargo build --release --target wasm32-unknown-unknown --lib \
  --no-default-features --features web --locked

mkdir -p target/wasm-bindgen
wasm-bindgen --target web --no-typescript \
  --out-dir target/wasm-bindgen --out-name print_creator \
  target/wasm32-unknown-unknown/release/print_creator.wasm

mkdir -p dist/web/app/pkg dist/web/app/assets/icons
cp -a web/site/. dist/web/app/
cp target/wasm-bindgen/print_creator.js target/wasm-bindgen/print_creator_bg.wasm dist/web/app/pkg/
cp assets/icons/org.neural_smith.PrintCreator-256.png dist/web/app/icon.png

# GPUI Web fetches icons on demand from <app>/assets/icons/*.svg. Ship only
# the default component bundle plus the app's extra icons (the same set the
# desktop binary embeds via AppAssets in src/gui/mod.rs), not all 1,830.
ICON_SRC="$(find "${CARGO_HOME:-$HOME/.cargo}/registry/src" -maxdepth 4 -type d -path '*gpui-kit-assets-*/assets/icons' 2>/dev/null | sort | tail -1)"
if [[ -z "$ICON_SRC" ]]; then
  echo 'gpui-kit-assets icons not found under ~/.cargo/registry/src; run cargo fetch first' >&2; exit 1
fi
rm -rf dist/web/app/assets/icons
mkdir -p dist/web/app/assets/icons
while IFS= read -r icon_line; do
  cp "$ICON_SRC/$(basename "$icon_line")" dist/web/app/assets/icons/
done < "$(dirname "$ICON_SRC")/../default-icons.txt"
for extra in download.svg image-plus.svg printer.svg rotate-ccw.svg save.svg x.svg; do
  cp "$ICON_SRC/$extra" dist/web/app/assets/icons/
done

# The web app lives below /app/, not over the existing Flatpak OSTree root.
test -s dist/web/app/pkg/print_creator_bg.wasm
test -s dist/web/app/index.html
test -s dist/web/app/assets/icons/plus.svg
printf 'Built web app in dist/web/app/\nServe dist/web with an HTTP server (not file://).\n'
