#!/usr/bin/env python3
"""made-of.py CRATE OTHER: whether CRATE is made of the same here as in the checkout at OTHER.

It exits 0 where it is, so a build of OTHER's to compare with this one's would say nothing, and 1 where it is
not, naming what differs. A crate is made of its own files and of every package cargo builds it and its tests
from: one of a registry or a git repository by its version, a path one by its files, and each by the features
the whole workspace turns on in it, since a test of the workspace is built with those.
"""
import hashlib
import re
import subprocess
import sys
from pathlib import Path

BY_PATH = re.compile(r"\((/[^)]*)\)")


def packages(root, *of):
    asked = ["cargo", "tree", "--locked", "--prefix", "none", "--edges", "normal,build,dev", "--format", "{p}|{f}", *of]
    said = subprocess.run(asked, cwd=root, check=True, text=True, stdout=subprocess.PIPE).stdout
    turned_on = {}
    for line in filter(None, said.splitlines()):
        package, features = line.removesuffix(" (*)").split("|")
        turned_on.setdefault(package, set()).add(features)
    return turned_on


def of_files(folder):
    held = hashlib.sha256()
    for path in sorted(path for path in folder.rglob("*") if path.is_file()):
        held.update(f"{path.relative_to(folder)}\0{path.stat().st_size}\0".encode())
        held.update(path.read_bytes())
    return held.hexdigest()


def made_of(root, crate):
    turned_on = packages(root, "--workspace")
    parts = {}
    for package in packages(root, "--package", crate):
        by_path = BY_PATH.search(package)
        name = package.replace(f"{root}/", "")
        parts[name] = (turned_on[package], of_files(Path(by_path[1])) if by_path else None)
    return parts


def main():
    crate, other = sys.argv[1:]
    here = made_of(Path.cwd().resolve(), crate)
    there = made_of(Path(other).resolve(), crate)
    differ = sorted(name for name in here.keys() | there.keys() if here.get(name) != there.get(name))
    if not differ:
        print(f"{crate} is made of the same {len(here)} packages here and in {other}")
        return 0
    print(f"{crate} is made of something else here than in {other}: {', '.join(differ)}")
    return 1


if __name__ == "__main__":
    sys.exit(main())
