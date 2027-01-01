#!/usr/bin/env python3
"""Applies what programs' guide ("Build an app of your own") has a reader apply, each `diff run` in the order the
page has them, to the example it starts from. Each stands on the one before it, so a word changed in one breaks those
after it. tools/guide-check.py runs the whole page, but only as programs are published."""

import pathlib
import runpy
import shutil
import subprocess
import sys
import tempfile

ROOT = pathlib.Path(__file__).resolve().parent.parent
PAGE = runpy.run_path(str(ROOT / "tools/guide-check.py"))


def main():
    guide = PAGE["GUIDE"]
    diffs = [body for kind, body in PAGE["BLOCK"].findall(guide.read_text()) if kind == "diff"]
    if not diffs:
        sys.exit(f"{guide.relative_to(ROOT)} has no `diff run`, which this check reads")
    with tempfile.TemporaryDirectory() as folder:
        mine = pathlib.Path(folder) / "mine"
        shutil.copytree(ROOT / "examples", mine, ignore=shutil.ignore_patterns("target"))
        subprocess.run(["git", "init", "--quiet", str(mine)], check=True)
        for nth, diff in enumerate(diffs, 1):
            applied = subprocess.run(["git", "apply", "-"], cwd=mine, input=diff, capture_output=True, text=True)
            if applied.returncode:
                sys.exit(f"{guide.relative_to(ROOT)}: diff {nth} of {len(diffs)} does not apply to what the ones before it leave:\n{applied.stderr}")


if __name__ == "__main__":
    main()
