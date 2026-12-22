#!/bin/sh
# Prints the commit the checkout it runs in is at, the one a pack says its code was built from. Where git sees a change there it lists the change and fails: that code is in no commit.
set -eu
changes=$(git status --porcelain)
if [ -n "$changes" ]; then
    echo "source-commit.sh: a pack names the commit it was built from, and this checkout is no commit's, since git sees changes in it. Commit them, or, where the build made them, stop it from writing what it builds from:" >&2
    printf '%s\n' "$changes" >&2
    exit 1
fi
git rev-parse HEAD
