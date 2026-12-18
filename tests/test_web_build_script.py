"""Run the WebAssembly packaging shell script with mocked cargo tools.

Verifies the GPUI web build boundary (pinned nightly + wasm-bindgen)
without requiring a Rust toolchain in the test environment.
"""
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import unittest

ROOT = Path(__file__).resolve().parent.parent


class WebBuildScriptTests(unittest.TestCase):
    def test_build_web_uses_cargo_and_wasm_bindgen(self):
        with tempfile.TemporaryDirectory() as work:
            root = Path(work)
            (root / "scripts").mkdir()
            (root / "web/site").mkdir(parents=True)
            (root / "assets/icons").mkdir(parents=True)
            (root / "fake-bin").mkdir()
            shutil.copy2(ROOT / "scripts/build-web.sh", root / "scripts/build-web.sh")
            (root / "Cargo.lock").write_text(
                '[[package]]\nname = "wasm-bindgen"\nversion = "0.2.130"\n'
            )
            (root / "web/site/index.html").write_text("<!doctype html><title>Print Creator</title>")
            (root / "assets/icons/org.neural_smith.PrintCreator-256.png").write_bytes(b"icon")

            cargo = root / "fake-bin/cargo"
            cargo.write_text("""#!/usr/bin/env bash
set -euo pipefail
printf '%s\\n' "$@" >> "$CARGO_ARGS"
printf 'STRIP=%s\\n' "${CARGO_PROFILE_RELEASE_STRIP:-unset}" >> "$CARGO_ARGS"
if [[ "${1:-}" == "build" ]]; then
  mkdir -p target/wasm32-unknown-unknown/release
  printf 'fake wasm' > target/wasm32-unknown-unknown/release/print_creator.wasm
fi
exit 0
""")
            cargo.chmod(0o755)
            rustup = root / "fake-bin/rustup"
            rustup.write_text("#!/usr/bin/env bash\nexit 0\n")
            rustup.chmod(0o755)
            wasm_bindgen = root / "fake-bin/wasm-bindgen"
            wasm_bindgen.write_text("""#!/usr/bin/env bash
set -euo pipefail
if [[ "${1:-}" == "--version" ]]; then
  echo "wasm-bindgen 0.2.130"
  exit 0
fi
out_dir=""
prev=""
for arg in "$@"; do
  if [[ "$prev" == "--out-dir" ]]; then out_dir="$arg"; fi
  prev="$arg"
done
mkdir -p "$out_dir"
printf 'export default function init() {}\\n' > "$out_dir/print_creator.js"
printf 'fake wasm output' > "$out_dir/print_creator_bg.wasm"
""")
            wasm_bindgen.chmod(0o755)

            icons = root / "cargo-home/registry/src/index.crates.io-x/gpui-kit-assets-1.0.0/assets/icons"
            icons.mkdir(parents=True)
            (root / "cargo-home/registry/src/index.crates.io-x/gpui-kit-assets-1.0.0/default-icons.txt").write_text(
                "icons/plus.svg\nicons/check.svg\n"
            )
            for name in ["plus.svg", "check.svg", "download.svg", "image-plus.svg",
                         "printer.svg", "rotate-ccw.svg", "save.svg", "x.svg"]:
                (icons / name).write_text("<svg/>")

            env = os.environ.copy()
            env["PATH"] = f"{root / 'fake-bin'}:{env['PATH']}"
            env["CARGO_ARGS"] = str(root / "cargo-args.txt")
            env["CARGO_HOME"] = str(root / "cargo-home")
            result = subprocess.run(
                ["bash", str(root / "scripts/build-web.sh")], cwd=root,
                env=env, capture_output=True, text=True,
            )
            self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
            cargo_args = (root / "cargo-args.txt").read_text()
            self.assertIn("build", cargo_args)
            self.assertIn("wasm32-unknown-unknown", cargo_args)
            self.assertIn("--features", cargo_args)
            self.assertIn("--locked", cargo_args)
            self.assertIn("STRIP=false", cargo_args)
            self.assertTrue((root / "dist/web/app/pkg/print_creator_bg.wasm").is_file())
            self.assertTrue((root / "dist/web/app/pkg/print_creator.js").is_file())
            self.assertTrue((root / "dist/web/app/index.html").is_file())
            self.assertTrue((root / "dist/web/app/icon.png").is_file())
            self.assertTrue((root / "dist/web/app/assets/icons/plus.svg").is_file())


if __name__ == "__main__":
    unittest.main()
