#!/usr/bin/env bash
# Standard Flatpak build: flatpak-builder compiles the app from source
# inside the SDK sandbox (org.freedesktop.Sdk 26.08 + rust-stable extension,
# Rust 1.100.1), fully offline against the vendored cargo sources recorded
# in the manifest. No prebuilt host binary is staged anymore, so the result
# always matches the runtime's glibc and is reproducible from the manifest
# + Cargo.lock alone.
#
# The canonical manifest (packaging/flatpak/*.json) references the app with
# a `dir` source at the repo root. For a build we stage a clean copy of the
# tree (no target/, dist/, .git/) and point a manifest copy at it; the
# AetherPak sync in neural-smith/flatpak-repo rewrites that same entry to
# the pinned release tarball for published builds.
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
OUT="${RPC_DIST_DIR:-${ROOT}/dist}"
ID=org.neural_smith.PrintCreator
VER="$(sed -n 's/^version = "\([^"]*\)"/\1/p' "$ROOT/Cargo.toml" | head -1)"
ARCH="$(uname -m)"
STAGE="$OUT/.flatpak-work"
REPO="$OUT/flatpak-repo"
for c in flatpak flatpak-builder python3 rsync; do
  command -v "$c" >/dev/null || { echo "Missing $c" >&2; exit 1; }
done

rm -rf "$STAGE"
mkdir -p "$STAGE/source" "$OUT/packages"
rsync -a \
  --exclude target --exclude dist --exclude .git \
  --exclude .flatpak-builder --exclude .flatpak-builder-cache \
  --exclude 'ai-memory.db*' \
  "$ROOT/" "$STAGE/source/"

# Staged manifest copy: point the app's dir source at the clean tree.
python3 - "$ROOT" "$STAGE" <<'PY'
import json, pathlib, sys
root, stage = pathlib.Path(sys.argv[1]), pathlib.Path(sys.argv[2])
manifest = json.loads((root / "packaging/flatpak/org.neural_smith.PrintCreator.json").read_text())
sources = manifest["modules"][0]["sources"]
first = sources[0]
assert first.get("type") == "dir" and first.get("path") == "../..", first
sources[0] = {"type": "dir", "path": "source"}
(stage / "manifest.json").write_text(json.dumps(manifest, indent=1) + "\n")
PY

flatpak-builder --user --install-deps-from=flathub --force-clean \
  --repo="$REPO" "$STAGE/build" "$STAGE/manifest.json"
flatpak build-update-repo "$REPO"
BUNDLE="$OUT/packages/PrintCreator-${VER}-${ARCH}.flatpak"
rm -f -- "$BUNDLE"
flatpak build-bundle "$REPO" "$BUNDLE" "$ID" stable
[[ -s "$BUNDLE" ]] || { echo 'Flatpak bundle was not created.' >&2; exit 1; }
echo "Created: $BUNDLE"

# Optional isolated-install smoke test (used in CI): install the bundle
# into a throwaway Flatpak home and run the CLI entry point. This catches
# loader/glibc and sandbox-startup breaks before publishing. It never
# touches the developer's real Flatpak installation.
if [[ "${RPC_FLATPAK_SMOKE_TEST:-0}" == 1 ]]; then
  SMOKE_HOME="$(mktemp -d)"
  trap 'rm -rf "$SMOKE_HOME"' EXIT
  # The isolated home has no remotes yet: register Flathub and install the
  # pinned runtime first, otherwise the bundle install cannot resolve it
  # (the default user installation's runtime is invisible under XDG_DATA_HOME).
  RUNTIME_VERSION="$(python3 -c 'import json,sys; print(json.load(open(sys.argv[1]))["runtime-version"])' "$STAGE/manifest.json")"
  export XDG_DATA_HOME="$SMOKE_HOME"
  flatpak --user remote-add --if-not-exists flathub https://dl.flathub.org/repo/flathub.flatpakrepo
  flatpak install --user --noninteractive -y flathub "org.freedesktop.Platform//${RUNTIME_VERSION}" >/dev/null
  flatpak install --user --noninteractive -y "$BUNDLE" >/dev/null
  flatpak run --user "$ID" --version
  echo "Flatpak smoke test passed (isolated install in $SMOKE_HOME)."
fi
