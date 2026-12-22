//! The git dependencies a repository's builds fetched, kept once beside its build lines. cargo fetches
//! a dependency's every branch with its whole history to find the one commit a build names, so a build
//! line that holds none starts from the newest fetch that repository's runs kept.

pub const START: &str = r#"set -eu
[ -n "${CARGO_HOME:-}" ] || exit 0
for kept in sources/*; do
  db=$CARGO_HOME/git/db/${kept##*/}
  if [ -d "$kept" ] && [ ! -e "$db" ]; then
    mkdir -p "$CARGO_HOME/git/db"
    cp -a "$kept" "$db" || rm -rf "$db"
  fi
done
"#;

pub const KEEP: &str = r#"set -eu
[ -n "${CARGO_HOME:-}" ] || exit 0
for db in "$CARGO_HOME"/git/db/*; do
  kept=sources/${db##*/}
  [ -f "$db/FETCH_HEAD" ] || continue
  if [ -f "$kept/FETCH_HEAD" ] && [ ! "$db/FETCH_HEAD" -nt "$kept/FETCH_HEAD" ]; then
    continue
  fi
  if cp -a "$db" sources/.new; then
    rm -rf "$kept"
    mv sources/.new "$kept"
  else
    rm -rf sources/.new
  fi
done
"#;
