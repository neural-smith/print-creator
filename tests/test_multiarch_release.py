"""Release contract: exactly one native release build per architecture."""
from pathlib import Path
import unittest
ROOT = Path(__file__).resolve().parents[1]
class MultiarchContract(unittest.TestCase):
    def test_two_native_runners_and_no_cross_build(self):
        ci = (ROOT/'.github/workflows/rust.yml').read_text()
        self.assertIn('ubuntu-24.04-arm', ci)
        self.assertIn('{arch: x86_64, runner: ubuntu-24.04}', ci)
        self.assertIn('{arch: aarch64, runner: ubuntu-24.04-arm}', ci)
        self.assertEqual(ci.count('bash ./scripts/build-all.sh'), 1)
        self.assertNotIn('flatpak-ostree', ci)
        self.assertIn('RPC_FLATPAK_SMOKE_TEST', ci)
        self.assertIn('SHA256SUMS-$(uname -m)', ci)
    def test_publisher_notifies_flatpak_repo(self):
        release = (ROOT/'.github/workflows/release.yml').read_text()
        self.assertIn('pattern: print-creator-linux-*',release)
        self.assertIn('notify-flatpak-repo', release)
        self.assertIn('repository_dispatch', release)
        self.assertIn('SHA256SUMS-aarch64',release)
        self.assertIn('SHA256SUMS-x86_64',release)
        # Pages/OSTree publishing lives in neural-smith/flatpak-repo
        # (AetherPak); this repo only dispatches the release tag.
        self.assertFalse((ROOT/'scripts/update-flatpak-pages.sh').exists())
        self.assertIn('steps.hashes.outputs.tag', release)
    def test_arm_native_packaging_and_upx(self):
        for name in ['build-appimage.sh','prepare-upx.sh']:
            self.assertIn('aarch64', (ROOT/'scripts'/name).read_text())
        self.assertIn('ensure_native_binary "$ROOT"', (ROOT/'scripts/build-all.sh').read_text())
if __name__ == '__main__': unittest.main()
