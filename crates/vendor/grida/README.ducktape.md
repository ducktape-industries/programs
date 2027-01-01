# Grida's model and editor, drawn by us

`canvas-view` shows and edits Grida's canvases with Grida's own code: its document model, layout and
geometry, and its editor (selection, tools, handles, snapping, undo). Only what puts pixels on a screen
is ours, because Grida draws with Skia, which no view here carries, and a view draws with gpui.

None of Grida's code is ours to look after. So its files stand here as Grida published them, and what
joins them to us stands beside them, in files of our own:

| Folder | What it is |
| --- | --- |
| `upstream/` | Grida's files, byte for byte, under their own licenses. `upstream.toml` names the repository, the commit and the id each file has there. |
| `cg/`, `math2/`, `model/`, `editor/` | The crates that name those files, each file by its path, and what stands in for the parts left out (Skia's paragraphs, fonts, Markdown embeds). |
| `skia/` | The little of `skia-safe`'s interface that the model asks of it: points, rectangles and paths, as plain numbers. |

`tools/check-grida.py` runs on every change and refuses one in which a file of `upstream/` is not, letter
for letter, the one Grida published. What we want otherwise goes into the folders of ours, or to Grida.

`crates/lib/canvas-document` reads and writes Grida’s own files. It reads the parent links of the FlatBuffer
in order, each checked as it is read. A layer is checked, and read by Grida’s `decode_single_node`, once
something asks for it: the whole-file reader makes a graph of all layers for every scene. It writes with
`encode_multi`, the inside of each frame by itself, as a scene with the frame’s id. Where these leave a
field out (names, locks, scene guides, rounded vector corners and the kind of image mask), the document uses
the tables Grida generates from its schema. It never writes over a file with unrecognised nodes.

The model includes Grida’s `shape/stroke_varwidth.rs` for the outline of a stroke that changes
width. The view turns Grida’s paths into drawing commands. Where it must combine paths or cut a
stroke to a shape, it uses `crates/lib/path-geometry`, which knows nothing of the file format.
The order of an outline matters even round a rectangle: a dash starts where the path does.

## Taking a newer Grida

Every release of gridaco/nothing is taken: none of it is ours to look after, so there is nothing to choose.

1. `tools/check-grida.py take <a clone of gridaco/nothing> v<version>` writes `upstream/`, its list and the
   version anew. A file that is needed as well goes into `upstream.toml` first, by its path under `folder`;
   one that is gone comes out.
2. Build `canvas-view` and mend what no longer fits, in `cg/`, `math2/`, `model/`, `editor/`, `skia/` and
   in `canvas-view`. Nothing Grida keeps to its own crate (`pub(crate)`) is used, so what breaks is what
   Grida offers to everybody.
3. Run `canvas-document`'s and `canvas-view`'s tests. They write and read every kind of node there is, drag,
   type and undo on the desk, and hold the lists we name for a person to be as long as Grida's.
4. Draw every canvas that is kept, before and after. With the canvases in a folder, run this at the commit
   before and at the commit after, each into a folder of its own, and compare the two with `diff`:

   ```
   CANVASES=<folder> DRAWN=<folder> cargo test --release -p canvas-view -- --ignored of_a_folder
   ```

   Each run writes one file, `frames`, with one line for each frame of each canvas, and a line changes
   exactly when something drawn in its frame does. With `FRAMES="<id> <id>"` those frames' parts are
   written out as well, and two of them side by side say what moved.
5. Where nothing differs, the release goes in as any change does. Where a frame is drawn otherwise, look at
   it before and after, and tell whoever keeps the canvases which they are and what changed. What Grida
   meant to change goes in; what it broke waits for Grida.

## Left out

Not built from `upstream/`, and why: Grida's painter and its caches (Skia), its window (`shell/`), its
sync over a network (our files keep the document, and two who edit at once are merged by
`canvas-document`) and its fonts (the app has its own).
