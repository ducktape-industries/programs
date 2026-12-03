#!/usr/bin/env bash
# `tools/lock-sources.sh <Cargo.lock>`: each git source the lock names, once, as `<url> <repo> <commit>`, the commit being its locked `#<oid>`.
# It fails on a git source that is not a duck forge repository locked at a full commit, and on a repository locked at two commits.
set -euo pipefail
awk '
  /^source = "git\+/ {
    source = $0
    sub(/^source = "git\+/, "", source)
    sub(/"$/, "", source)
    at = index(source, "#")
    oid = at ? substr(source, at + 1) : ""
    url = at ? substr(source, 1, at - 1) : source
    sub(/\?.*/, "", url)
    repo = url
    duck = sub(/^duck:\/\/[^?#]*\/forge\//, "", repo)
    full = oid ~ /^[0-9a-f]+$/ && (length(oid) == 40 || length(oid) == 64)
    if (!duck || repo == "" || !full) {
      print "Cargo.lock names a git source that is not a duck forge repository at a full commit: " $0 > "/dev/stderr"
      bad = 1
      next
    }
    key = url " " repo " " oid
    if (key in seen) next
    seen[key] = 1
    if (repo in commit_of) twice[repo] = 1
    commit_of[repo] = oid
    listed[++n] = key
  }
  END {
    for (repo in twice) {
      print "Cargo.lock names " repo " at more than one commit" > "/dev/stderr"
      bad = 1
    }
    if (bad) exit 1
    for (i = 1; i <= n; i++) print listed[i]
  }
' "${1:?the Cargo.lock to read}" | sort
