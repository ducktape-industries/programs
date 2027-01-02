#!/usr/bin/env python3
"""A view's screens as pictures, drawn as the app draws them, so that whoever builds it sees it before
anybody else does: every state its `screens` test names, on a computer and on a phone, light and dark,
laid out on a few sheets. Run it in the workspace that holds the view.
  tools/screens.py VIEW_CRATE [FOLDER]   the sheets land in target/screens/VIEW_CRATE. With FOLDER, a
                                         folder of the network's files such as /shared/screens, they are
                                         put there too, by the `ducktape` of an agent's shell, for its
                                         `image_view` and for people
  tools/screens.py guide FOLDER          puts the pictures of crates/sdk/view/DESIGN.md there
It draws with `ducktape-screens` out of the newest release of whoever this network's people get their
Ducktape from. The network says who that is; where no `ducktape` can ask it, as in a compute run,
PUBLISHER names the site. DUCKTAPE_SCREENS names a `ducktape-screens` to draw with instead.
"""

import hashlib
import json
import os
import pathlib
import platform
import shutil
import subprocess
import sys
import tempfile
import urllib.request

UNLESS_NAMED = "https://ducktape.industries"
PICTURES = pathlib.Path(__file__).resolve().parent.parent / "crates/sdk/view/design"
KINDS = {("Linux", "x86_64"): "linux-x86_64", ("Linux", "aarch64"): "linux-aarch64", ("Darwin", "arm64"): "macos-aarch64"}
FILES = "ducktape-industries/files"
CHUNK = 1 << 20


def main(args):
    match args:
        case ["guide", folder]:
            pictures = {f"{folder}/design-{picture.name}": picture for picture in sorted(PICTURES.glob("*.png"))}
            put(pictures, "The pictures of the design guide")
            print("Look at each of these:", *pictures, sep="\n")
        case [view] if not view.startswith("-"):
            told((sheet, shows) for _, sheet, shows in drawn(view))
        case [view, folder]:
            sheets = drawn(view)
            put({f"{folder}/{name}": sheet for name, sheet, _ in sheets}, "How the screens look now")
            told((f"{folder}/{name}", shows) for name, _, shows in sheets)
        case _:
            sys.exit(__doc__)


def told(sheets):
    print("Look at each of these:", *(f"{sheet}: {shows}" for sheet, shows in sheets), sep="\n")


def drawn(view):
    metadata = subprocess.run(["cargo", "metadata", "--no-deps", "--format-version", "1"], check=True, stdout=subprocess.PIPE)
    keep = pathlib.Path(json.loads(metadata.stdout)["target_directory"]) / "screens"
    out = keep / view
    shutil.rmtree(out, ignore_errors=True)
    out.mkdir(parents=True)
    drawer = os.environ.get("DUCKTAPE_SCREENS") or released(keep)
    subprocess.run(["cargo", "test", "--quiet", "-p", view, "screens"], env=os.environ | {"SHOTS": str(out)}, check=True)
    kept = sorted(manifest.parent for manifest in out.glob("**/manifest.json"))
    if not kept:
        sys.exit(f"no test of {view} keeps its screens: write one as examples/tally/view/src/tests/screens.rs does")
    said = [subprocess.run([drawer, str(screens)], check=True, stdout=subprocess.PIPE, text=True).stdout for screens in kept]
    named = [line.split(": ", 1) for lines in said for line in lines.splitlines()]
    sheets = [(pathlib.Path(sheet), shows) for sheet, shows in named]
    return [(named_after(sheet.relative_to(out)), sheet, shows) for sheet, shows in sheets]


# chat/room/sheet-1.png is chat-room-1.png
def named_after(sheet):
    return "-".join(sheet.parent.parts) + sheet.name.removeprefix("sheet")


def released(keep):
    kind = KINDS.get((platform.system(), platform.machine()))
    release = f"{publisher()}/ducktape/release.json"
    with fetched(release) as answer:
        built = json.load(answer).get("screens", {}).get(kind)
    if not built:
        sys.exit(f"{release} names no ducktape-screens for {platform.system()} on {platform.machine()}")
    drawer = keep / f"ducktape-screens-{built['sha256'][:16]}"
    if not drawer.exists():
        with fetched(built["url"]) as answer:
            program = answer.read()
        if hashlib.sha256(program).hexdigest() != built["sha256"]:
            sys.exit(f"{built['url']} is not the file its release names")
        drawer.write_bytes(program)
        drawer.chmod(0o755)
    return str(drawer)


# The site this network's people get their Ducktape from, as its profile says.
def publisher():
    if site := os.environ.get("PUBLISHER"):
        return site
    if not shutil.which("ducktape"):
        sys.exit("there is no `ducktape` here to ask where this network's people get theirs: name the site in PUBLISHER")
    filled = {seat["role"]: seat["program"] for seat in ducktape("query", "programs", json.dumps("filled"))["reply"]["filled"]}
    if "profile" not in filled:
        return UNLESS_NAMED
    entries = ducktape("query", filled["profile"], json.dumps({"entries": {"names": ["publisher"]}}))["reply"]["entries"]
    named = dict(entries)["publisher"]
    return named["text"] if named else UNLESS_NAMED


def fetched(url):
    # under a name of its own: the release's host refuses the one Python goes by
    return urllib.request.urlopen(urllib.request.Request(url, headers={"User-Agent": "ducktape-screens"}))


def put(pictures, why):
    changes = [{"put": {"path": path, "exec": False, "meta": [], "content": chunks(picture)}} for path, picture in pictures.items()]
    head = ducktape("query", FILES, json.dumps("head"))["reply"]["head"]["id"]
    ducktape("call", FILES, json.dumps({"commit": {"base": head, "message": why, "changes": changes}}))


def chunks(picture):
    held = []
    with picture.open("rb") as whole:
        while part := whole.read(CHUNK):
            with tempfile.NamedTemporaryFile() as chunk:
                chunk.write(part)
                chunk.flush()
                held.append(ducktape("blob", "put", "chunk", chunk.name)["in_network_call"])
    return {"chunks": {"size": picture.stat().st_size, "chunks": held}}


def ducktape(*words):
    said = subprocess.run(["ducktape", *words], capture_output=True, text=True)
    return json.loads(said.stdout) if said.returncode == 0 else sys.exit(said.stdout + said.stderr)


if __name__ == "__main__":
    main(sys.argv[1:])
