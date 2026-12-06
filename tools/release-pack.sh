#!/usr/bin/env bash
# `tools/release-pack.sh <out>`: packs this checkout's founding, with the programs programs-lab and chief-main pack at the commits tools/release-pack.pins names, as programs-<sha256>.tar.zst, programs.sha256 and release.json in <out>.
# It compiles cold in a folder of its own, so the pack rests on no build another run left behind; cargo's sources come from CARGO_HOME, held by commit and checksum. seed/ holds one single-commit git pack per repository a founded forge starts with: this commit, and each git source its Cargo.lock names.
set -euo pipefail
out=${1:?the folder the pack is written to}
here=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd -P)
. "$here/tools/release-pack.pins"
work=$(mktemp -d)
mkdir -p "$out" "$work"
digest() {
  if command -v sha256sum >/dev/null; then sha256sum "$@"; else shasum -a 256 "$@"; fi
}
fetched() {
  git init --quiet "$3"
  git -C "$3" fetch --quiet --depth 1 "$1" "$2"
  git -C "$3" checkout --quiet --detach FETCH_HEAD
}
fetched "$here" HEAD "$work/programs"
programs_commit=$(git -C "$work/programs" rev-parse HEAD)
programs_time=$(git -C "$work/programs" show -s --format=%ct HEAD)
fetched "$LAB_REPO" "$LAB_COMMIT" "$work/lab"
CARGO_TARGET_DIR="$work/lab-target" make -C "$work/lab" -j"$(nproc)" wasm-packed
packed="$work/lab-target/wasm32-unknown-unknown/release/packed"
fetched "$BOARD_REPO" "$BOARD_COMMIT" "$work/board"
CARGO_TARGET_DIR="$work/board-target" make -C "$work/board" -j"$(nproc)" pack OUT="$packed/board.wasm"
founding="$work/programs-target/wasm32-unknown-unknown/release/founding"
CARGO_TARGET_DIR="$work/programs-target" make -C "$work/programs" -j"$(nproc)" wasm-founding PACKED="$packed"
seed="$founding/seed"
mkdir -p "$seed"
packed_commit() {
  git -C "$1" rev-list --objects --no-walk "$2" | git -C "$1" pack-objects --quiet --stdout > "$3"
  printf '[[seed]]\nrepo = "%s"\ncommit = "%s"\nref = "refs/heads/main"\npack = "%s.pack"\n\n' \
    "$4" "$2" "$4" >> "$seed/seed.toml"
}
packed_commit "$work/programs" "$programs_commit" "$seed/programs.pack" programs
sources=$("$here/tools/lock-sources.sh" "$work/programs/Cargo.lock")
while read -r url repo commit; do
  fetched "$url" "$commit" "$work/seed-$repo"
  packed_commit "$work/seed-$repo" "$commit" "$seed/$repo.pack" "$repo"
done <<< "$sources"
tar --sort=name --format=gnu --owner=0 --group=0 --numeric-owner --mtime="@$programs_time" \
  -C "$founding" -cf - . | zstd -q -19 -o "$out/programs.tar.zst"
sha=$(digest "$out/programs.tar.zst" | cut -d' ' -f1)
mv "$out/programs.tar.zst" "$out/programs-$sha.tar.zst"
printf '%s\n' "$sha" > "$out/programs.sha256"
printf '{"programs": "%s", "programs_time": %s, "lab": "%s", "board": "%s", "pack": "programs-%s.tar.zst"}\n' \
  "$programs_commit" "$programs_time" "$LAB_COMMIT" "$BOARD_COMMIT" "$sha" > "$out/release.json"
echo "programs-$sha.tar.zst from programs $programs_commit"
