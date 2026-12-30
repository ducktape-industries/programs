#!/usr/bin/env python3
# No program, view or guide of ours writes the address people get Ducktape from: a network names its own in its profile
# (crates/app/profile/README.md, "Say where people here get Ducktape"), and code asks `profile_trait::publisher` or
# `follow_publisher`. Our source under /source/ is ours on every network.
import re
import sys
from pathlib import Path

OURS = re.compile(r"https?://(?:dl\.)?ducktape\.industries(?!/source/)")
OWNERS = ("crates/traits/profile/", "crates/app/profile/")
A_TEST = re.compile(r"(^|/)(tests?|testing)(/|\.rs$)|_tests?\.rs$")

root = Path(__file__).resolve().parent.parent
found = []
for path in sorted((root / "crates").rglob("*")):
    name = path.relative_to(root).as_posix()
    if path.suffix not in (".rs", ".md") or name.startswith(OWNERS) or A_TEST.search(name):
        continue
    lines = enumerate(path.read_text().splitlines(), 1)
    found += [f"{name}:{at}: {line.strip()[:160]}" for at, line in lines if OURS.search(line)]
print("\n".join(found) or "the profile alone says where people get Ducktape")
if found:
    sys.exit("Another network's people may run another Ducktape: ask the profile, or write <site>/ in a guide and point to the profile's.")
