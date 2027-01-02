#!/usr/bin/env python3
"""Writes a new program or view: examples/tally and examples/tally/view under another name, so what
it writes is what this repository builds, tests and packs (tools/guide-check.py).
  tools/scaffold.py workspace OWNER/NAME FOLDER   a repository of its own: the program NAME and its
                                                  view, on the SDK at this checkout's commit
  tools/scaffold.py program NAME                  crates/app/NAME, in this repository
  tools/scaffold.py view NAME-view                crates/app/NAME/view, the view that rides NAME
"""

import json
import os
import pathlib
import re
import shutil
import subprocess
import sys
import tomllib

ROOT = pathlib.Path(__file__).resolve().parent.parent
EXAMPLES = ROOT / "examples"
PUBLISHER = "ducktape-industries"
WORD = "[a-z0-9]+(-[a-z0-9]+)*"
MEMBER = re.compile(r"^([a-z0-9-]+) = \{ workspace = true \}$", re.M)
# who links every program of this repository to read what its code carries, and how each line ends
SEATS = {ROOT / "crates/founding/Cargo.toml": "", ROOT / "crates/founding/program-parts/Cargo.toml": ", optional = true"}
LINK = re.compile(r'^[a-z0-9-]+ = \{ path = "(?:\.\./)+(?:system|app)/')


def main(args):
    match args:
        case ["workspace", program, folder]:
            workspace(program, pathlib.Path(folder))
        case ["program", name]:
            family_first(name)
            inside("tally", ROOT / "crates/app" / name, name)
            link(name)
            fmt(ROOT, name)
            print(f"""crates/app/{name}, and its line in {' and '.join(str(seat.relative_to(ROOT)) for seat in SEATS)}; the workspace, the Makefile and founding find it by its folder.
Next:
  1. write what it keeps and does in place of the things it counts; `make dev P={name}` builds and tests it
  2. `make new-view NAME={name}-view` for its screen
  3. offer it, or say why it is offered nowhere, in crates/founding/catalog.toml
  4. `INTERFACES_WRITE=1 cargo test -p founding --test schema` writes its interface, which its change commits""")
        case ["view", name] if name.endswith("-view"):
            program = name.removesuffix("-view")
            if not (ROOT / "crates/app" / program).is_dir():
                sys.exit(f"crates/app/{program} is not there: make new-program NAME={program} first")
            inside("tally/view", ROOT / "crates/app" / program / "view", program)
            for_speed(name)
            fmt(ROOT, name)
            print(f"""crates/app/{program}/view, the crate {name}, which ships riding {program} ([package.metadata.ducktape] in its Cargo.toml), and its line in Cargo.toml, which builds it for speed.
Next: read crates/sdk/view/DESIGN.md and draw what {program} answers, then `make dev P={program} V={name}` tests both, builds them and gates the view, and `tools/screens.py {name}` draws its screens to look at""")
        case _:
            sys.exit(__doc__)


def workspace(program, folder):
    owner, slash, name = program.partition("/")
    if not slash or not named(owner):
        sys.exit(f"{program}: a program's id is <owner>/<name>, each lowercase words joined by '-'")
    fresh(folder, name)
    git = ["git", "-C", str(ROOT)]
    changed = subprocess.run([*git, "status", "--porcelain"], check=True, capture_output=True, text=True).stdout
    if changed:
        sys.exit(f"{ROOT} has changes no commit holds, and the new workspace takes the SDK by commit:\n{changed}")
    head = subprocess.run([*git, "rev-parse", "HEAD"], check=True, capture_output=True, text=True).stdout.strip()
    core = tomllib.loads((ROOT / "Cargo.toml").read_text())["workspace"]["dependencies"]["abi"]["git"]
    source = core.removesuffix("/core") + "/programs"
    copy("tally", folder / name, owner, name)
    manifest = (EXAMPLES / "Cargo.toml").read_text()
    manifest = re.sub(r'path = "\.\./[^"]*"', f'git = "{source}", rev = "{head}"', manifest)
    (folder / "Cargo.toml").write_text(renamed(manifest, ".toml", owner, name))
    (folder / "Cargo.lock").write_text(renamed((EXAMPLES / "Cargo.lock").read_text(), ".toml", owner, name))
    (folder / ".cargo").mkdir()
    shutil.copy(ROOT / ".cargo/config.toml", folder / ".cargo/config.toml")
    shutil.copy(ROOT / "rust-toolchain.toml", folder / "rust-toolchain.toml")
    (folder / ".gitignore").write_text("/target\n")
    if subprocess.run(["cargo", "fetch"], cwd=folder).returncode:
        sys.exit(f"{folder} is written, and cargo could not fetch the SDK from {source}: git has to be told where that address is read, or run git-remote-duck with a node that answers this computer (programs' guide, \"Get the source, and a repository of your own\")")
    subprocess.run(["cargo", "fmt", "--all"], cwd=folder, check=True)
    print(f"{folder}: the program {program} and its view, on the SDK at {head}")


