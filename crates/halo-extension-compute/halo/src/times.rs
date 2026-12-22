//! The times of a run's forge inputs, kept in its build line: a checkout dates every file anew, so a
//! build tool that goes by file times would build again what no commit changed. Each run dates them
//! again, one with no forge input too, so the times kept are always of the checkout the line built.

pub const GIVE_BACK: &str = r#"set -eu
export LC_ALL=C
times=cache/times
mkdir -p "$times/at"
run=$(($(cat "$times/run" 2>/dev/null || echo 0) + 1))
echo "$run" > "$times/run"
[ -f "$times/files" ] || : > "$times/files"
for at; do
  printf '040000 tree %s\t%s\n' "$(git -C "$at" rev-parse 'HEAD^{tree}')" "$at"
  git -C "$at" ls-tree -r -t -z HEAD | tr '\n\0' '\001\n' |
    AT=$at awk '{
      tab = index($0, "\t"); name = substr($0, tab + 1); gsub("\t", "\001", name)
      print substr($0, 1, tab) ENVIRON["AT"] "/" name
    }'
done > "$times/laid"
awk -F '\t' -v run="$run" '
  function folder(path) { sub("/[^/]*$", "", path); return path }
  function symlink(object) { return object ~ /^120000 / }
  FILENAME == ARGV[1] {
    since[$2 "\t" $3] = $1; was[$3] = 1
    if ($2 == "touched") renamed[$3] = 1
    next
  }
  {
    laid[++count] = $0; path[count] = $2; now[$2] = 1
    if (!($2 in was)) renamed[folder($2)] = 1
    if (symlink($1) && !($0 in since)) renamed[folder($2)] = 1
  }
  END {
    for (name in was) if (!(name in now)) renamed[folder(name)] = 1
    for (file = 1; file <= count; file++) {
      time = run
      if ((laid[file] in since) && !(folder(path[file]) in renamed)) time = since[laid[file]]
      print time "\t" laid[file]
    }
  }' "$times/files" "$times/laid" | sort > "$times/next"
mv "$times/next" "$times/files"
touch "$times/at/$run"
awk -F '\t' '
  $2 ~ /^120000 / { next }
  $1 != since {
    if (since != "") close(touched)
    since = $1
    touched = "tr \"\\n\" \"\\0\" | xargs -0 touch -c -r cache/times/at/" since
  }
  { print $3 | touched }' "$times/files"
touch "$times/begun"
cut -f 1 "$times/files" | sort -u > "$times/used"
ls "$times/at" | sort | comm -13 "$times/used" - | while read -r unused; do
  rm "$times/at/$unused"
done
rm "$times/laid" "$times/used"
"#;

pub const KEEP: &str = r#"set -eu
export LC_ALL=C
times=cache/times
[ -f "$times/begun" ] && [ $# -gt 0 ] || exit 0
find "$@" -name .git -prune -o ! -cnewer "$times/begun" -print > "$times/untouched" || :
awk -F '\t' -v OFS='\t' '
  FILENAME == ARGV[1] { untouched[$0] = 1; next }
  { if (!($3 in untouched)) $2 = "touched"; print }' "$times/untouched" "$times/files" > "$times/next"
mv "$times/next" "$times/files"
rm "$times/untouched" "$times/begun"
"#;
