# Print Creator

<p align="center">
  <img src="assets/icons/org.neural_smith.PrintCreator-256.png" width="112" alt="Print Creator application icon">
</p>

**A standalone photo-layout and print-export application for Linux, written in Rust.**
Inspired by digiKam's Print Creator, with compatible XML photo templates, a native desktop interface, and a scriptable CLI. No digiKam library, photo database, Qt, or KDE installation is needed.

- **Version:** 0.6.1
- **Application ID:** `org.neural_smith.PrintCreator`
- **Executable / Cargo package:** `print-creator`
- **Author:** Lucas "fptbb" Oliveira <lucas@fptbb.com> ([@fptbb](https://github.com/fptbb), configured in [`Cargo.toml`](Cargo.toml))
- **License:** GPL-3.0-or-later
- **Platforms:** Linux x86_64 and aarch64 (Flatpak, AppImage, standalone ELF); WebAssembly browser app

## Installation (Recommended: Flatpak)

Print Creator is published as a signed, auto-updating Flatpak via the [neural-smith Flatpak Repository](https://neural-smith.github.io/flatpak-repo/):

```bash
flatpak install --user https://neural-smith.github.io/flatpak-repo/refs/org.neural_smith.PrintCreator-stable.flatpakref
flatpak run org.neural_smith.PrintCreator
flatpak update --user org.neural_smith.PrintCreator
```

Or add the remote first:

```bash
flatpak remote-add --user --if-not-exists neural-smith \
  https://neural-smith.github.io/flatpak-repo/neural-smith-flatpak-repo.flatpakrepo
flatpak install --user neural-smith org.neural_smith.PrintCreator//stable
```

## Quick Start

With a recent Rust toolchain installed:

```bash
cargo run --release
```

For an optimized standalone executable:

```bash
cargo build --release --locked
./target/release/print-creator
```

To install its desktop entry:

```bash
./scripts/install-desktop.sh
```

## Distribution Channels

| Channel | URL | Auto-updates |
|---------|-----|-------------|
| **Flatpak (AetherPak)** | `https://neural-smith.github.io/flatpak-repo/` | Yes |
| **GitHub Releases** | `https://github.com/neural-smith/print-creator/releases` | No (static bundles) |
| **Web Editor** | `https://neural-smith.github.io/print-creator/` | Yes (browser) |

> **GitHub Release bundles** (`.flatpak`, `.AppImage`, standalone ELF) are static files and **do not auto-update**. For automatic updates via `flatpak update`, install from the AetherPak Flatpak repository instead.

## Building

```bash
# Build everything (Flatpak + AppImage + standalone ELF)
./scripts/build-all.sh

# Flatpak only
./scripts/build-all.sh flatpak

# AppImage only
./scripts/build-all.sh appimage

# Standalone ELF only
./scripts/build-all.sh standalone
```

Artifacts are created under `dist/packages/`.

## Features

- Photo import: JPEG, PNG, TIFF, WebP, BMP; multi-file and folder import; drag-and-drop
- Print layouts: A-series and Letter paper, custom dimensions, grids, adaptive layouts, digiKam-style templates
- Photo placement: Fill/crop, fit/no-crop, rotation, EXIF auto-orientation, flips
- Page layout: Centimeters, margins, gaps, borderless templates, printable-area guides
- Outputs: Multipage PDF, page images, CUPS printing
- CLI: `gui`, `quick`, `render`, `list-templates` subcommands
- Themes: Catppuccin Mocha/Latte Sapphire, automatic desktop appearance following
- Translations: English and Brazilian Portuguese, auto-detected from the system/browser with a manual picker; gettext PO catalogs compile into the binary at build time (see [`locales/README.md`](locales/README.md))
- WebAssembly browser editor: https://neural-smith.github.io/print-creator/

## Project Structure

```
.github/workflows/   CI/CD pipelines (Rust, WebAssembly, release)
packaging/           Flatpak manifest, desktop metadata
scripts/             Build and packaging scripts
src/                 Rust source code
assets/              Icons, templates, images
tests/               Python contract tests
web/                 WebAssembly browser editor source
```

## License

GPL-3.0-or-later. See [LICENSE](LICENSE).
