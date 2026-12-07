# Print Creator — KDE-style appearance

This patch reworks **only the egui UI**. It is **Breeze-inspired**, not a Qt or KDE
QStyle integration. Native KDE's exact application style cannot be inherited
by egui without replacing the widget toolkit.

- Compact toolbar and status bar with a subtle border and native-like hierarchy
- Document-viewer-style recessed preview, keeping physical paper guides
- Five bordered settings groups with smaller section titles and sapphire rules
- Consistent 4 px rounded controls, subtle outlines, active slider tracks
- **Catppuccin Mocha Sapphire** (dark) and **Latte Sapphire** (light)
- Existing KDE/XDG Portal theme switching and manual override are retained
- No change to export, print, PDF, cropping, CLI, metadata, Flatpak, AppImage,
  WebAssembly build scripts, release workflows or application ID

## Installing the patch

From the project root, extract the patch archive, then run:

```bash
bash print-creator-kde-style-patch/apply.sh .
```

To validate:

```bash
python3 -m unittest discover -s tests -p 'test_kde_style.py'
cargo check --all-targets --all-features
cargo test --all-features
cargo run --release
```

The application's current Cargo package version is intentionally unchanged.
Use a new version/tag when publishing an immutable release.
