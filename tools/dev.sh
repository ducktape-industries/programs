#!/bin/sh
# The edit loop, `make dev`: run the native tests of the crates whose test
# binaries cargo rebuilt, then rebuild the programs and views cargo says are
# stale and gate the rebuilt views, one line per artifact. Programs and views
# build with the Makefile's package sets, as `make wasm-programs` and `make
# wasm-views` build them, so a narrowed loop builds a full build's bytes; the
# arguments choose only what is tested, copied, gated and printed. Freshness is cargo's own (`"fresh"` in its JSON messages), never an
# mtime computed here.
#   env: CARGO, BUILD_TARGET, WASM_PROFILE, WASM_OUT, WASM_BUILD, HOST_RANDOM, HOST_RANDOM_BUILD,
#        PROGRAMS_BUILD, HOST_RANDOM_PROGRAMS_BUILD, HOST_RANDOM_PROGRAMS, PROGRAMS_TARGET, HOST_RANDOM_TARGET, VIEWS_TARGET,
#        HOST_RANDOM_VIEWS_TARGET, ALL_PROGRAMS, SHIPPING_VIEWS, PROGRAMS_PACKAGES,
#        HOST_RANDOM_PROGRAMS_PACKAGES, VIEWS_PACKAGES, HOST_RANDOM_VIEWS_PACKAGES (the Makefile's)
#   tools/dev.sh "<program ...>" "<view ...>"
set -eu
here=$(dirname "$0")
programs=$1
views=$2
mkdir -p "$WASM_OUT"
log=$WASM_OUT/dev.log
for p in $programs; do
    case " $ALL_PROGRAMS " in
        *" $p "*) ;;
        *) echo "$p is not a program crate of this workspace" >&2; exit 1 ;;
    esac
done
for v in $views; do
    case " $SHIPPING_VIEWS " in
        *" $v "*) ;;
        *) echo "$v is not a shipping view (ships = true): make dev builds those" >&2; exit 1 ;;
    esac
done

# <package>: true when cargo rebuilt an artifact of this path package, named by
# its folder (`.../chat#0.1.0`) or after it (`.../program#chat-program@0.1.0`).
rebuilt() {
    grep -Eq '"reason":"compiler-artifact","package_id":"path\+file://[^"]*(/'"$1"'#|#'"$1"'@)[^"]*".*"fresh":false' "$log"
}
# <program>: the package of its contract crate, beside its own folder or, for an extension, in the extension's.
contract() {
    for folder in "$here/../crates/app/$1" "$here/../crates/system/$1" "$here/../crates/halo-extension-$1"; do
        [ ! -f "$folder/contract/Cargo.toml" ] || { sed -n 's/^name = "\(.*\)"$/\1/p' "$folder/contract/Cargo.toml"; return; }
    done
    echo "$1 has no contract crate" >&2
    exit 1
}
artifact() { echo "$WASM_OUT/$(echo "$1" | tr - _).wasm"; }
# The gate optimizes release bytes and leaves fast ones as cargo wrote them.
fast=
[ "$WASM_PROFILE" = release ] || fast=yes
commas() {
    echo "$1" | awk '{ s = $1; r = ""; while (length(s) > 3) { r = "," substr(s, length(s) - 2) r; s = substr(s, 1, length(s) - 3) } print s r }'
}

# Native tests first, of the crates whose test binaries cargo rebuilt: a lib
# edit rebuilds them, and so does an edit under tests/ that no wasm build
# sees. They need nothing past cargo, so they run before the view gate,
# which needs wasm-tools and python3 (and, for release bytes, Binaryen
# wasm-opt 132).
contracts=$(for p in $programs; do contract "$p"; done)
crates="$programs $contracts $views"
packages=$(for c in $crates; do printf -- ' -p %s' "$c"; done)
# shellcheck disable=SC2086
$CARGO test --no-run --message-format=json-render-diagnostics $packages > "$log"
stale=$(for c in $crates; do rebuilt "$c" && printf -- ' -p %s' "$c"; done || true)
if [ -n "$stale" ]; then
    echo "tests:$stale"
    # shellcheck disable=SC2086
    $CARGO test $stale
else
    echo "tests  unchanged (cargo rebuilt no test binary; cargo test -p NAME runs them anyway)"
fi

if [ -n "$programs" ]; then
    eval "$PROGRAMS_BUILD" --target-dir "$PROGRAMS_TARGET" $PROGRAMS_PACKAGES --message-format=json-render-diagnostics > "$log.programs"
    if [ -n "$HOST_RANDOM_PROGRAMS_PACKAGES" ]; then
        eval "$HOST_RANDOM_PROGRAMS_BUILD" --target-dir "$HOST_RANDOM_TARGET" $HOST_RANDOM_PROGRAMS_PACKAGES --message-format=json-render-diagnostics >> "$log.programs"
    fi
    mv "$log.programs" "$log"
fi
for p in $programs; do
    target=$PROGRAMS_TARGET
    case " $HOST_RANDOM_PROGRAMS " in *" $p "*) target=$HOST_RANDOM_TARGET ;; esac
    built="$target/wasm32-unknown-unknown/$WASM_PROFILE/$(echo "$p" | tr - _)_program.wasm"
    cmp -s "$built" "$(artifact "$p")" || cp "$built" "$(artifact "$p")"
    if rebuilt "$p-program"; then
        echo "$p  $(commas "$(wc -c < "$(artifact "$p")")") B"
    else
        echo "$p  unchanged"
    fi
done

if [ -n "$views" ]; then
    : > "$log.views"
    if [ -n "$VIEWS_PACKAGES" ]; then
        eval "$WASM_BUILD" --target-dir "$VIEWS_TARGET" $VIEWS_PACKAGES --message-format=json-render-diagnostics >> "$log.views"
    fi
    if [ -n "$HOST_RANDOM_VIEWS_PACKAGES" ]; then
        eval "$HOST_RANDOM_BUILD" --target-dir "$HOST_RANDOM_VIEWS_TARGET" $HOST_RANDOM_VIEWS_PACKAGES --message-format=json-render-diagnostics >> "$log.views"
    fi
    mv "$log.views" "$log"
fi
for v in $views; do
    a=$(artifact "$v")
    # Fresh, and for release bytes the artifact is the optimized one a
    # finished gate left (of fast bytes the gate only drops the names, and
    # leaves no .optimized to compare with).
    if ! rebuilt "$v" && [ -f "$a" ] && { [ -n "$fast" ] || cmp -s "$a" "$a.optimized"; }; then
        echo "$v  unchanged"
        continue
    fi
    target=$VIEWS_TARGET
    case " $HOST_RANDOM " in *" $v "*) target=$HOST_RANDOM_VIEWS_TARGET ;; esac
    cp "$target/wasm32-unknown-unknown/$WASM_PROFILE/$(echo "$v" | tr - _).wasm" "$a"
    if ! "$here/view-gate.sh" ${fast:+--fast} "$v" "$a" > "$log.gate" 2>&1; then
        cat "$log.gate"
        rm -f "$a"
        exit 1
    fi
    echo "$v  $(commas "$(wc -c < "$a")") B"
done
