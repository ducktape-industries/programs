#!/usr/bin/env python3
"""Drives tools/made-of.py over two checkouts of a small workspace, where `wire` is built from `shape` and `other`
is not."""
import subprocess
import sys
import tempfile
from pathlib import Path

MADE_OF = Path(__file__).resolve().parent / "made-of.py"
MANIFEST = '[package]\nname = "{}"\nversion = "0.1.0"\nedition = "2024"\n{}'
FILES = {
    "Cargo.toml": '[workspace]\nmembers = ["wire", "shape", "other"]\nresolver = "2"\n',
    "wire/Cargo.toml": MANIFEST.format("wire", '\n[dependencies]\nshape = { path = "../shape" }\n'),
    "wire/src/lib.rs": "pub use shape::sides;\n",
    "wire/tests/golden.rs": "",
    "shape/Cargo.toml": MANIFEST.format("shape", "\n[features]\nround = []\n"),
    "shape/src/lib.rs": "pub fn sides() -> u8 {\n    4\n}\n",
    "other/Cargo.toml": MANIFEST.format("other", '\n[dependencies]\nshape = { path = "../shape" }\n'),
    "other/src/lib.rs": "",
}


def checkout(at, changed):
    for name, text in (FILES | changed).items():
        path = at / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text)
    subprocess.run(["cargo", "generate-lockfile", "--offline"], cwd=at, check=True, stderr=subprocess.DEVNULL)
    return at


def told(changed):
    with tempfile.TemporaryDirectory() as root:
        here = checkout(Path(root) / "here", changed)
        main = checkout(Path(root) / "main", {})
        ran = subprocess.run(
            [sys.executable, MADE_OF, "wire", main], cwd=here, text=True, stdout=subprocess.PIPE
        )
        return ran.returncode, ran.stdout


def holds(what, held):
    if not held:
        sys.exit(f"made-of-test: {what}")


code, _ = told({})
holds("the same workspace is made of something else", code == 0)
code, _ = told({"other/src/lib.rs": "pub fn more() {}\n"})
holds("a crate it is not built from counts", code == 0)
for file, text in {
    "wire/src/lib.rs": "",
    "wire/tests/golden.rs": "#[test]\nfn holds() {}\n",
    "shape/src/lib.rs": "pub fn sides() -> u8 {\n    5\n}\n",
}.items():
    code, said = told({file: text})
    holds(f"an edit of {file} is not told: {said}", code == 1 and file.split("/")[0] in said)
turned_on = FILES["other/Cargo.toml"].replace('"../shape"', '"../shape", features = ["round"]')
code, said = told({"other/Cargo.toml": turned_on})
holds(f"a feature the workspace turns on in what it is built from is not told: {said}", code == 1 and "shape" in said)
print("made-of-test: passed")
