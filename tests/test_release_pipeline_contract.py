"""CI packaging contract: source OSTree and standalone executable are transferred."""
from pathlib import Path
import unittest

ROOT = Path(__file__).resolve().parents[1]

class ReleasePipelineContractTest(unittest.TestCase):
    def test_release_uploads_standalone_and_attests_all_outputs(self):
        rust = (ROOT / '.github/workflows/rust.yml').read_text()
        release = (ROOT / '.github/workflows/release.yml').read_text()
        combined = (ROOT / 'scripts/build-all.sh').read_text()
        standalone = (ROOT / 'scripts/build-standalone.sh').read_text()
        self.assertIn('build-standalone.sh', combined)
        self.assertIn('dist/packages/*-linux', rust)
        self.assertIn('sha256sum -- *.flatpak *.AppImage *-linux > "SHA256SUMS-$(uname -m)"', rust)
        self.assertIn("subject-path: 'dist/packages/*'", rust)
        self.assertIn('dist/packages/*-linux dist/packages/SHA256SUMS', release)
        self.assertIn('"$OUT/.standalone-work/upx" --best --lzma "$BIN"', standalone)
        self.assertIn('notify-flatpak-repo', release)
        self.assertIn('repository_dispatch', release)

if __name__ == '__main__':
    unittest.main()
