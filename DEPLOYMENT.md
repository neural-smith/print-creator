# Print Creator — deployment and release guide

Native `x86_64` and `aarch64` packages are built independently on
`ubuntu-24.04` and `ubuntu-24.04-arm` runners (no cross-compiling). The
browser build is separate (`wasm32-unknown-unknown`, pinned nightly).

## What is built

Per architecture, on a `vX.Y.Z` tag:

- **Flatpak** — built *from source inside flatpak-builder*
  (`packaging/flatpak/org.neural_smith.PrintCreator.json`): Freedesktop
  26.08 runtime/SDK + `rust-stable` SDK extension (Rust 1.100.1),
  `cargo build --release --offline --locked` against the vendored cargo
  sources recorded in the manifest (generated from `Cargo.lock` by
  `scripts/flatpak/update-cargo-sources.sh`). No prebuilt host binary is
  staged, so the bundle always matches the runtime glibc. The bundle is
  attached to the GitHub Release for manual/offline installs; CI also runs
  an isolated-install smoke test (`RPC_FLATPAK_SMOKE_TEST=1`).
- **AppImage + standalone ELF** — from one Ubuntu-built native binary
  (`scripts/native-binary.sh`), UPX-compressed only on staged copies after
  `linuxdeploy` inspection. These keep the older-glibc binary for widest
  compatibility and do not auto-update.
- `SHA256SUMS-<arch>` per architecture + signed build attestations.

A CI gate (`scripts/check-glibc-ceiling.sh`) fails the release if the
native binary ever requires glibc symbols newer than the Flatpak runtime
provides.

## Publishing flow

```
tag vX.Y.Z in print-creator
  -> release workflow builds packages + GitHub Release assets
  -> notify-flatpak-repo sends repository_dispatch {version, tag, ...}
  -> neural-smith/flatpak-repo (AetherPak) builds the Flatpak from the
     canonical manifest at that tag (app source rewritten to the pinned
     release tarball), pushes signed OCI layers to GHCR, and deploys the
     index + .flatpakref to GitHub Pages:
     https://neural-smith.github.io/flatpak-repo/
```

Users install/update from that repository:

```bash
flatpak remote-add --user --if-not-exists neural-smith \
  https://neural-smith.github.io/flatpak-repo/neural-smith-flatpak-repo.flatpakrepo
flatpak install --user neural-smith org.neural_smith.PrintCreator//stable
flatpak update --user org.neural_smith.PrintCreator
```

Signing lives entirely in `flatpak-repo` (AetherPak `AETHERPAK_GPG_KEY`
secret + OCI signing). This repo needs only `FLATPAK_REPO_PAT` (PAT with
repo scope on `flatpak-repo`) for the dispatch. There is intentionally no
Flatpak signing key, no OSTree Pages publishing, and no Pages deployment
in this repository anymore.

## Dependency updates

After any `Cargo.lock` change, regenerate the manifest's cargo sources
and commit the result together with the lockfile:

```bash
bash scripts/flatpak/update-cargo-sources.sh
```

## Local builds and verification

```bash
cargo test --all-features --locked
bash scripts/build-all.sh       # packages the current machine's architecture
# Or run per-format: bash scripts/build-all.sh flatpak|appimage|standalone
# Isolated Flatpak install smoke test (never touches your real installation):
RPC_FLATPAK_SMOKE_TEST=1 bash scripts/build-all.sh flatpak
```

The Flatpak build needs `flatpak-builder`, `rsync`, and network access on
first run (SDK, rust extension, and crate sources are cached under
`~/.cache/flatpak-builder` afterwards). ARM64 packaging requires an ARM64
machine; GitHub Actions handles it using `ubuntu-24.04-arm`.

For a new release, update the Cargo version and lockfile (and regenerate
cargo sources), commit, push `main`, then push a **new** annotated version
tag. Never retag an immutable release.

AppImage and standalone ELF artifacts do not auto-update through Flatpak.
Before announcing ARM support, validate the Flatpak launches on aarch64
and test AppImage/ELF on an ARM64 desktop, not just that packaging
produced a file.
