#!/usr/bin/env python3
# words' src/unspaced.rs from LineBreak.txt and Scripts.txt: the letters of scripts written without
# spaces, and those scripts' marks. Usage: unspaced.py LineBreak.txt Scripts.txt > ../src/unspaced.rs
import bisect
import re
import sys

LETTERS = {"ID", "CJ", "NS", "SA", "H2", "H3", "JL", "JV", "JT", "AK", "AS", "AP"}
MARKS = {"CM", "VI", "VF"}
SPACED = {"AL", "HL"}
SHARED = {"Common", "Inherited", "Unknown"}


def rows(path):
    text = open(path, encoding="utf-8").read()
    found = []
    for line in text.splitlines():
        body = line.split("#", 1)[0].strip()
        if not body:
            continue
        points, value = (part.strip() for part in body.split(";"))
        first, _, last = points.partition("..")
        found.append((int(first, 16), int(last or first, 16), value))
    return text.splitlines()[0], sorted(found)


def merged(spans):
    out = []
    for first, last in sorted(spans):
        if out and first <= out[-1][1] + 1:
            out[-1][1] = max(out[-1][1], last)
        else:
            out.append([first, last])
    return out


line_break_title, line_breaks = rows(sys.argv[1])
scripts_title, scripts = rows(sys.argv[2])
starts = [first for first, _, _ in scripts]


def script_of(point):
    at = bisect.bisect_right(starts, point) - 1
    first, last, script = scripts[at] if at >= 0 else (0, -1, "Unknown")
    return script if first <= point <= last else "Unknown"


letters = merged((first, last) for first, last, cls in line_breaks if cls in LETTERS)
def points_by_script(classes):
    counts = {}
    for first, last, cls in line_breaks:
        if cls in classes:
            for point in range(first, last + 1):
                script = script_of(point)
                counts[script] = counts.get(script, 0) + 1
    return counts


unspaced_counts = points_by_script(LETTERS)
spaced_counts = points_by_script(SPACED)
letter_scripts = {
    script
    for script, count in unspaced_counts.items()
    if script not in SHARED and count > spaced_counts.get(script, 0)
}
marks = merged(
    (point, point)
    for first, last, cls in line_breaks
    if cls in MARKS
    for point in range(first, last + 1)
    if script_of(point) in letter_scripts
)


def table(name, found):
    rows = "".join(f"    ('\\u{{{first:04X}}}', '\\u{{{last:04X}}}'),\n" for first, last in found)
    return f"pub(crate) const {name}: [(char, char); {len(found)}] = [\n{rows}];\n"


versions = [re.search(r"-(\d+\.\d+\.\d+)\.txt", title).group(1) for title in (line_break_title, scripts_title)]
assert versions[0] == versions[1], versions
print(f"//! Letters of scripts written without spaces (UAX #14 {' '.join(sorted(LETTERS))}) and")
print(f"//! those scripts' marks ({' '.join(sorted(MARKS))}), from LineBreak and Scripts {versions[0]}:")
print("//! tables/unspaced.py makes this file from those two. Make it again; don't edit it.")
print(table("UNSPACED_LETTERS", letters))
print(table("UNSPACED_MARKS", marks), end="")
print(f"# scripts: {' '.join(sorted(letter_scripts))}", file=sys.stderr)
