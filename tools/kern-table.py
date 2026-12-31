#!/usr/bin/env python3
"""Writes what Canvas kerns by when it measures words, from the app's Instrument Sans.

    tools/kern-table.py <app>/assets/fonts crates/app/canvas-view/src/drawing/kern.bin

For each of the four weights, for every pair of letters from a space to a tilde, the thousandths
of the letter size the face's `kern` pairs move the second letter by: a big-endian i16 a pair, the
left letter's row first. Run it again when the app carries another cut of the face.
"""
import struct
import sys

WEIGHTS = ("Regular", "Medium", "SemiBold", "Bold")
LETTERS = range(0x20, 0x7F)


def read(data, at, form):
    return struct.unpack_from(">" + form, data, at)


def u16(data, at):
    return read(data, at, "H")[0]


def covered(data, at):
    if u16(data, at) == 1:
        return [u16(data, at + 4 + 2 * i) for i in range(u16(data, at + 2))]
    glyphs = []
    for i in range(u16(data, at + 2)):
        first, last = read(data, at + 4 + 6 * i, "HH")
        glyphs += range(first, last + 1)
    return glyphs


def classes(data, at):
    if u16(data, at) == 1:
        first, count = read(data, at + 2, "HH")
        return {first + i: u16(data, at + 6 + 2 * i) for i in range(count)}
    found = {}
    for i in range(u16(data, at + 2)):
        first, last, class_ = read(data, at + 4 + 6 * i, "HHH")
        found.update((glyph, class_) for glyph in range(first, last + 1))
    return found


def glyphs(data, cmap):
    for i in range(u16(data, cmap + 2)):
        table = cmap + read(data, cmap + 8 + 8 * i, "I")[0]
        if u16(data, table) != 4:
            continue
        count = u16(data, table + 6) // 2
        found = {}
        for k in range(count):
            last = u16(data, table + 14 + 2 * k)
            first = u16(data, table + 16 + 2 * count + 2 * k)
            delta = u16(data, table + 16 + 4 * count + 2 * k)
            range_at = table + 16 + 6 * count + 2 * k
            offset = u16(data, range_at)
            for code in range(first, min(last, LETTERS.stop) + 1):
                glyph = u16(data, range_at + offset + 2 * (code - first)) if offset else code
                found[code] = (glyph + delta) & 0xFFFF if glyph else 0
        return found
    sys.exit("no table of letters")


def pair_tables(data, gpos):
    """The subtables of the `kern` feature, in the order they are asked, a lookup at a time."""
    features = gpos + u16(data, gpos + 6)
    lookups = gpos + u16(data, gpos + 8)
    wanted = set()
    for i in range(u16(data, features)):
        if data[features + 2 + 6 * i:features + 6 + 6 * i] != b"kern":
            continue
        feature = features + u16(data, features + 6 + 6 * i)
        wanted.update(u16(data, feature + 4 + 2 * k) for k in range(u16(data, feature + 2)))
    for index in sorted(wanted):
        lookup = lookups + u16(data, lookups + 2 + 2 * index)
        tables = []
        for k in range(u16(data, lookup + 4)):
            table, kind = lookup + u16(data, lookup + 6 + 2 * k), u16(data, lookup)
            if kind == 9:
                kind = u16(data, table + 2)
                table += read(data, table + 4, "I")[0]
            if kind == 2:
                tables.append(table)
        yield tables


def moved(data, table, left, right):
    """What the pair table says of `left` before `right`, or None where it says nothing."""
    form, coverage, first, second = read(data, table, "HHHH")
    glyphs_covered = covered(data, table + coverage)
    if left not in glyphs_covered:
        return None
    sizes = 2 * bin(first).count("1") + 2 * bin(second).count("1")

    def advance(at):
        return read(data, at + 2 * bin(first & 3).count("1"), "h")[0] if first & 4 else 0

    if form == 1:
        pairs = table + u16(data, table + 10 + 2 * glyphs_covered.index(left))
        for j in range(u16(data, pairs)):
            record = pairs + 2 + j * (2 + sizes)
            if u16(data, record) == right:
                return advance(record + 2)
        return None
    lefts = classes(data, table + u16(data, table + 8))
    rights = classes(data, table + u16(data, table + 10))
    across = u16(data, table + 14)
    return advance(table + 16 + (lefts.get(left, 0) * across + rights.get(right, 0)) * sizes)


def kerns(path):
    data = open(path, "rb").read()
    tables = {}
    for i in range(u16(data, 4)):
        tag, _, at = read(data, 12 + 16 * i, "4sII")
        tables[tag] = at
    if u16(data, tables[b"head"] + 18) != 1000:
        sys.exit(f"{path}: not drawn on a thousand units")
    of = glyphs(data, tables[b"cmap"])
    lookups = list(pair_tables(data, tables[b"GPOS"]))
    for left in LETTERS:
        for right in LETTERS:
            total = 0
            for lookup in lookups:
                said = (moved(data, table, of[left], of[right]) for table in lookup)
                total += next((value for value in said if value is not None), 0)
            yield total


def main():
    fonts, out = sys.argv[1:]
    with open(out, "wb") as table:
        for weight in WEIGHTS:
            values = list(kerns(f"{fonts}/InstrumentSans-{weight}.ttf"))
            table.write(struct.pack(f">{len(values)}h", *values))


if __name__ == "__main__":
    main()
