#!/usr/bin/env python3
"""Writes the icons a canvas is drawn with, from the Lucide icons the app carries.

    tools/icon-table.py <gpui-kit-assets> crates/app/canvas/icons

gpui-kit-assets is the crate the app takes its icons from, of the version its Cargo.lock names. An
icon is one line of lucide.tsv: its name, a tab, and its lines as SVG path words in a square of 24,
drawn 2 thick with round ends. An icon that is drawn any other way is not Lucide's and is left out.
Run it again when the app takes another version of that crate.
"""
import pathlib
import re
import shutil
import sys

DRAWN = ('viewBox="0 0 24 24"', 'fill="none"', 'stroke-width="2"', 'stroke-linecap="round"')

NUMBER = r"-?(?:\d+\.?\d*|\.\d+)"


def number(value):
    return f"{value:.4f}".rstrip("0").rstrip(".")


def ellipse(cx, cy, rx, ry):
    across = number(2 * rx)
    radii = f"{number(rx)} {number(ry)}"
    return f"M{number(cx - rx)} {number(cy)}a{radii} 0 1 0 {across} 0a{radii} 0 1 0-{across} 0z"


def rect(x, y, wide, high, rx, ry):
    if not rx or not ry:
        return f"M{number(x)} {number(y)}h{number(wide)}v{number(high)}h-{number(wide)}z"
    turn = f"a{number(rx)} {number(ry)} 0 0 1 "
    across, down = number(wide - 2 * rx), number(high - 2 * ry)
    corners = [f"{number(a)} {number(b)}" for a, b in ((rx, ry), (-rx, ry), (-rx, -ry), (rx, -ry))]
    return (
        f"M{number(x + rx)} {number(y)}h{across}{turn}{corners[0]}v{down}{turn}{corners[1]}"
        f"h-{across}{turn}{corners[2]}v-{down}{turn}{corners[3]}z"
    )


def begun(words):
    """The same path where another comes before it, from whose end a small m would count."""
    from_there = re.match(rf"m\s*({NUMBER}[\s,]*{NUMBER})\s*,?(.*)", words, re.S)
    if not from_there:
        return words
    start, rest = from_there.groups()
    goes_on = rest[:1] and not rest[0].isalpha()
    return f"M{start}{'l' if goes_on else ''}{rest}"


def path(tag, said):
    def at(name, other=0.0):
        return float(said.get(name, other))

    if tag == "path":
        return begun(said["d"])
    if tag == "circle":
        return ellipse(at("cx"), at("cy"), at("r"), at("r"))
    if tag == "ellipse":
        return ellipse(at("cx"), at("cy"), at("rx"), at("ry"))
    if tag == "rect":
        rx = at("rx", said.get("ry", 0))
        return rect(at("x"), at("y"), at("width"), at("height"), rx, at("ry", rx))
    if tag == "line":
        return f"M{said['x1']} {said['y1']}L{said['x2']} {said['y2']}"
    if tag in ("polyline", "polygon"):
        return f"M{said['points']}{'z' if tag == 'polygon' else ''}"
    sys.exit(f"an icon is drawn with a {tag}, which this doesn't read")


def is_outside(words):
    """Whether a line begins outside the square: Lucide left one there, which nobody sees."""
    begins = re.match(rf"M\s*({NUMBER})[\s,]*({NUMBER})", words).groups()
    return any(not 0 <= float(place) <= 24 for place in begins)


def lines(svg):
    head, body = re.search(r"<svg([^>]*)>(.*)</svg>", svg, re.S).groups()
    if not all(said in head for said in DRAWN):
        return None
    if "opacity=" in body:
        return None
    parts = re.findall(r"<(\w+)([^>]*?)/?>", body)
    drawn = (path(tag, dict(re.findall(r'([\w-]+)="([^"]*)"', said))) for tag, said in parts)
    return "".join(words for words in drawn if not is_outside(words))


def main():
    crate, out = map(pathlib.Path, sys.argv[1:])
    icons = [(file.stem, lines(file.read_text())) for file in (crate / "assets/icons").glob("*.svg")]
    drawn = sorted((name, said) for name, said in icons if said)
    (out / "lucide.tsv").write_text("".join(f"{name}\t{said}\n" for name, said in drawn))
    shutil.copy(crate / "LICENSE-LUCIDE", out)
    print(len(drawn), "icons; left out:", ", ".join(sorted(name for name, said in icons if not said)))


main()
