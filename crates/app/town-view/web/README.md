# Town page

Phaser renders Rust poses and sends scoped intents. It does not own movement,
time, identity, or navigation authority. The first slice paints one chief;
the authenticated roster handle identifies that agent, not a fixed account ID.

The crate's normal Cargo build requires Python 3. `build.rs` runs `web/build.py`
offline from the checked-in map, art, game code and pinned Phaser distribution.
It writes the self-contained HTML, `bundle.json` and `page-blob.txt` into
Cargo's `OUT_DIR`. The view compiles that blob ID into its current-network URL.
There is no manually maintained executable-page pin or mutable job-folder URL.

Before installing this view on a network, publish the generated HTML as a held
blob of kind **artifact**, matching `bundle.json`. `build.py WEB_SOURCE OUT_DIR`
can also emit that same bundle for publication without changing source files.
The host must verify the framed blob identity before serving it as HTML. The
host reads the URL on load; the HTML is never part of pose updates. Desktop and
iOS share this loader contract; a supported served-socket host is also needed.

Opening the HTML by itself is a visual preview, not a connected Town consumer.
Library and asset provenance/license records are retained beside their sources.
