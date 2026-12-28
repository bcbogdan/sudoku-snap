#!/usr/bin/env bash
# Builds the packages for this system into the given folder. Needs the `rune` CLI from the commit
# pinned in Cargo.toml.
set -euo pipefail

out=$(mkdir -p "${1:?usage: bundle.sh OUTPUT_FOLDER}" && cd "$1" && pwd)
cd "$(dirname "$0")"
# Rune does not look at CARGO_TARGET_DIR itself.
bundle=(rune bundle -p sudoku-desktop --target-dir "${CARGO_TARGET_DIR:-target}" --out-dir "$out")

if [[ $(uname) == Darwin ]]; then
  "${bundle[@]}" --format app-zip --icon "$PWD/sudoku-desktop/icon/icon.icns"
  exit
fi

"${bundle[@]}" --format tar-gz,deb

# Rune writes a package without dependencies, and opens these libraries only at run time, so
# nothing else would report that one is missing.
libraries='libfontconfig1, libvulkan1, libwayland-client0, libx11-6, libxcb1, libxkbcommon0, libxkbcommon-x11-0'
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
for deb in "$out"/*.deb; do
  dpkg-deb --raw-extract "$deb" "$work/package"
  glibc=$(find "$work/package/usr" -type f -perm -u+x -exec objdump -T {} + 2>/dev/null |
    grep -o 'GLIBC_[0-9.]*' | sort -Vu | tail -1)
  sed -i "/^Description:/i Depends: libc6 (>= ${glibc#GLIBC_}), libgcc-s1, $libraries\nRecommends: mesa-vulkan-drivers | vulkan-icd, xdg-desktop-portal" \
    "$work/package/DEBIAN/control"
  dpkg-deb --build --root-owner-group "$work/package" "$deb"
  rm -r "$work/package"
done
