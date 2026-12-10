#!/usr/bin/env bash
# `tools/release-pack.sh <out>`: packs this checkout's founding as programs-<sha256>.tar.zst, programs.sha256 and release.json in <out>.
# It compiles cold in a folder of its own, so the pack rests on no build another run left behind; cargo's sources come from CARGO_HOME, held by commit and checksum.
set -euo pipefail
out=${1:?the folder the pack is written to}
here=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd -P)
work=$(mktemp -d)
mkdir -p "$out" "$work"
digest() {
  if command -v sha256sum >/dev/null; then sha256sum "$@"; else shasum -a 256 "$@"; fi
}
git init --quiet "$work/programs"
git -C "$work/programs" fetch --quiet --depth 1 "$here" HEAD
git -C "$work/programs" checkout --quiet --detach FETCH_HEAD
programs_commit=$(git -C "$work/programs" rev-parse HEAD)
programs_time=$(git -C "$work/programs" show -s --format=%ct HEAD)
founding="$work/programs-target/wasm32-unknown-unknown/release/founding"
CARGO_TARGET_DIR="$work/programs-target" make -C "$work/programs" -j"$(nproc)" wasm-founding
tar --sort=name --format=gnu --owner=0 --group=0 --numeric-owner --mtime="@$programs_time" \
  -C "$founding" -cf - . | zstd -q -19 -o "$out/programs.tar.zst"
sha=$(digest "$out/programs.tar.zst" | cut -d' ' -f1)
mv "$out/programs.tar.zst" "$out/programs-$sha.tar.zst"
printf '%s\n' "$sha" > "$out/programs.sha256"
printf '{"programs": "%s", "programs_time": %s, "pack": "programs-%s.tar.zst"}\n' \
  "$programs_commit" "$programs_time" "$sha" > "$out/release.json"
echo "programs-$sha.tar.zst from programs $programs_commit"
