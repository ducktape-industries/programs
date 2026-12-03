#!/usr/bin/env bash
# `tools/local-deps.sh <workspace> <dir>`: clones each git source <workspace>/Cargo.lock names from the network the workspace's origin is on, at its locked commit, into <dir>, and writes <dir>/patch.toml, which builds against those checkouts: `cargo --config <dir>/patch.toml build`.
# cargo fetches a git source into an empty repository, which git refuses from a shallow server, and a founded network's forge holds each seed as one shallow commit.
set -euo pipefail
workspace=$(cd "${1:?the workspace whose Cargo.lock is read}" && pwd -P)
mkdir -p "${2:?the folder the checkouts and patch.toml are written to}"
dir=$(cd "$2" && pwd -P)
origin=$(git -C "$workspace" remote get-url origin)
network=${origin%%/forge/*}
lock="$workspace/Cargo.lock"
sources=$("$(dirname "${BASH_SOURCE[0]}")/lock-sources.sh" "$lock")
package_name() {
  awk '/^\[package\]/ { inside = 1; next } /^\[/ { inside = 0 } inside && /^name *=/ { sub(/^name *= *"/, ""); sub(/".*/, ""); print; exit }' "$1"
}
config="$dir/patch.toml"
: > "$config"
while read -r url repo commit; do
  checkout="$dir/$repo-$commit"
  if [ ! -d "$checkout" ]; then
    git clone --quiet --no-checkout "$network/forge/$repo" "$checkout"
    git -C "$checkout" checkout --quiet --detach "$commit"
  fi
  locked=$(awk -v prefix="source = \"git+$url" -v suffix="#$commit\"" '
    /^name = / { name = $3; gsub(/"/, "", name) }
    index($0, prefix) == 1 && substr($0, length(prefix) + 1, 1) ~ /[?#]/ && substr($0, length($0) - length(suffix) + 1) == suffix { print name }
  ' "$lock" | sort -u)
  printf '[patch."%s"]\n' "$url" >> "$config"
  while read -r manifest; do
    name=$(package_name "$manifest")
    if printf '%s\n' "$locked" | grep -qx "$name"; then
      printf '%s = { path = "%s" }\n' "$name" "$(dirname "$manifest")" >> "$config"
    fi
  done < <(find "$checkout" -name Cargo.toml -not -path '*/target/*' -not -path '*/.git/*')
  printf '\n' >> "$config"
done <<< "$sources"
echo "$config"
