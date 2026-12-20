"""Contract tests for the PO-based translation catalogs.

The PO files are the translator-facing source of truth; build.rs compiles
them. These tests keep all locales valid and in sync with the code so a
new language (or a translated string) cannot silently break the build or
lose placeholders.
"""
import pathlib
import re
import subprocess
import sys
import unittest

ROOT = pathlib.Path(__file__).resolve().parent.parent
LOCALES = ROOT / "locales"
PLACEHOLDER = re.compile(r"\{([a-zA-Z_][a-zA-Z0-9_]*)\}")


def po_entries(path):
    """Yield (msgid, [msgstr...], fuzzy) for one PO file."""
    text = path.read_text()
    for block in text.split("\n\n"):
        msgid = None
        msgstr = []
        fuzzy = False
        for line in block.splitlines():
            line = line.strip()
            if line.startswith("#,") and "fuzzy" in line:
                fuzzy = True
            elif line.startswith('msgid "'):
                msgid = line[len('msgid '):].strip('"')
            elif line.startswith('msgstr "') or line.startswith('msgstr['):
                msgstr.append(line.split(' ', 1)[1].strip('"') if ' ' in line else "")
        if msgid:
            yield msgid, msgstr, fuzzy


class I18nCatalogTests(unittest.TestCase):
    def test_catalogs_are_in_sync_with_the_source(self):
        result = subprocess.run(
            [sys.executable, str(ROOT / "scripts/i18n-extract.py"), "--check"],
            cwd=ROOT, capture_output=True, text=True,
        )
        self.assertEqual(result.returncode, 0,
                         result.stdout + result.stderr +
                         "\nRun: python3 scripts/i18n-extract.py")

    def test_every_locale_is_valid_and_utf8(self):
        locales = sorted(LOCALES.glob("*.po"))
        self.assertGreaterEqual(len(locales), 2, "expected en.po and pt_BR.po")
        stems = {p.stem for p in locales}
        self.assertIn("en", stems)
        self.assertIn("pt_BR", stems)
        for po in locales:
            header = po.read_text().split("\n\n")[0]
            self.assertIn("charset=UTF-8", header, po)
            self.assertIn("Plural-Forms:", header, po)

    def test_portuguese_has_no_fuzzy_entries_and_keeps_placeholders(self):
        for po in (LOCALES / "pt_BR.po", LOCALES / "en.po"):
            for msgid, msgstr, fuzzy in po_entries(po):
                if msgid == "":
                    continue
                self.assertFalse(fuzzy, f"fuzzy entry shipped in {po.name}: {msgid}")
                for form in msgstr:
                    if not form:
                        continue  # falls back to English by design
                    self.assertEqual(
                        sorted(PLACEHOLDER.findall(msgid)),
                        sorted(PLACEHOLDER.findall(form)),
                        f"placeholder mismatch for {msgid!r} in {po.name}: {form!r}",
                    )

    def test_portuguese_is_fully_translated(self):
        untranslated = [
            msgid for msgid, msgstr, _ in po_entries(LOCALES / "pt_BR.po")
            if msgid and not all(msgstr)
        ]
        self.assertEqual(untranslated, [], "untranslated pt_BR entries")


if __name__ == "__main__":
    unittest.main()
