#!/bin/sh
# crates/vendor/openmls: the crate crates.io publishes with the delta below, which lets a view host
# without JavaScript build it and lets no step depend on a date (crates/vendor/openmls/README.ducktape.md).
#   tools/vendor-openmls.sh write    writes the folder anew; a bump edits VERSION and PACKAGE here
#   tools/vendor-openmls.sh check    holds the folder to what `write` writes, then runs openmls's tests
# The published crate leaves out its license, which the folder keeps beside its README.ducktape.md, and
# test_vectors/, so its known-answer tests are skipped; the rest run one at a time, because one of them
# turns a check off for the whole process (src/skip_validation.rs) while another asserts that check. The
# last of the skipped assert what the delta ends: a leaf refused past its date, secrets deleted by age.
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
    (r"\n// === Testing ===", "\n// === Testing ===\n#[cfg(test)]\nextern crate self as openmls;"),
)
edited(
    crate / "src/key_packages/lifetime.rs",
    (r"self\.validate_with_time\(SystemTime::now\(\)\)", "Ok(())"),
    (r"Lifetime::new\(DEFAULT_KEY_PACKAGE_LIFETIME_SECONDS\)", "Lifetime::init(0, u64::MAX)"),
)
edited(
    crate / "src/group/mls_group/past_secrets.rs",
    (r"\.with_timestamp\(SystemTime::now\(\)\)", ".with_timestamp(None)"),
)
for source in (crate / "src").rglob("*.rs"):
    text = source.read_text()
    timed = text.replace("use web_time::", "use std::time::")
    if timed != text:
        source.write_text(timed)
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
            -- --test-threads=1 --skip ::kats:: --skip ::kat_ --skip ::kat:: \
            --skip join_tree_with_outdated_leafnodes --skip migration_next_epoch \
            --skip max_epochs_with_duration --skip max_epochs_policy_with_timestamp \
            --skip keep_all_policy_with_duration --skip keep_all_policy_with_timestamp
        ;;
    *) echo "usage: tools/vendor-openmls.sh write | check" >&2; exit 2 ;;
esac
