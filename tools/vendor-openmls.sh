#!/bin/sh
# crates/vendor/openmls: the crate crates.io publishes with the delta below, which lets a view host
# without JavaScript build it and tell it the time (crates/vendor/openmls/README.ducktape.md).
#   tools/vendor-openmls.sh write    writes the folder anew; a bump edits VERSION and PACKAGE here
#   tools/vendor-openmls.sh check    holds the folder to what `write` writes, then runs openmls's tests
# The published crate leaves out its license, which the folder keeps beside its README.ducktape.md, and
# test_vectors/, so its known-answer tests are skipped; the rest run one at a time, because one of them
# turns a check off for the whole process (src/skip_validation.rs) while another asserts that check.
set -eu
VERSION=0.9.2
PACKAGE=ce4173f914cbc2dd28d9499f19e92f3e1bfebd9eea1607889924a77ca63d3ffc

cd "$(dirname "$0")/.."
CARGO=${CARGO:-cargo}
folder=crates/vendor/openmls
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
trap 'exit 1' INT TERM

mkdir -p "$work/fetch/src"
printf '[package]\nname = "fetch"\nversion = "0.0.0"\nedition = "2021"\n[dependencies]\nopenmls = "=%s"\n' "$VERSION" > "$work/fetch/Cargo.toml"
echo 'fn main() {}' > "$work/fetch/src/main.rs"
cargo vendor --quiet --manifest-path "$work/fetch/Cargo.toml" "$work/crates" > "$work/log" 2>&1 || { cat "$work/log" >&2; exit 1; }
python3 - "$work/crates/openmls" "$PACKAGE" <<'EOF'
import json, os, pathlib, re, sys

crate, package = pathlib.Path(sys.argv[1]), sys.argv[2]
checksum = crate / ".cargo-checksum.json"
published = json.loads(checksum.read_text())["package"]
if published != package:
    sys.exit(f"crates.io serves openmls as {published}, not {package}")
checksum.unlink()


def edited(path, *edits):
    text = path.read_text()
    for find, put in edits:
        text, found = re.subn(find, put, text)
        if not found:
            sys.exit(f"{path.name} holds no {find}")
    path.write_text(text)


edited(
    crate / "src/lib.rs",
    (r'#\[cfg\(all\(target_arch = "wasm32", not\(feature = "js"\)\)\)\]\ncompile_error!\([^;]*\);\n', ""),
    (r"\n// === Testing ===", "\npub mod clock;\n\n// === Testing ===\n#[cfg(test)]\nextern crate self as openmls;"),
)
for source in (crate / "src").rglob("*.rs"):
    text = source.read_text()
    timed = text.replace("use web_time::", "use std::time::")
    timed = re.sub(r"(?:(?:std|web_time)::time::|web_time::|std::time::)?\bSystemTime::now\(\)", "crate::clock::now()", timed)
    if timed != text:
        source.write_text(timed)
(crate / "src/clock.rs").write_text('''\
//! The time openmls reads: what the embedding last set with `set_now`, else the system clock. A
//! wasm32 host without a system clock sets it before each step.
use std::cell::Cell;
use std::time::SystemTime;

thread_local! {
    static NOW: Cell<Option<SystemTime>> = const { Cell::new(None) };
}

/// Sets the time openmls reads on this thread until the next call.
pub fn set_now(now: SystemTime) {
    NOW.with(|held| held.set(Some(now)));
}

pub(crate) fn now() -> SystemTime {
    NOW.with(|held| held.get()).unwrap_or_else(SystemTime::now)
}
''')
left = [str(p) for p in (crate / "src").rglob("*.rs") if "web_time" in p.read_text()]
if left:
    sys.exit(f"web_time is left in {left}")
EOF
cp "$folder/README.ducktape.md" "$folder/LICENSE" "$work/crates/openmls/"

case "${1:-}" in
    write)
        rm -rf "$folder"
        cp -R "$work/crates/openmls" "$folder"
        ;;
    check)
        diff -r "$folder" "$work/crates/openmls" || { echo "$folder is not what tools/vendor-openmls.sh writes" >&2; exit 1; }
        cd "$work/crates/openmls"
        mkdir test_vectors
        grep -rhoE 'test_vectors/[A-Za-z0-9_-]+\.json' src | sort -u | while read -r vectors; do echo '[]' > "$vectors"; done
        $CARGO test --locked --features test-utils --lib --tests --target-dir "${CARGO_TARGET_DIR:-$OLDPWD/target}/openmls" \
            -- --test-threads=1 --skip ::kats:: --skip ::kat_ --skip ::kat::
        ;;
    *) echo "usage: tools/vendor-openmls.sh write | check" >&2; exit 2 ;;
esac
