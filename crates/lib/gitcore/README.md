# gitcore

git as a library over one `Objects` trait: objects, packs (read, delta, write), walks,
diffs, three-way tree and text merges, and the server side of the wire
(receive-pack verification, upload-pack). `forge` links it into its wasm.

Text merge conflicts retain every diff3 group's source ranges in `Marked.hunks`
and `Conflict.hunks`: base, target and change, as git unified-diff start/count.
Empty sides sit at the preceding line (0,0 before the first line). `AddAdd`
means both sides inserted at an empty base span; other text groups are
`BothChanged`. Nontext `Clash` values carry no hunks. Marker output and
clean-merge behavior are unchanged; coordinates never refer to marker lines.
