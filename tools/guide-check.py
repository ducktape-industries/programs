#!/usr/bin/env python3
"""Runs what programs' guide ("Build an app of your own") tells someone outside this repository to run, from
this checkout, in an empty folder: every block marked `sh run`, and each `diff run` applied, in the
order the page has them, but for one word: what the page packs to ship is packed with `pack.sh --fast`
here, since nothing ships from a check. Beside the page, `make new-program` and `make new-view` in a checkout of
their own, whose crates must build and test. The page packs a program and then its next versions, the
second an update of the first; last, release's judge has to set the second over the first with nobody asked.
Of the SDK it builds, a second run in the same FOLDER builds again only what changed since.
  tools/guide-check.py [FOLDER]   FOLDER (target/guide-check if omitted) is emptied first
"""

import json
import os
import pathlib
import re
import shutil
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
GUIDE = ROOT / "crates/system/programs/README.md"
BLOCK = re.compile(r"^```(sh|diff) run\n(.*?)^```$", re.M | re.S)
NETWORK = "duckpond-725bcad1"
# What is built here, and in the folder: the last names of each are what the page has the reader link beside.
ASKS_AN_AGENT = ("agents-trait", "conversation", "messaging-trait", "other-messaging", "question-view", "questions-trait", "resource-trait")
BUILT = ((ROOT, ("pack", "release", *ASKS_AN_AGENT)), (ROOT / "examples", ("tally", "tally-program", "tally-describe", "tally-view")))
INTERFACES = pathlib.PurePosixPath("crates/sdk/founding/interfaces")
PACKED = ("tally-1.wasm", "tally-2.wasm")
PACK = "../programs/tools/pack.sh "
CARGO = os.environ.get("CARGO", "cargo")
JUDGED = "tests::an_update_packed_outside_this_repository_is_set_with_no_review"
AUTHOR = {f"GIT_{who}_{what}": f"guide-check{at}" for who in ("AUTHOR", "COMMITTER") for what, at in (("NAME", ""), ("EMAIL", "@localhost"))}
WASM = ("--target", "wasm32-unknown-unknown", "--profile", "fast")


def main(folder):
    shutil.rmtree(folder, ignore_errors=True)
    empty = folder / "empty"
    empty.mkdir(parents=True)
    env = outside(folder)
    steps = (step(kind, body) for kind, body in BLOCK.findall(GUIDE.read_text()))
    script = "\n".join(['cargo() { command $CARGO "$@"; }', *steps])
    sdk = scaffolded(folder, env)
    own = env | {"CARGO_TARGET_DIR": str(target_dir())}
    tested = packages("scaffolded", "scaffolded-contract", "scaffolded-view")
    built = packages("scaffolded-program", "scaffolded-describe", "scaffolded-view")
    beside(
        ("the guide's commands", ["bash", "-euxo", "pipefail", "-c", script], empty, env),
        ("the scaffold's tests", [*CARGO.split(), "test", "--locked", *tested], sdk, own),
        ("the scaffold's wasm", [*CARGO.split(), "build", "--locked", *WASM, *built], sdk, own),
    )
    old, new = (str(empty / name) for name in PACKED)
    judge = ["test", "--locked", "-p", "release", "--lib", "--", "--ignored", "--exact", JUDGED]
    run([*CARGO.split(), *judge], sdk, own | {"LIVE_CODE": old, "RELEASED_CODE": new})
    print("guide-check: the guide's commands run in an empty folder, its update is set by itself, and the scaffold builds here")


def step(kind, body):
    match kind:
        case "sh":
            return body.replace(PACK, f"{PACK}--fast ")
        case "diff":
            return f"git apply <<'CHANGE'\n{body}CHANGE\n"


