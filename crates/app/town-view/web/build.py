#!/usr/bin/env python3
"""Bundle the editable Tiled map, original pack PNGs and pinned Phaser locally.
Usage: python3 build.py WEB_SOURCE OUTPUT_DIR. No network access is used.
"""
import base64, hashlib, json, pathlib, struct, sys
source, out = map(pathlib.Path, sys.argv[1:3])
out.mkdir(parents=True, exist_ok=True)
def image(name, size):
    data = (source / 'assets' / name).read_bytes()
    assert data[:8] == b'\x89PNG\r\n\x1a\n'
    assert struct.unpack('>II', data[16:24]) == size, (name, size)
    return 'data:image/png;base64,' + base64.b64encode(data).decode()
phaser = (source / 'vendor/phaser-3.90.0.min.js').read_bytes()
assert hashlib.sha256(phaser).hexdigest() == 'e92ddef111ba42e92d316979c732311757093688ea1810591cb7aa2858eba7a7'
world = json.loads((source / 'commons.tmj').read_text())
assert (world['width'], world['height'], world['tilewidth'], world['tileheight']) == (30, 20, 16, 16)
art = {'map': world, 'tilesets': [{'name': 'ground', 'image': image('ground.png', (352, 417))}],
       'walker': image('walker.png', (64, 112)), 'resident': image('resident.png', (64, 112))}
html = (source / 'index.html').read_text()
html = html.replace('/* ART_JSON */', json.dumps(art, separators=(',', ':')).replace('<', '\\u003c'))
html = html.replace('/* PHASER_JS */', phaser.decode().replace('</script', '<\\/script'))
html = html.replace('/* GAME_JS */', (source / 'game.js').read_text().replace('</script', '<\\/script'))
license = (source / 'vendor/LICENSE-PHASER.txt').read_text()
html = html.replace('</head>', '<!--\nPhaser MIT license\n' + license.replace('--', '—') + '\n-->\n</head>')
data = html.encode()
digest = hashlib.sha256(data).hexdigest()
name = 'town-' + digest[:16] + '.html'
blob = hashlib.sha256(b'artifact ' + str(len(data)).encode() + b'\0' + data).hexdigest()
(out / name).write_bytes(data)
(out / 'page.html').write_bytes(data)
(out / 'page-blob.txt').write_text(blob + '\n')
(out / 'bundle.json').write_text(json.dumps({'file': name, 'sha256': digest, 'bytes': len(data), 'blob': blob, 'kind': 'artifact'}, indent=2)+'\n')
print('BUNDLE', name, digest, len(data), 'artifact', blob)
