#!/usr/bin/env python3
# crates/vendor/grida holds files of Grida's own, and none of them is ours to look after: each is, byte for byte, the
# one Grida published at the commit crates/vendor/grida/upstream.toml names, and only json/ has lines of ours, all of
# them in json/changes.patch (crates/vendor/grida/README.ducktape.md).
#   tools/check-grida.py                      holds every file to that, with no network and in a second
#   tools/check-grida.py take <clone> [commit]  takes upstream/ anew from a clone of its repository, at `commit`
import hashlib
import subprocess
import sys
import tempfile
import tomllib
from pathlib import Path

FOLDER = Path(__file__).resolve().parent.parent / "crates/vendor/grida"
LIST = FOLDER / "upstream.toml"
listed = tomllib.loads(LIST.read_text())


def blob(content):
    """The id git, and so Grida's own repository, has for a file."""
    return hashlib.sha1(b"blob %d\0" % len(content) + content).hexdigest()


def held(folder):
    return {str(path.relative_to(folder)): path.read_bytes() for path in folder.rglob("*") if path.is_file()}


def json_as_published():
    """The files of json/ with our lines taken back out."""
    with tempfile.TemporaryDirectory() as work:
        for name in listed["json"]["files"]:
            Path(work, name).write_bytes((FOLDER / "json" / name).read_bytes())
        patch = str(FOLDER / "json/changes.patch")
        subprocess.run(["git", "apply", "--reverse", "--unsafe-paths", patch], check=True, cwd=work)
        return held(Path(work))


def check():
    wrong = []
    for name, files in (("upstream", held(FOLDER / "upstream")), ("json", json_as_published())):
        published = listed[name]["files"]
        wrong += [f"{name}/{path} is not in upstream.toml" for path in sorted(files.keys() - published.keys())]
        wrong += [f"{name}/{path} is missing" for path in sorted(published.keys() - files.keys())]
        both = sorted(files.keys() & published.keys())
        wrong += [f"{name}/{path} is not the file Grida published" for path in both if blob(files[path]) != published[path]]
    print("\n".join(wrong) or "Grida's files are as Grida published them")
    return bool(wrong)


def take(clone, commit):
    from_ = listed["upstream"]
    commit = subprocess.run(["git", "-C", clone, "rev-parse", f"{commit}^{{commit}}"], check=True, capture_output=True, text=True).stdout.strip()
    ids = {}
    for path in sorted(from_["files"]):
        theirs = path if path.startswith("LICENSE") else f"{from_['folder']}/{path}"
        shown = subprocess.run(["git", "-C", clone, "show", f"{commit}:{theirs}"], check=True, capture_output=True)
        place = FOLDER / "upstream" / path
        place.parent.mkdir(parents=True, exist_ok=True)
        place.write_bytes(shown.stdout)
        ids[path] = blob(shown.stdout)
    text = LIST.read_text().replace(from_["commit"], commit)
    for path, was in from_["files"].items():
        text = text.replace(f'"{path}" = "{was}"', f'"{path}" = "{ids[path]}"')
    LIST.write_text(text)


match sys.argv[1:]:
    case []:
        sys.exit(check())
    case ["take", clone]:
        take(clone, listed["upstream"]["commit"])
    case ["take", clone, commit]:
        take(clone, commit)
    case _:
        sys.exit("usage: tools/check-grida.py [take <clone> [commit]]")
