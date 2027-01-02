//! The git dependencies a repository's builds fetched, kept once beside its build lines, since cargo
//! fetches a dependency's every branch with its whole history where it lacks the commit a build names.
//! git fetches them from a run's folder, whose command may have written anything there, and never copies.

pub const START: &str = r#"set -eu
[ -n "${CARGO_HOME:-}" ] || exit 0
for kept in "$(pwd)"/sources/*; do
  [ -d "$kept" ] || continue
  db=$CARGO_HOME/git/db/${kept##*/}
  if [ ! -e "$db" ]; then
    mkdir -p "$CARGO_HOME/git/db"
    cp -a "$kept" "$db" || rm -rf "$db"
  elif git ls-remote --refs "$kept" | cut -f 1 |
    git -C "$db" cat-file --batch-check | grep -q ' missing$'; then
    git -c gc.autoDetach=false -C "$db" fetch --quiet --prune --no-tags --no-write-fetch-head \
      "$kept" '+refs/kept/*:refs/kept/*' || :
  fi
done
"#;

pub const KEEP: &str = r#"set -eu
[ -n "${CARGO_HOME:-}" ] || exit 0
export GIT_CONFIG_GLOBAL=/dev/null
new=sources/.new
came_whole() {
  if [ -d "$kept" ]; then
    cp -a "$kept" "$new"
  else
    git init --quiet --bare --template= "$new"
  fi &&
    git -c gc.autoDetach=false -C "$new" fetch --quiet --prune --no-tags --no-write-fetch-head \
      "$db" '+refs/*:refs/kept/*' '^refs/kept/*' '^refs/replace/*' &&
    git -C "$new" cat-file --batch-all-objects --batch-check='%(objecttype) %(objectname)' |
    sed -nE 's/^(commit|tag) //p' |
      git -C "$new" rev-list --objects --quiet --stdin --not --all
}
for db in "$CARGO_HOME"/git/db/*; do
  [ -d "$db" ] || continue
  kept=sources/${db##*/}
  if [ -d "$kept" ]; then
    git ls-remote --refs "$db" | cut -f 1 |
      git -C "$kept" cat-file --batch-check | grep -q ' missing$' || continue
  fi
  if came_whole; then
    rm -rf "$kept"
    mv "$new" "$kept"
  else
    rm -rf "$new"
  fi
done
"#;