def inside(crate, folder, name):
    fresh(folder, name)
    copy(crate, folder, PUBLISHER, name, without="tally/view/" if crate == "tally" else None)
    shutil.rmtree(folder / "examples", ignore_errors=True)
    held = tomllib.loads((ROOT / "Cargo.toml").read_text())["workspace"]["dependencies"]
    taken = tomllib.loads((EXAMPLES / "Cargo.toml").read_text())["workspace"]["dependencies"]
    for manifest in folder.rglob("Cargo.toml"):

        def dependency(line):
            crate = line[1]
            if crate in held:
                return line[0]
            path = taken[crate.replace(name, "tally", 1) if crate.startswith(name) else crate]["path"]
            target = (EXAMPLES / path).resolve()
            if target.is_relative_to(EXAMPLES):
                target = ROOT / "crates/app" / target.relative_to(EXAMPLES).as_posix().replace("tally", name, 1)
            return f'{crate} = {{ path = "{os.path.relpath(target, manifest.parent)}" }}'

        links = manifest.read_text().replace("parts = { workspace = true }\n", "")
        manifest.write_text(MEMBER.sub(dependency, links))


def fresh(folder, name):
    if not named(name):
        sys.exit(f"{name}: a crate name is lowercase words joined by '-'")
    if folder.exists() and any(folder.iterdir()):
        sys.exit(f"{folder} is there already")
    folder.mkdir(parents=True, exist_ok=True)


# related programs stand together in every list (crates/system/programs/README.md, "Choose its name")
def family_first(name):
    linked = [line for line in next(iter(SEATS)).read_text().splitlines() if LINK.match(line)]
    families = {line.partition(" ")[0].partition("-")[0] for line in linked}
    words = name.split("-")
    if words[-1] in families and words[0] not in families:
        sys.exit(f"{name}: the family comes first, so that it stands beside {words[-1]} in every list: {'-'.join([words[-1], *words[:-1]])}")


def named(word):
    return re.fullmatch(WORD, word)


def copy(crate, folder, owner, name, without=None):
    files = subprocess.run(["git", "ls-files", crate], cwd=EXAMPLES, check=True, capture_output=True, text=True)
    for file in files.stdout.splitlines():
        if without and file.startswith(without):
            continue
        source = EXAMPLES / file
        target = folder / pathlib.Path(file).relative_to(crate)
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_text(renamed(source.read_text(), source.suffix, owner, name))


def renamed(text, suffix, owner, name):
    text = text.replace(f"{PUBLISHER}/tally", f"{owner}/{name}")
    text = text.replace("Tally", "".join(word.capitalize() for word in name.split("-")))
    if suffix == ".rs":
        text = re.sub(r"tally(?=_|::)", name.replace("-", "_"), text)
    return text.replace("tally", name)


def link(name):
    for seat, end in SEATS.items():
        lines = seat.read_text().splitlines()
        links = sorted([line for line in lines if LINK.match(line)] + [f'{name} = {{ path = "{os.path.relpath(ROOT / "crates/app" / name, seat.parent)}"{end} }}'])
        seat.write_text("\n".join([line for line in lines if not LINK.match(line)] + links) + "\n")


def for_speed(name):
    manifest = ROOT / "Cargo.toml"
    shared = "[profile.release.package.view]\n"
    own = f"[profile.release.package.{name}]\nopt-level = 3\n"
    manifest.write_text(manifest.read_text().replace(shared, own + shared))


def fmt(root, name):
    ours = [package for package in packages(root) if package == name or package.startswith(name + "-")]
    subprocess.run(["cargo", "fmt", *(arg for package in ours for arg in ("-p", package))], cwd=root, check=True)


def packages(root):
    listed = subprocess.run(["cargo", "metadata", "--no-deps", "--format-version", "1"], cwd=root, check=True, capture_output=True, text=True)
    return [package["name"] for package in json.loads(listed.stdout)["packages"]]


main(sys.argv[1:])
