#!/usr/bin/env bash
# Fail if a binary requires glibc symbols newer than the Flatpak runtime's
# libc provides. This guards the AppImage/standalone Ubuntu-built binary
# (and any locally built bundle) against silent runner drift: a binary
# built on a newer glibc than the runtime simply will not start there.
#
# Usage: check-glibc-ceiling.sh <binary> [runtime-libc.so.6]
# Without the second argument, the ceiling is taken from the installed
# org.freedesktop.Platform 26.08 runtime when present, else GLIBC_2.44.
set -euo pipefail

BIN="${1:?usage: check-glibc-ceiling.sh <binary> [libc.so.6]}"
[[ -x "$BIN" ]] || { echo "Missing executable: $BIN" >&2; exit 1; }

max_version() {
  # Highest GLIBC_x.y version referenced/defined in an ELF object.
  { objdump -T "$1" 2>/dev/null | grep -o 'GLIBC_[0-9.]*' || true;
    strings "$1" 2>/dev/null | grep -o '^GLIBC_[0-9.]*$' || true; } | sort -Vu | tail -1
}

need="$(max_version "$BIN")"

libc="${2:-}"
if [[ -z "$libc" ]]; then
  libc="$(find "${FLATPAK_USER_DIR:-$HOME/.local/share/flatpak}/runtime/org.freedesktop.Platform/x86_64/26.08" \
      /var/lib/flatpak/runtime/org.freedesktop.Platform/x86_64/26.08 \
      -name libc.so.6 -path '*x86_64-linux-gnu*' 2>/dev/null | head -1 || true)"
fi
if [[ -n "$libc" && -f "$libc" ]]; then
  have="$(max_version "$libc")"
else
  have="GLIBC_2.44"  # org.freedesktop.Platform 26.08 ceiling at time of writing
  echo "note: runtime libc not found locally, using documented ceiling $have" >&2
fi

ver() { echo "${1#GLIBC_}"; }
newest="$(printf '%s\n%s\n' "$(ver "$need")" "$(ver "$have")" | sort -Vu | tail -1)"
if [[ -n "$need" && "$newest" == "$(ver "$need")" && "$need" != "$have" ]]; then
  echo "error: $BIN requires $need but the Flatpak runtime provides up to $have" >&2
  echo "Rebuild on the pinned Ubuntu runner (or an older-glibc environment)." >&2
  exit 1
fi
echo "glibc ceiling OK: binary needs ${need:-none}, runtime provides $have"
