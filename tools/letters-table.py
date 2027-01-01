#!/usr/bin/env python3
"""Writes which letters past ASCII each face has that the app sets a canvas's words in, how wide, and which
pairs of them are moved closer.

    tools/letters-table.py <app>/assets/fonts crates/app/canvas-view/src/drawing/fonts/InstrumentSans.ttf \\
        crates/lib/canvas-document/src

Needs fontTools. Run it again when the app carries another cut of a face, or takes another one where
a face lacks a letter (`fonts.rs` of its host).

`faces.bin` holds four faces, in the order a letter is looked for: that of the UI and the one that helps it out, that of code and
the one that helps it out. All numbers are big-endian. First, for each face, how many cuts it has (u8), how many
pages (u16) and where they stand (u32); for each page, its number (u16: a letter's own, over 256) and where that
stands (u32). A page is a bit for each of its 256 letters, the lowest first, then how many different widths
there are in it (u8), each of these as thousandths of the letter size in every cut (i16), and, past one, which of them
each letter of the page has (u8).

`pairs.bin` is of the face that helps the UI's out, whose Greek, Cyrillic and accented letters are moved closer
by what stands before them, in each of its weights by about as much: here by the middle of the four. Hangul is
not. How many letters (u16), each (u16), its kind as the left one of a pair (u8 each) and as the right one (u8
each), how many kinds of right ones there are (u8), and for each kind of left one how far each of these is moved,
in two thousandths of the letter size (i8). `kern-table.py` writes the same of ASCII.
"""
import struct
import sys
from pathlib import Path

from fontTools.ttLib import TTFont
from fontTools.varLib import instancer

WEIGHTS = {"Regular": 400, "Medium": 500, "SemiBold": 600, "Bold": 700}
NARROWEST = 75


def widths(font):
    size, across = font["head"].unitsPerEm, font["hmtx"]
    letters = {letter: round(across[name][0] * 1000 / size) for letter, name in font.getBestCmap().items()}
    return {letter: wide for letter, wide in letters.items() if letter > 0x7E}


def face(cuts):
    """Each page of a face by its number, from the widths of each cut of it."""
    for cut in cuts[1:]:
        assert cut.keys() == cuts[0].keys(), "every cut has the same letters"
    pages = {}
    for letter in sorted(cuts[0]):
        pages.setdefault(letter >> 8, []).append(letter)
    return len(cuts), {page: written(letters, cuts) for page, letters in pages.items()}


def written(letters, cuts):
    bits = bytearray(32)
    for letter in letters:
        bits[(letter & 255) >> 3] |= 1 << (letter & 7)
    wide = [tuple(cut[letter] for cut in cuts) for letter in letters]
    kinds = sorted(set(wide))
    assert len(kinds) < 256, "a page has fewer widths than letters"
    numbers = [number for kind in kinds for number in kind]
    which = bytes(kinds.index(kind) for kind in wide) if len(kinds) > 1 else b""
    return bytes(bits) + bytes([len(kinds)]) + struct.pack(f">{len(numbers)}h", *numbers) + which


def moved(font, letters):
    """How far each of `letters` is moved after each, a row for the one before, as thousandths of the letter size."""
    size, names = font["head"].unitsPerEm, font.getBestCmap()
    table = font["GPOS"].table
    lookups = {at for one in table.FeatureList.FeatureRecord if one.FeatureTag == "kern" for at in one.Feature.LookupListIndex}
    at_of = {names[letter]: at for at, letter in enumerate(letters)}
    rows = [[0] * len(letters) for _ in letters]
    for lookup in sorted(lookups):
        said = [set() for _ in letters]
        for sub in table.LookupList.Lookup[lookup].SubTable:
            sub = sub.ExtSubTable if sub.LookupType == 9 else sub
            if sub.LookupType != 2:
                continue
            for first, name in enumerate(sub.Coverage.glyphs):
                left = at_of.get(name)
                if left is None:
                    continue
                if sub.Format == 1:
                    pairs = {at_of[pair.SecondGlyph]: pair.Value1 for pair in sub.PairSet[first].PairValueRecord if pair.SecondGlyph in at_of}
                else:
                    kinds = sub.Class1Record[sub.ClassDef1.classDefs.get(name, 0)].Class2Record
                    pairs = {at: kinds[sub.ClassDef2.classDefs.get(other, 0)].Value1 for other, at in at_of.items()}
                # The first table that speaks of a pair is the one that moves it.
                for right in pairs.keys() - said[left]:
                    rows[left][right] += getattr(pairs[right], "XAdvance", 0) * 1000 / size
                said[left] |= pairs.keys()
    return rows


def pairs(fonts, letters):
    every = [moved(font, letters) for font in fonts]
    rows = [[round(sum(cells) / len(every) / 2) for cells in zip(*row)] for row in zip(*every)]
    used = [at for at, row in enumerate(rows) if any(row) or any(other[at] for other in rows)]
    rows = [tuple(rows[left][right] for right in used) for left in used]
    lefts = sorted(set(rows))
    columns = list(zip(*lefts))
    rights = sorted(set(columns))
    assert max(len(lefts), len(rights)) < 256, "a kind is told in one byte"
    return b"".join([
        struct.pack(f">{len(used) + 1}H", len(used), *(letters[at] for at in used)),
        bytes(lefts.index(row) for row in rows),
        bytes(rights.index(column) for column in columns),
        bytes([len(rights)]),
        *(struct.pack(f"{len(rights)}b", *row) for row in zip(*rights)),
    ])


def main(folder, variable, into):
    def fonts(name, weights, kind="ttf"):
        return [TTFont(Path(folder) / f"{name}-{weight}.{kind}") for weight in weights]

    def carried(name, weights, kind="ttf"):
        return [widths(font) for font in fonts(name, weights, kind)]

    narrow = [
        widths(instancer.instantiateVariableFont(TTFont(variable), {"wdth": NARROWEST, "wght": weight}))
        for weight in WEIGHTS.values()
    ]
    of_ui = carried("InstrumentSans", WEIGHTS) + narrow
    faces = [
        face(of_ui),
        face(carried("Pretendard", WEIGHTS, "otf")),
        face(carried("IBMPlexMono", ["Regular"])),
        face(carried("D2Coding", ["Regular"])),
    ]
    at = 7 * len(faces)
    head, lists = b"", b""
    body_at = at + sum(6 * len(pages) for _, pages in faces)
    body = b""
    for cuts, pages in faces:
        head += struct.pack(">BHI", cuts, len(pages), at + len(lists))
        for page, words in pages.items():
            lists += struct.pack(">HI", page, body_at + len(body))
            body += words
    Path(into, "faces.bin").write_bytes(head + lists + body)
    print(len(head + lists + body), "bytes;", ", ".join(f"{len(pages)} pages" for _, pages in faces))

    helper = fonts("Pretendard", WEIGHTS, "otf")
    told = lambda letter: letter < 0x590 or 0x1E00 <= letter < 0x2000
    letters = [letter for letter in sorted(widths(helper[0])) if told(letter) and letter not in of_ui[0] and chr(letter).isalpha()]
    written = pairs(helper, letters)
    Path(into, "pairs.bin").write_bytes(written)
    print(len(written), "bytes of pairs")


main(*sys.argv[1:])
