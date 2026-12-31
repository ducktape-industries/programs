#!/usr/bin/env bash
# `tools/release-pack.sh <out> <founding> [<web>]`: packs <founding>, the founding bundle `make wasm-founding` built from this checkout's commit, as programs-<sha256>.tar.zst, programs.sha256 and release.json in <out>, with <web>, the web app's archive, in it where the caller names one, and its SHA256SUMS then written again to list what it holds.
# It builds nothing: its caller, core's ops/release-ducktape.sh, builds cold in a target folder of its own and runs this file as main holds it, so an argument is only ever added and a call without it packs as before (tools/check-release-pack.py).
set -euo pipefail
out=${1:?the folder the pack is written to}
founding=${2:?the founding bundle make wasm-founding built for this commit}
here=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd -P)
mkdir -p "$out"
digest() {
  if command -v sha256sum >/dev/null; then sha256sum "$@"; else shasum -a 256 "$@"; fi
}
if (($# > 2)); then
  cp "${3:?the web app archive a new network starts with}" "$founding/web.tar.zst"
  grep -q '^\[\[blobs\]\]$' "$founding/catalog.toml" || printf '\n[[blobs]]\nname = "web"\nkind = "web"\nfile = "web.tar.zst"\n' >> "$founding/catalog.toml"
  (cd "$founding" && find . -type f ! -name SHA256SUMS | LC_ALL=C sort | while read -r file; do digest "$file"; done >SHA256SUMS)
fi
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
