#!/usr/bin/env python3
# chat's src/unspaced.rs from a LineBreak.txt: the UAX #14 classes of scripts written without
# spaces, and the marks that join them. Usage: unspaced.py LineBreak.txt > ../src/unspaced.rs
import re
import sys

UNSPACED = {"ID", "CJ", "NS", "SA", "H2", "H3", "JL", "JV", "JT", "AK", "AS", "AP", "VI", "VF"}
JOINING = {"CM", "ZWJ"}

text = open(sys.argv[1], encoding="utf-8").read()
version = ".".join(re.match(r"# LineBreak-(\d+\.\d+\.\d+)\.txt", text).groups())


def ranges(classes):
    found = []
    for line in text.splitlines():
        body = line.split("#", 1)[0].strip()
        if not body:
            continue
        points, cls = (part.strip() for part in body.split(";"))
        if cls not in classes:
            continue
        first, _, last = points.partition("..")
        found.append([int(first, 16), int(last or first, 16)])
    found.sort()
    merged = []
    for first, last in found:
        if merged and first <= merged[-1][1] + 1:
            merged[-1][1] = max(merged[-1][1], last)
        else:
            merged.append([first, last])
    return merged


def table(name, found):
    rows = "".join(f"    ('\\u{{{first:04X}}}', '\\u{{{last:04X}}}'),\n" for first, last in found)
    return f"pub(crate) const {name}: [(char, char); {len(found)}] = [\n{rows}];\n"


classes = " ".join(sorted(UNSPACED))
print(f"//! The UAX #14 line-break classes chat's index reads, from LineBreak-{version}.txt: scripts")
print(f"//! written without spaces ({classes}) and the marks that")
print("//! join them (CM ZWJ). tables/unspaced.py makes this file from that one: make it again.")
print(table("UNSPACED", ranges(UNSPACED)))
print(table("JOINING", ranges(JOINING)), end="")
