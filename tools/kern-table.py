#!/usr/bin/env python3
"""Writes what Canvas measures words by, from the app's Instrument Sans and the narrowest cut of it.

    fonts=crates/app/canvas-view/src/drawing/fonts
    for w in Regular=400 Medium=500 SemiBold=600 Bold=700; do
        fonttools varLib.instancer $fonts/InstrumentSans.ttf wdth=75 wght=${w#*=} -o narrow/InstrumentSans-${w%=*}.ttf
    done
    tools/kern-table.py <app>/assets/fonts narrow crates/lib/canvas-document/src/kern.bin

For each folder and each weight in it, one row of advances, then a row of `kern` adjustments for each left glyph, all
in thousandths of the letter size as big-endian i16s. A row has the glyphs from a space to a
tilde, then the standard ligatures in LIGATURES order. Run it again when the app carries another cut of the face.
"""
import struct
import sys

WEIGHTS = ("Regular", "Medium", "SemiBold", "Bold")
LETTERS = range(0x20, 0x7F)
LIGATURES = ("ffi", "ffl", "fi", "fl", "www", "->", "<-")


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


def subtables(data, gpos, name, wanted_kind):
    """The subtables of the named feature, in the order they are asked, a lookup at a time."""
    features = gpos + u16(data, gpos + 6)
    lookups = gpos + u16(data, gpos + 8)
    wanted = set()
    for i in range(u16(data, features)):
        if data[features + 2 + 6 * i:features + 6 + 6 * i] != name:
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
            if kind == wanted_kind:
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


def ligatures(data, gsub, of):
    letters = {of[code]: chr(code) for code in LETTERS}
    found = {}
    for lookup in subtables(data, gsub, b"liga", 4):
        for table in lookup:
            first = covered(data, table + u16(data, table + 2))
            for i, glyph in enumerate(first):
                group = table + u16(data, table + 6 + 2 * i)
                for j in range(u16(data, group)):
                    at = group + u16(data, group + 2 + 2 * j)
                    single, count = read(data, at, "HH")
                    parts = (glyph, *read(data, at + 4, f"{count - 1}H"))
                    if all(g in letters for g in parts):
                        found["".join(letters[g] for g in parts)] = single
    if set(found) != set(LIGATURES):
        sys.exit(f"standard ligatures changed: {found}; update letters.rs and LIGATURES together")
    return [found[text] for text in LIGATURES]


def kerns(path):
    data = open(path, "rb").read()
    tables = {}
    for i in range(u16(data, 4)):
        tag, _, at = read(data, 12 + 16 * i, "4sII")
        tables[tag] = at
    if u16(data, tables[b"head"] + 18) != 1000:
        sys.exit(f"{path}: not drawn on a thousand units")
    of = glyphs(data, tables[b"cmap"])
    ordered = [of[c] for c in LETTERS] + ligatures(data, tables[b"GSUB"], of)
    last = u16(data, tables[b"hhea"] + 34) - 1
    for glyph in ordered:
        yield u16(data, tables[b"hmtx"] + 4 * min(glyph, last))
    lookups = list(subtables(data, tables[b"GPOS"], b"kern", 2))
    for left in ordered:
        for right in ordered:
            total = 0
            for lookup in lookups:
                said = (moved(data, table, left, right) for table in lookup)
                total += next((value for value in said if value is not None), 0)
            yield total


def main():
    *folders, out = sys.argv[1:]
    with open(out, "wb") as table:
        for fonts in folders:
            for weight in WEIGHTS:
                values = list(kerns(f"{fonts}/InstrumentSans-{weight}.ttf"))
                table.write(struct.pack(f">{len(values)}h", *values))


if __name__ == "__main__":
    main()
