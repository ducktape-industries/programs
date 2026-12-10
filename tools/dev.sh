#!/bin/sh
# The edit loop, `make dev`: run the native tests of the crates whose test
# binaries cargo rebuilt, then rebuild the programs and views cargo says are
# stale and gate the rebuilt views, one line per artifact. The programs build
# as `make wasm-programs` builds them: one cargo invocation over their program
# crates. Freshness is cargo's own (`"fresh"` in its JSON messages), never an
# mtime computed here.
#   env: CARGO, BUILD_TARGET, WASM_PROFILE, WASM_OUT, WASM_BUILD, HOST_RANDOM, HOST_RANDOM_BUILD,
#        HOST_RANDOM_PROGRAMS, PROGRAMS_TARGET, HOST_RANDOM_TARGET (the Makefile's)
#   tools/dev.sh "<program ...>" "<view ...>"
set -eu
here=$(dirname "$0")
programs=$1
views=$2
mkdir -p "$WASM_OUT"
log=$WASM_OUT/dev.log

# <package>: true when cargo rebuilt an artifact of this path package, named by
# its folder (`.../chat#0.1.0`) or after it (`.../program#chat-program@0.1.0`).
rebuilt() {
    grep -Eq '"reason":"compiler-artifact","package_id":"path\+file://[^"]*(/'"$1"'#|#'"$1"'@)[^"]*".*"fresh":false' "$log"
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
crates="$programs $views"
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

# The programs' program crates: one invocation, and one more for those that
# supply getrandom's custom backends, each in the target dir the Makefile names.
plain=
random=
for p in $programs; do
    case " $HOST_RANDOM_PROGRAMS " in
        *" $p "*) random="$random -p $p-program" ;;
        *) plain="$plain -p $p-program" ;;
    esac
done
: > "$log.programs"
if [ -n "$plain" ]; then
    eval "$WASM_BUILD" --target-dir "$PROGRAMS_TARGET" $plain --message-format=json-render-diagnostics >> "$log.programs"
fi
if [ -n "$random" ]; then
    eval "$HOST_RANDOM_BUILD" --target-dir "$HOST_RANDOM_TARGET" $random --message-format=json-render-diagnostics >> "$log.programs"
fi
mv "$log.programs" "$log"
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

for v in $views; do
    a=$(artifact "$v")
    case " $HOST_RANDOM " in
        *" $v "*) build=$HOST_RANDOM_BUILD ;;
        *) build=$WASM_BUILD ;;
    esac
    # A view builds in its own target dir, as `make wasm-views` builds it, and
    # its artifact is copied beside the programs and gated there.
    eval "$build" --target-dir "$BUILD_TARGET/views/$v" -p "$v" --message-format=json-render-diagnostics > "$log"
    # Fresh, and for release bytes the artifact is the optimized one a
    # finished gate left (the gate leaves fast bytes as cargo wrote them).
    if ! rebuilt "$v" && [ -f "$a" ] && { [ -n "$fast" ] || cmp -s "$a" "$a.optimized"; }; then
        echo "$v  unchanged"
        continue
    fi
    cp "$BUILD_TARGET/views/$v/wasm32-unknown-unknown/$WASM_PROFILE/$(echo "$v" | tr - _).wasm" "$a"
    if ! "$here/view-gate.sh" ${fast:+--fast} "$v" "$a" > "$log" 2>&1; then
        cat "$log"
        rm -f "$a"
        exit 1
    fi
    echo "$v  $(commas "$(wc -c < "$a")") B"
done
