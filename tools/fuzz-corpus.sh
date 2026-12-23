#!/bin/sh
# Builds each fuzz target with the pinned toolchain and has it read its whole corpus once, each seed
# alone: a libFuzzer binary given files runs them and fuzzes nothing, which needs no nightly.
set -eu
cd "$(dirname "$0")/.."
CARGO=${CARGO:-cargo}
target=${CARGO_TARGET_DIR:-$PWD/target}/fuzz
$CARGO build --locked --release --manifest-path fuzz/Cargo.toml --target-dir "$target"
for source in fuzz/fuzz_targets/*.rs; do
    name=$(basename "$source" .rs)
    "$target/release/$name" fuzz/corpus/"$name"/*
done
