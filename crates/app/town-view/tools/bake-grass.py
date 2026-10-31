#!/usr/bin/env python3
"""Repeat the unchanged grass tile offline into one native ground image; --check verifies bytes."""
import argparse
from pathlib import Path
import struct
import subprocess
import zlib

parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument('--check', action='store_true')
args = parser.parse_args()
assets = Path(__file__).resolve().parents[1] / 'assets'
tile = assets / 'grass.png'
width, height = subprocess.check_output(
    ['identify', '-format', '%w %h', str(tile)], text=True,
).split()
assert (int(width), int(height)) == (256, 256)
pixels = subprocess.check_output(['convert', str(tile), '-depth', '8', 'rgba:-'])
assert len(pixels) == 256 * 256 * 4
assert min(pixels[3::4]) == 255
rows = []
for y in range(1280):
    start = (y % 256) * 256 * 4
    row = pixels[start:start + 256 * 4]
    rows.append(b'\0' + (row * 8)[:1920 * 4])

def chunk(kind, body):
    return struct.pack('>I', len(body)) + kind + body + struct.pack('>I', zlib.crc32(kind + body))

png = b'\x89PNG\r\n\x1a\n'
png += chunk(b'IHDR', struct.pack('>IIBBBBB', 1920, 1280, 8, 6, 0, 0, 0))
png += chunk(b'IDAT', zlib.compress(b''.join(rows), 9))
png += chunk(b'IEND', b'')
output = assets / 'grass-world.png'
if args.check:
    assert output.read_bytes() == png, 'grass-world.png differs; run tools/bake-grass.py'
else:
    output.write_bytes(png)
print(f'{output.name}: {len(png)} encoded bytes, exact 256px repeats, 1920x1280 RGBA')
