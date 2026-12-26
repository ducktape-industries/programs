#!/bin/sh
# Packs a program crate kept outside this repository as a founding packs its own programs, and
# prints its code id. Run it from a checkout of the program's repository.
#   tools/pack.sh [--fast] [--view VIEW_CRATE] PROGRAM_CRATE OUT
#   tools/pack.sh [--fast] --alone VIEW_CRATE OUT
# PROGRAM_CRATE's folder holds its program/ and describe/ crates (<name>-program and <name>-describe),
# as a program crate of this repository does, its warning/ crate (<name>-warning) where its ops can take
# something away, and an `interface` example that writes every part its code carries
# (parts::interface!). A crate that supplies getrandom's custom backends says
# `host_random = true` under [package.metadata.ducktape]: the program/ crate, or the view's own.
# `--alone` packs a view with no program behind it: its gated code, stamped as a program's is.
# `--fast` builds as the Makefile's `WASM_PROFILE=fast` does, no fat LTO and no wasm-opt, for a check of
# the packing itself (tools/guide-check.py): such bytes never ship. Only that flag asks for it, never
# the environment.
set -eu
usage() { echo "usage: tools/pack.sh [--fast] [--view VIEW_CRATE] PROGRAM_CRATE OUT, or [--fast] --alone VIEW_CRATE OUT" >&2; exit 2; }
fast=
if [ "${1:-}" = --fast ]; then
    fast=--fast
    shift
fi
view_crate=
alone=
if [ "${1:-}" = --view ]; then
    [ $# -ge 2 ] || usage
    view_crate=$2
    shift 2
elif [ "${1:-}" = --alone ]; then
    alone=1
    shift
fi
[ $# -eq 2 ] || usage
packed_crate=$1
out=$2
case $out in /*) ;; *) out=$(pwd)/$out ;; esac
CARGO=${CARGO:-cargo} # what builds: cargo, or a wrapper and cargo
sdk=$(cd "$(dirname "$0")/.." && pwd)

package_and_root() {
    cargo metadata --locked --no-deps --format-version 1 --manifest-path "$1/Cargo.toml" | python3 -c '
import json, os, sys
metadata = json.load(sys.stdin)
manifest = os.path.realpath(sys.argv[1])
names = [p["name"] for p in metadata["packages"] if os.path.realpath(p["manifest_path"]) == manifest]
if not names:
    sys.exit(sys.argv[1] + " is no package of its workspace")
print(names[0])
print(metadata["workspace_root"])' "$1/Cargo.toml"
}

described=$(package_and_root "$packed_crate")
program=$(printf '%s\n' "$described" | sed -n 1p)
root=$(printf '%s\n' "$described" | sed -n 2p)
stem=$(printf '%s' "$program" | tr - _)
target=${CARGO_TARGET_DIR:-$root/target}/pack${fast:+-fast}
mkdir -p "$target"
target=$(cd "$target" && pwd)
built=$target/$program
rm -rf "$built"
mkdir -p "$built"
release=wasm32-unknown-unknown/release
for_speed="--config profile.release.opt-level=3" # a program's code, as the Makefile's FOR_SPEED says
fast_profile=
if [ -n "$fast" ]; then
    fast_profile="--config profile.release.lto=false --config profile.release.codegen-units=16"
fi
sysroot=$(rustc --print sysroot)
rustc_commit=$(rustc -vV | sed -n 's/^commit-hash: //p')
cargo_home=${CARGO_HOME:-$HOME/.cargo}
wasm_rustflags="--remap-path-prefix=$root=/build --remap-path-prefix=$sdk=/sdk --remap-path-prefix=$cargo_home=/cargo --remap-path-prefix=$sysroot=/rustc --remap-path-prefix=$sysroot/lib/rustlib/src/rust=/rustc/$rustc_commit"

# wasm <manifest that may say host_random> <packages...>: builds them and puts the target folder in $wasm
wasm() {
    flags=$wasm_rustflags
    wasm=$target/wasm
    if grep -q '^host_random = true' "$1"; then
        flags="$flags --cfg getrandom_backend=\"custom\""
        wasm=$target/wasm-host-random
    fi
    shift
    # shellcheck disable=SC2086
    (cd "$root" && RUSTFLAGS="$flags" $CARGO build --locked --target wasm32-unknown-unknown --release $fast_profile --target-dir "$wasm" "$@")
    wasm=$wasm/$release
}

# gated_view <view crate>: builds it, gates it and puts its file in $view
gated_view() {
    described=$(package_and_root "$1")
    view_name=$(printf '%s\n' "$described" | sed -n 1p)
    view_root=$(printf '%s\n' "$described" | sed -n 2p)
    if [ "$view_root" != "$root" ]; then
        echo "pack.sh: $view_name is not in $program's workspace ($root)" >&2
        exit 2
    fi
    view=$built/$(printf '%s' "$view_name" | tr - _).wasm
    wasm "$1/Cargo.toml" -p "$view_name"
    cp "$wasm/$(basename "$view")" "$view"
    # shellcheck disable=SC2086
    sh "$sdk/tools/view-gate.sh" $fast "$view_name" "$view"
}

# pack <arguments>: packs and stamps what they name into $out
pack() {
    source="none: REPO names no forge repository"
    if [ -n "${REPO:-}" ]; then
        source="none: the checkout has changes git sees, or is no git checkout"
        if changes=$(git -C "$root" status --porcelain 2>/dev/null) && [ -z "$changes" ]; then
            head=$(git -C "$root" rev-parse HEAD)
            set -- --commit "$head" --repo "$REPO" "$@"
            source="$REPO $head"
        fi
    fi
    echo "source: $source"
    this_checkouts_pack=$target/pack-of-$(basename "$sdk")
    # shellcheck disable=SC2086
    $CARGO run --locked -q --manifest-path "$sdk/Cargo.toml" --target-dir "$this_checkouts_pack" \
        -p pack --bin pack -- "$@" "$out"
}

if [ -n "$alone" ]; then
    gated_view "$packed_crate"
    pack --alone "$view"
    exit
fi

program_crate=$packed_crate
pure=describe
if [ -f "$program_crate/warning/Cargo.toml" ]; then
    pure="describe warning"
fi
packages=
for shape in $pure; do
    packages="$packages -p $program-$shape"
done
# shellcheck disable=SC2086
if grep -q '^host_random = true' "$program_crate/program/Cargo.toml"; then
    wasm "$program_crate/program/Cargo.toml" $for_speed -p "$program-program"
    cp "$wasm/${stem}_program.wasm" "$built/$stem.wasm"
    wasm "$program_crate/describe/Cargo.toml" $for_speed $packages
else
    wasm "$program_crate/program/Cargo.toml" $for_speed -p "$program-program" $packages
    cp "$wasm/${stem}_program.wasm" "$built/$stem.wasm"
fi
for shape in $pure; do
    cp "$wasm/${stem}_$shape.wasm" "$built/$stem.$shape.wasm"
    python3 "$sdk/tools/check-describe-abi.py" "$built/$stem.$shape.wasm"
done
# shellcheck disable=SC2086
(cd "$root" && $CARGO run --locked -q --target-dir "$target/native" -p "$program" --example interface -- "$built")

set --
if [ "$pure" != describe ]; then
    set -- --warns
fi
if [ -n "$view_crate" ]; then
    gated_view "$view_crate"
    set -- "$@" --view "$view"
fi
pack "$@" "$built" "$program"