# What the reader's machine has, over this one's: a git and a cargo home of its own, and forge's
# programs repository as this checkout's files. Core is the real one, at the commit the lock names.
def outside(folder):
    held = folder / "programs.git"
    hooks = folder / "hooks"
    env = dict(os.environ, **AUTHOR, CARGO=CARGO, CARGO_HOME=str(cargo_home(folder)), CARGO_TARGET_DIR=str(target_dir() / "guide"), GIT_CONFIG_GLOBAL=str(folder / "gitconfig"))
    commit_of_this_checkout(held, env)
    hooks.mkdir()
    (hooks / "post-checkout").write_text(f'#!/bin/sh\nexec "{sys.executable}" "{pathlib.Path(__file__).resolve()}" --age .\n')
    (hooks / "post-checkout").chmod(0o755)
    core_as_pinned = f"duck://{NETWORK}/forge/core"
    settings = {f"url.file://{held}.insteadOf": f"duck://{NETWORK}/forge/programs", f"url.{core_as_pinned}.insteadOf": core_as_pinned, "core.hooksPath": str(hooks)}
    if node := os.environ.get("DUCKTAPE_NODE"):
        settings[f"duck.{NETWORK}.node"] = node
    count = int(env.get("GIT_CONFIG_COUNT", 0))
    for at, (key, value) in enumerate(settings.items(), count):
        env |= {f"GIT_CONFIG_KEY_{at}": key, f"GIT_CONFIG_VALUE_{at}": value}
    return env | {"GIT_CONFIG_COUNT": str(count + len(settings))}


# One commit with no parent, over this checkout's objects: the checkout may be shallow, hold changes no
# commit has, or carry an index git has yet to refresh, so an index of this run's own reads the files.
# Its id is its files' alone, and a file none of these builds reads is empty in it, so the SDK stays the
# same git dependency from one run to the next until a crate they link changes, and cargo builds it once.
def commit_of_this_checkout(held, env):
    index = os.environ | {"GIT_INDEX_FILE": str(held.with_suffix(".index"))}
    run(["git", "read-tree", "HEAD"], ROOT, index)
    run(["git", "add", "--all"], ROOT, index)
    empty = said(["git", "hash-object", "-w", os.devnull])
    crates = linked()
    entries = [entry.split("\t") for entry in said(["git", "ls-files", "--stage", "-z"], index).split("\0") if entry]
    emptied = [f"100644 {empty}\t{path}" for _, path in entries if unread(path, crates)]
    subprocess.run(["git", "update-index", "--index-info"], cwd=ROOT, env=index, check=True, text=True, input="\n".join(emptied) + "\n")
    tree = said(["git", "write-tree"], index)
    objects = said(["git", "rev-parse", "--path-format=absolute", "--git-path", "objects"])
    run(["git", "init", "--quiet", "--bare", "--initial-branch=main", str(held)], ROOT, env)
    (held / "objects/info/alternates").write_text(objects + "\n")
    bare = ["git", f"--git-dir={held}"]
    still = env | {"GIT_AUTHOR_DATE": "@0 +0000", "GIT_COMMITTER_DATE": "@0 +0000"}
    commit = said([*bare, "commit-tree", tree, "-m", "the SDK"], still)
    run([*bare, "update-ref", "refs/heads/main", commit], ROOT, env)


# Every crate's folder, and whether these builds link it, as the manifests and Cargo.lock have it. BUILT
# names what they build; a crate it leaves out is empty to its reader, whose build then fails.
def linked():
    folders = {}
    for workspace, names in BUILT:
        about = json.loads(said(["cargo", "metadata", "--locked", "--format-version", "1", "--manifest-path", str(workspace / "Cargo.toml")]))
        nodes = {node["id"]: node["deps"] for node in about["resolve"]["nodes"]}
        tested = {package["id"] for package in about["packages"] if package["name"] in names}
        reached, todo = set(), list(tested)
        while todo:
            crate = todo.pop()
            if crate not in reached:
                reached.add(crate)
                todo += [dep["pkg"] for dep in nodes[crate] if crate in tested or any(kind["kind"] != "dev" for kind in dep["dep_kinds"])]
        for package in about["packages"]:
            folder = pathlib.Path(package["manifest_path"]).parent
            if folder.is_relative_to(ROOT):
                folder = folder.relative_to(ROOT)
                folders[folder] = folders.get(folder, False) or package["id"] in reached
    return folders


