"""Drives main-wire.sh over a small repository of its own: whether main's view-wire is built, by what a change moved."""

import os
import pathlib
import subprocess
import sys
import tempfile

MAIN_WIRE = pathlib.Path(__file__).with_name("main-wire.sh").resolve()
TOOLCHAIN = MAIN_WIRE.parent.parent / "rust-toolchain.toml"
WORKSPACE = '[workspace]\nresolver = "2"\nmembers = ["crates/*"]\n\n[workspace.dependencies]\n'

MAIN = {
    "Cargo.toml": WORKSPACE + 'shapes = { path = "crates/shapes" }\n',
    "rust-toolchain.toml": TOOLCHAIN.read_text(),
    "crates/view-wire/Cargo.toml": '[package]\nname = "view-wire"\nversion = "0.1.0"\nedition = "2024"\n\n[dependencies]\nshapes.workspace = true\n',
    "crates/view-wire/src/lib.rs": "",
    "crates/view-wire/tests/golden.rs": "",
    "crates/shapes/Cargo.toml": '[package]\nname = "shapes"\nversion = "0.1.0"\nedition = "2024"\n\n[features]\nmore = []\n',
    "crates/shapes/src/lib.rs": "",
    "crates/apart/Cargo.toml": '[package]\nname = "apart"\nversion = "0.1.0"\nedition = "2024"\n',
    "crates/apart/src/lib.rs": "",
}

# what the change writes over main, and whether main's samples are then to be written
CHANGES = {
    "nothing": ({}, False),
    "a crate view-wire is not built from": ({"crates/apart/src/lib.rs": "// moved\n"}, False),
    "the version of such a crate, in the lock too": (
        {"crates/apart/Cargo.toml": MAIN["crates/apart/Cargo.toml"].replace("0.1.0", "0.2.0")},
        False,
    ),
    "view-wire": ({"crates/view-wire/src/lib.rs": "// moved\n"}, True),
    "its golden test": ({"crates/view-wire/tests/golden.rs": "// moved\n"}, True),
    "a crate it is built from": ({"crates/shapes/src/lib.rs": "// moved\n"}, True),
    "a feature of such a crate, named in the workspace's manifest alone": (
        {"Cargo.toml": WORKSPACE + 'shapes = { path = "crates/shapes", features = ["more"] }\n'},
        True,
    ),
    "the toolchain": ({"rust-toolchain.toml": TOOLCHAIN.read_text() + "# moved\n"}, True),
}


def run(where, *words, **env):
    ran = subprocess.run(words, cwd=where, env=os.environ | env, capture_output=True, text=True)
    if ran.returncode:
        sys.exit(f"{' '.join(map(str, words))}: {ran.stdout}{ran.stderr}")
    return ran.stdout


def write(where, files):
    for path, text in files.items():
        (where / path).parent.mkdir(parents=True, exist_ok=True)
        (where / path).write_text(text)


def commit(where):
    run(where, "cargo", "generate-lockfile", "--offline")
    run(where, "git", "add", "--all")
    run(where, "git", "-c", "user.name=t", "-c", "user.email=t@t", "commit", "--quiet", "--allow-empty", "--message", "t")


for moved, (files, builds) in CHANGES.items():
    with tempfile.TemporaryDirectory() as folder:
        folder = pathlib.Path(folder)
        here, main, asked = folder / "here", folder / "main", folder / "asked"
        here.mkdir()
        run(here, "git", "init", "--quiet")
        write(here, MAIN)
        commit(here)
        run(here, "git", "worktree", "add", "--quiet", "--detach", main)
        write(here, files)
        commit(here)
        cargo = folder / "cargo"
        cargo.write_text(f'#!/bin/sh\necho "$PWD $WIRE_GOLDEN_OUT" > {asked}\n')
        cargo.chmod(0o755)
        run(here, MAIN_WIRE, main, folder / "out", CARGO=str(cargo), CARGO_TARGET_DIR=str(folder / "target"))
        wrote = asked.read_text().split() if asked.exists() else None
        if wrote != ([str(main.resolve()), str(folder / "out")] if builds else None):
            sys.exit(f"a change that moved {moved}: main's build was asked as {wrote}")
print(f"main-wire: {len(CHANGES)} changes judged")
