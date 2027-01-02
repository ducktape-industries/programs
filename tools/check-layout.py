#!/usr/bin/env python3
# Each crate stands where README.md, "Crates", says that one looks for it: that list is what this reads, so a new place is
# written there first. Without it two builders put the same thing in two places, and a folder a hundred crates stand in
# side by side says of none what it is.
import re
import sys
import tomllib
from collections import defaultdict

from crates_here import CRATES, ROOT, crates

LISTED = re.compile(r"^## Crates\n(.*?)(?=^## |\Z)", re.M | re.S)
PLACE = re.compile(r"`crates/([\w<>/-]+)`")
WHOLE = ("app", "system")
CALLED = {"roles": "-role", "traits": "-trait", "protocols": "-protocol"}


def places():
    """Each place of README's list, as the pattern of a folder that stands in it."""
    listed = LISTED.search((ROOT / "README.md").read_text())[1]
    heads = [line for line in listed.splitlines() if line.startswith("- `crates/")]
    return {place: re.compile(re.sub(r"<[\w-]+>", r"[\\w-]+", place)) for line in heads for place in PLACE.findall(line.partition(": ")[0])}


def home_of(at):
    """The folder of the app or system program that `at` is a part of."""
    return at[:2] if at[0] in WHOLE and len(at) > 1 else None


def within_its_app(at):
    """A part stands right in its app's folder, and each adapter with its parts in `adapter`."""
    parts = at[2:]
    return len(parts) < 2 or (parts[0] == "adapter" and len(parts) < 4)


def names(at):
    """What a crate at `at` may be called."""
    group, *below = at
    if group in CALLED:
        return ["-".join(below) + CALLED[group]]
    if group == "founding":
        return ["-".join(at), at[-1]]
    return ["-".join(below), at[-1]] if group in (*WHOLE, "testing") else [at[-1]]


def misplaced(here):
    """Why each crate that stands wrong does, by its folder."""
    at = {crate.folder: crate.folder.relative_to(CRATES).parts for crate in here}
    folder_of = {crate.name: crate.folder for crate in here}
    built = {package["name"] for package in tomllib.loads((ROOT / "Cargo.lock").read_text())["package"]}
    offered = (ROOT / "docs/sdk.md").read_text()
    known, linked_by, stood = places(), defaultdict(set), set()
    for crate in here:
        for link in crate.links():
            linked_by[link].add(crate.folder)
    for crate in here:
        folder, path = crate.folder, "/".join(at[crate.folder])
        home = home_of(at[folder])
        place = next((place for place, pattern in known.items() if pattern.fullmatch("/".join(home) if home else path)), None)
        stood.add(place)
        if place is None or (home and not within_its_app(at[folder])):
            yield folder, "README.md, \"Crates\", has no such place"
            continue
        if home and not any((CRATES.joinpath(*home) / part / "Cargo.toml").is_file() for part in ("program", "view")):
            yield folder, f"crates/{'/'.join(home)} holds no `program` and no `view`: it is a part of an app, and stands in that app's folder"
            continue
        if crate.name not in names(at[folder]):
            yield folder, f"it is called {crate.name}, and its folder says {' or '.join(dict.fromkeys(names(at[folder])))}"
        rides = folder_of.get(crate.rides)
        if rides and home != home_of(at[rides]):
            yield folder, f"its screen ships in {crate.rides}'s code (`rides`), so it stands in {rides.relative_to(ROOT)}"
        users = {home_of(at[user]) for user in linked_by[folder]}
        if at[folder][0] == "lib" and len(users) == 1 and None not in users and f"`{crate.name}`" not in offered:
            yield folder, f"only crates/{'/'.join(users.pop())} is built from it, so it stands there"
        if crate.name not in built:
            yield folder, "cargo builds it nowhere: no `members` of Cargo.toml matches its folder and no crate links it"
    for place in sorted(known.keys() - stood - {"vendor"}):
        yield CRATES / place, "README.md, \"Crates\", lists it, and no crate stands there"


if __name__ == "__main__":
    here = crates()
    wrong = [f"{folder.relative_to(ROOT)}: {why}" for folder, why in misplaced(here)]
    print("\n".join(wrong) or f"check-layout: each of {len(here)} crates stands where README.md has one look for it")
    sys.exit(bool(wrong))
