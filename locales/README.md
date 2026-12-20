# Translations

Standard gettext PO files. Any gettext tool works: Weblate, Poedit,
Lokalize, `msgmerge`, `msgcat`.

## Adding a language

1. Copy `en.po` to `<language>.po` (POSIX name, e.g. `de.po`, `pt_BR.po`,
   `zh_CN.po`).
2. Fill the header: `Language:`, `Language-Team:`, `Plural-Forms:` (take
   the formula from
   https://www.gnu.org/software/gettext/manual/html_node/Plural-forms.html).
3. Add a native display name to `languages.toml`:
   ```toml
   [de]
   name = "Deutsch"
   ```
4. Translate the `msgstr` values (leave a string empty to fall back to
   English while you work).
5. Run `python3 scripts/i18n-extract.py` to refresh references, then
   build/test: `cargo test --all-features`.

That is all: `build.rs` discovers every `*.po` at build time and the
language picker lists them automatically. No Rust code changes.

## Rules for translators

- Keep placeholders like `{count}` or `{name}` exactly as they are
  (you may move them within the sentence).
- `msgid_plural` entries need one `msgstr[N]` per plural form declared by
  `Plural-Forms` (`nplurals`).
- Do not translate technical identifiers: `A4`, `PDF`, `JPEG`, `CUPS`,
  `DPI`, `EXIF`, file names, `{exif:Make}`-style tokens.
- Keep labels short; the UI is a dense desktop tool and buttons are
  narrow.
- Mark work in progress with `#, fuzzy` so it falls back to English
  instead of showing a half-finished string.

## How strings get into the catalogs

`scripts/i18n-extract.py` scans `src/**/*.rs` for `tr!("…")`,
`trf!("…", name = value)` and `trn!("…", "…", n)` and syncs
`messages.pot` and every PO file (existing translations are preserved).
Run it after adding or changing UI strings; CI fails when the files are
out of date.

## Where translations are stored at runtime

Nothing is loaded from disk at runtime: all catalogs are compiled into
the binary at build time. The user's *language choice* is stored in
`$XDG_CONFIG_HOME/fp-print-creator/settings.json` (Flatpak: the app data
dir) or browser `localStorage`.