# Of what lies in no crate, the page's commands read the build's files and the tools, never prose or a workflow.
# Of a crate these builds leave out, `pack` reads the interfaces of the programs the page's view asks.
def unread(path, crates):
    path = pathlib.PurePosixPath(path)
    if path.name in ("Cargo.toml", "Cargo.lock") or path.is_relative_to(INTERFACES):
        return False
    crate = next((folder for folder in path.parents if folder in crates), None)
    if crate is None:
        return path.suffix == ".md" or path.parts[0] in ("docs", ".forge")
    return not crates[crate]


# Git runs this in every clone the reader makes: its files get this checkout's times, since cargo would
# build all of a clone again whose files are as new as the clone.
def age(clone):
    for file in clone.rglob("*"):
        here = ROOT / file.relative_to(clone)
        if file.is_file() and here.is_file():
            times = here.stat()
            os.utime(file, ns=(times.st_atime_ns, times.st_mtime_ns))


# This machine's own, but for what it holds of the programs repository: its database is a copy, which
# has the older commits core builds against and takes the one above, and its checkouts start empty.
def cargo_home(folder):
    for workspace in (ROOT, ROOT / "examples"):
        run(["cargo", "fetch", "--locked"], workspace, None)
    held = pathlib.Path(os.environ.get("CARGO_HOME", pathlib.Path.home() / ".cargo"))
    home = folder / "cargo"
    for kept in (*held.glob("[a-z]*"), *held.glob("git/db/*"), *held.glob("git/checkouts/*")):
        own = home / kept.relative_to(held)
        own.parent.mkdir(parents=True, exist_ok=True)
        if kept.name.startswith("programs-"):
            if kept.parent.name == "db":
                shutil.copytree(kept, own, symlinks=True)
        elif kept.name != "git":
            own.symlink_to(kept.resolve())
    return home


# A checkout of its own with a program and a view scaffolded in it: the page packs from the one it cloned,
# whose Cargo.lock has to stay as it came. The new crates enter this one's here, once, so that neither
# build of them writes it under the other.
def scaffolded(folder, env):
    sdk = folder / "scaffold"
    run(["git", "clone", "--quiet", f"duck://{NETWORK}/forge/programs", str(sdk)], folder, env)
    run(["make", "new-program", "NAME=scaffolded"], sdk, env)
    run(["make", "new-view", "NAME=scaffolded-view"], sdk, env)
    subprocess.run(["cargo", "metadata", "--format-version", "1"], cwd=sdk, env=env, check=True, stdout=subprocess.DEVNULL)
    return sdk


# Each builds in a folder no other builds in: the page in a target of its own, the scaffold's tests in the
# host's folder of this job's target and its wasm in wasm32's. All of them end before one that failed is said.
def beside(*jobs):
    running = [(name, subprocess.Popen(command, cwd=folder, env=env)) for name, command, folder, env in jobs]
    failed = [name for name, one in running if one.wait()]
    if failed:
        sys.exit(f"guide-check: {' and '.join(failed)} failed")


def packages(*names):
    return [arg for name in names for arg in ("-p", name)]


def target_dir():
    return pathlib.Path(os.environ.get("CARGO_TARGET_DIR", ROOT / "target")).absolute()


def run(command, folder, env):
    subprocess.run(command, cwd=folder, env=env, check=True)


def said(command, env=None):
    return subprocess.run(command, cwd=ROOT, env=env, check=True, stdout=subprocess.PIPE, text=True).stdout.strip()


if __name__ == "__main__":
    match sys.argv[1:]:
        case ["--age", clone]:
            age(pathlib.Path(clone))
        case [folder]:
            main(pathlib.Path(folder).absolute())
        case []:
            main(target_dir() / "guide-check")
        case _:
            sys.exit(__doc__)
