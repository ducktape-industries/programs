#!/bin/sh
# Has main's view-wire write its samples into OUT, for the golden test of the change checked out here to
# read (crates/sdk/view-wire/tests/golden.rs). MAIN is a checkout of main, a worktree of this repository.
#   CARGO="target-used cargo" tools/main-wire.sh MAIN OUT
# A change whose view-wire is built from just what main's is writes just what main's does, so OUT stays
# empty. Most landings are so, and every change behind one would wait minutes for main's build.
set -eu
main=$1 out=$2

# built_from CHECKOUT: each crate its view-wire is built from, with its version, features and folder
built_from() {
    tree=$(cd "$1" && cargo tree --locked -p view-wire -e normal,build,dev --prefix none --format '{p} {f}')
    printf '%s\n' "$tree" | sed -e 's/ (\*)$//' -e "s|($1/|(|" | sort -u
}
here=$(built_from "$(pwd -P)")
there=$(built_from "$(cd "$main" && pwd -P)")
folders=$(printf '%s\n' "$here" | sed -n 's|.* (\(crates/[^()]*\)).*|\1|p')
# shellcheck disable=SC2086 # one folder a word
if [ "$here" = "$there" ] && git diff --quiet "$(git -C "$main" rev-parse HEAD)" -- rust-toolchain.toml $folders; then
    echo "view-wire is built from what main's is: main's samples are its own"
    exit
fi
cd "$main"
WIRE_GOLDEN_OUT=$out ${CARGO:-cargo} test --locked --target-dir "$CARGO_TARGET_DIR/main" -p view-wire --test golden
