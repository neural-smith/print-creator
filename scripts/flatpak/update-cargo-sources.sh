#!/usr/bin/env bash
# Regenerate the committed Flatpak manifest's cargo sources from Cargo.lock.
#
# The canonical manifest is packaging/flatpak/manifest.template.json with a
# "__CARGO_SOURCES__" placeholder in the app module's sources. This script
# runs flatpak-cargo-generator over Cargo.lock and merges the result into
# packaging/flatpak/org.neural_smith.PrintCreator.json. Run it whenever
# Cargo.lock changes (dependency updates/rebuilds), then commit both files.
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
cd "$ROOT"

if ! command -v flatpak-cargo-generator >/dev/null; then
  echo "Installing flatpak-cargo-generator (pinned)..."
  python3 -m pip install --user "flatpak-cargo-generator==0.1.5"
fi

TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT
flatpak-cargo-generator Cargo.lock -o "$TMP/cargo-sources.json"

python3 - "$ROOT" "$TMP/cargo-sources.json" <<'PY'
import json, pathlib, sys
root = pathlib.Path(sys.argv[1])
generated = json.loads(pathlib.Path(sys.argv[2]).read_text())
template = json.loads((root / "packaging/flatpak/manifest.template.json").read_text())
sources = template["modules"][0]["sources"]
assert sources[-1] == "__CARGO_SOURCES__", "template placeholder missing"
template["modules"][0]["sources"] = sources[:-1] + generated
out = root / "packaging/flatpak/org.neural_smith.PrintCreator.json"
out.write_text(json.dumps(template, indent=1) + "\n")
print(f"wrote {out} ({len(generated)} cargo sources)")
PY
