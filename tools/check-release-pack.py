#!/usr/bin/env python3
"""tools/release-pack.sh packs a founding bundle with the web app's archive and without one, as core's
ops/release-ducktape.sh calls it from another repository's main."""

import hashlib
import json
import os
import subprocess
import sys
import tempfile
from pathlib import Path

SCRIPT = Path(__file__).resolve().parent / "release-pack.sh"
CATALOG = '[[offered]]\nid = "files"\n'
TRUSTED = {
    "GIT_CONFIG_COUNT": "1",
    "GIT_CONFIG_KEY_0": "safe.directory",
    "GIT_CONFIG_VALUE_0": "*",
}


def listed(held):
    return "".join(
        f"{hashlib.sha256(held[name]).hexdigest()}  ./{name}\n"
        for name in sorted(held)
        if name != "SHA256SUMS"
    ).encode()


BUNDLE = {"catalog.toml": CATALOG.encode()}
BUNDLE["SHA256SUMS"] = listed(BUNDLE)


def pack(root, *web):
    out, founding = root / "out", root / "founding"
    founding.mkdir()
    for name, held in BUNDLE.items():
        (founding / name).write_bytes(held)
    ran = subprocess.run(
        [SCRIPT, out, founding, *web],
        env={**os.environ, **TRUSTED},
        capture_output=True,
        text=True,
    )
    if ran.returncode != 0:
        return None, ran.stderr
    held = root / "held"
    held.mkdir()
    archive = out / json.loads((out / "release.json").read_text())["pack"]
    tar = subprocess.run(["zstd", "-dcq", archive], check=True, capture_output=True).stdout
    subprocess.run(["tar", "-xf", "-", "-C", held], check=True, input=tar)
    return {file.name: file.read_bytes() for file in held.iterdir()}, ran.stderr


def main():
    with tempfile.TemporaryDirectory() as folder:
        root = Path(folder)
        archive = root / "archive"
        archive.write_bytes(b"a page")
        cases = {name: root / name for name in ("without", "with", "empty")}
        for case in cases.values():
            case.mkdir()

        held, said = pack(cases["without"])
        if held != BUNDLE:
            sys.exit(f"without a web app the pack is not the bundle alone: {held} {said}")

        held, said = pack(cases["with"], archive)
        if held is None or held.get("web.tar.zst") != b"a page":
            sys.exit(f"the web app is not in the pack: {held} {said}")
        if held["catalog.toml"].count(b"[[blobs]]") != 1:
            sys.exit(f"the pack's catalog does not name the web app once: {held}")
        if held["SHA256SUMS"] != listed(held):
            sys.exit(f"the pack's SHA256SUMS does not list what it holds: {held}")

        held, said = pack(cases["empty"], "")
        if held is not None:
            sys.exit("a caller that names no file for the web app was not refused")


main()
