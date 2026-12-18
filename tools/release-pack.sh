#!/usr/bin/env bash
# `tools/release-pack.sh <out> <founding>`: packs <founding>, the founding bundle `make wasm-founding` built from this checkout's commit, as programs-<sha256>.tar.zst, programs.sha256 and release.json in <out>.
# It builds nothing: its caller builds cold, in a target folder of its own (release-pack-development.toml, core ops/release-ducktape.sh).
set -euo pipefail
out=${1:?the folder the pack is written to}
founding=${2:?the founding bundle make wasm-founding built for this commit}
here=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd -P)
mkdir -p "$out"
digest() {
  if command -v sha256sum >/dev/null; then sha256sum "$@"; else shasum -a 256 "$@"; fi
}
programs_commit=$(git -C "$here" rev-parse HEAD)
programs_time=$(git -C "$here" show -s --format=%ct HEAD)
tar --sort=name --format=gnu --owner=0 --group=0 --numeric-owner --mtime="@$programs_time" \
  -C "$founding" -cf - . | zstd -q -19 -o "$out/programs.tar.zst"
sha=$(digest "$out/programs.tar.zst" | cut -d' ' -f1)
mv "$out/programs.tar.zst" "$out/programs-$sha.tar.zst"
printf '%s\n' "$sha" > "$out/programs.sha256"
printf '{"programs": "%s", "programs_time": %s, "pack": "programs-%s.tar.zst"}\n' \
  "$programs_commit" "$programs_time" "$sha" > "$out/release.json"
echo "programs-$sha.tar.zst from programs $programs_commit"
