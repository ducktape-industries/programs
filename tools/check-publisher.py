#!/usr/bin/env python3
# No program, view or guide of ours writes the address people get Ducktape from: a network names its own in its profile
# (crates/app/profile/README.md, "Say where people here get Ducktape"), and code asks `profile_trait::publisher` or
# `follow_publisher`. Our source under /source/ is ours on every network.
import re
import sys

from crates_here import CRATES, ROOT, crate_of, crates

OURS = re.compile(r"https?://(?:dl\.)?ducktape\.industries(?!/source/)")
# whose word it is: the program that keeps it, by its crates, and not the screen that stands beside them
OWNERS = ("profile", "profile-contract", "profile-describe", "profile-program", "profile-trait")
A_TEST = re.compile(r"(^|/)(tests?|testing)(/|\.rs$)|_tests?\.rs$")

called = {crate.folder: crate.name for crate in crates()}
if gone := set(OWNERS) - set(called.values()):
    sys.exit(f"no crate is called {' or '.join(sorted(gone))}: name who keeps the address by what its crates are called now")
found = []
for path in sorted(CRATES.rglob("*")):
    name = path.relative_to(ROOT).as_posix()
    if path.suffix not in (".rs", ".md") or called.get(crate_of(path, called)) in OWNERS or A_TEST.search(name):
        continue
    lines = enumerate(path.read_text().splitlines(), 1)
    found += [f"{name}:{at}: {line.strip()[:160]}" for at, line in lines if OURS.search(line)]
print("\n".join(found) or "the profile alone says where people get Ducktape")
if found:
    sys.exit("Another network's people may run another Ducktape: ask the profile, or write <site>/ in a guide and point to the profile's.")
