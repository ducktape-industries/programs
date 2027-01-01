#!/bin/sh
# One view's gate over the artifact cargo built: optimize (keeping the
# pre-wasm-opt bytes beside it), check the bare-WASM ABI, its notifier's two
# exports included when it carries one, print the size. `--fast` only drops the names and skips wasm-opt, for a fast
# build (`WASM_PROFILE=fast`, the Makefile's), whose bytes never ship. Only that flag skips it, never the
# environment: every other caller (programs-lab's views) gets the bytes that
# ship.
#   tools/view-gate.sh [--fast] <view> <artifact>
set -eu
fast=
usage() { echo "usage: tools/view-gate.sh [--fast] <view> <artifact>" >&2; exit 2; }
if [ "${1:-}" = --fast ]; then fast=yes; shift; fi
[ $# -eq 2 ] || usage
view=$1
artifact=$2
here=$(dirname "$0")
for getrandom_internal_c_export in __getrandom_v03_custom __getrandom_custom; do
    if wasm-tools print --skeleton "$artifact" | grep -Fq "(export \"$getrandom_internal_c_export\" "; then
        . "$here/wasm-features.sh"
        # shellcheck disable=SC2086 # one argument per feature in the shared list
        "${WASM_OPT:-wasm-opt}" "$artifact" $wasm_features --remove-exports \
            --pass-arg=remove-exports@"$getrandom_internal_c_export" -o "$artifact.private"
        mv "$artifact.private" "$artifact"
    fi
done
if [ -n "$fast" ]; then
    # wasm-opt drops the functions' names from what ships. Cargo leaves them in, whatever the profile's `strip` says,
    # where the profile sets anything for the view's own crate, and rustc puts a number that is another at each build in
    # some of them.
    wasm-tools strip --delete '^name$' "$artifact" -o "$artifact.nameless"
    mv "$artifact.nameless" "$artifact"
else
    WASM_OPT="${WASM_OPT:-wasm-opt}" "$here/optimize-view.sh" "$artifact"
fi
python3 "$here/check-view-abi.py" "$artifact"
echo "$view  $(wc -c < "$artifact")"
