"""Static contract checks for the Flatpak repository notification workflow."""
from pathlib import Path
import unittest

ROOT = Path(__file__).resolve().parents[1]


class TestSigningWorkflow(unittest.TestCase):
    def test_flatpak_repo_pat_is_configured(self):
        workflow = (ROOT / ".github/workflows/release.yml").read_text()
        self.assertIn("secrets.FLATPAK_REPO_PAT }}", workflow)
        self.assertIn("repository_dispatch", workflow)
        self.assertIn("update-aetherpak", workflow)

    def test_signing_is_owned_by_flatpak_repo_not_this_repo(self):
        # AetherPak signs in neural-smith/flatpak-repo (AETHERPAK_GPG_KEY);
        # this repo must not carry a second Flatpak signing path.
        for workflow in ("release.yml", "rust.yml"):
            text = (ROOT / ".github/workflows" / workflow).read_text()
            self.assertNotIn("FLATPAK_SIGNING_KEY", text, workflow)
        self.assertFalse((ROOT / "scripts/import-flatpak-signing-key.sh").exists())
        # The dispatch carries the release tag so flatpak-repo can fetch
        # the canonical manifest at exactly that revision.
        release = (ROOT / ".github/workflows/release.yml").read_text()
        self.assertIn("steps.hashes.outputs.tag", release)


if __name__ == "__main__":
    unittest.main()
