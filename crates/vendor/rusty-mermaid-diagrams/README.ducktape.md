# rusty-mermaid-diagrams for Pages' mermaid blocks

Taken whole from crates.io, rusty-mermaid-diagrams 0.2.0 (MIT), with the delta below. pages-view
takes it by path; the workspace's `[patch.crates-io]` points its rusty-mermaid-core, -graph and
-dagre dependencies at the vendored copies beside it.

Source: https://static.crates.io/crates/rusty-mermaid-diagrams/rusty-mermaid-diagrams-0.2.0.crate
Archive SHA-256: `a0e9e654d4f8738698f83a1258cf590334ec8de439fcffb486903d53875d2414`.
Published sources and license file retained.

The published crate measures text through a caller's `TextMeasure` only in the dagre bridges and
sequence layout; every other kind calls the inherent monospace guess
`SimpleTextMeasure::measure_raw`, and the sequence fragment tag guesses `len * 8 + 12`. pages-view
measures with the faces the app host draws, so every measure goes through the caller's
measurer. In each file below, `to_scene(x, theme)` keeps its signature and calls a new
`to_scene_with(x, theme, measurer: &impl TextMeasure)` with `&SimpleTextMeasure::default()`;
the measurer is passed down to each helper that measured, and each
`SimpleTextMeasure::measure_raw(a, b)` reads `measurer.measure_raw(a, b)`:

- `src/block/mod.rs`, `src/c4/mod.rs`, `src/gitgraph/mod.rs`, `src/ishikawa/mod.rs`,
  `src/journey/mod.rs`, `src/kanban/mod.rs`, `src/mindmap/mod.rs`, `src/packet/mod.rs`,
  `src/sankey/mod.rs`, `src/timeline/mod.rs`, `src/treemap/mod.rs`.
- `src/sequence/mod.rs`: the same, and the fragment tag's width is
  `measurer.measure_raw(tag, tag_style).width + 12.0`, the tag's text style named once.
- `src/class/bridge.rs`, `src/requirement/bridge.rs`: these already took a measurer in
  `layout_with_measurer`; the helpers that called `SimpleTextMeasure::measure_raw` take it too.
- `src/lib.rs`: `render_to_scene(input, theme)` calls a new
  `render_to_scene_with(input, theme, measurer)`, which lays out with `layout_with_measurer` where a
  kind has one and draws with `to_scene_with` where a kind measures.

`src/flowchart/parser.rs` reads mermaid's `&` node lists: the published parser takes one node on
each side of an edge, so `A --> B & C` fails at the `&`. `parse_node_edge_statement` reads each
side with a new `parse_node_group` (nodes joined by `&`, spaces around it optional) and pushes an
edge from every node of the left group to every node of the right one, left node first, as mermaid
does; a chain (`A --> B & C --> D`) carries the right group on as the next left one.

`Cargo.toml` is as published. On a bump, reapply the delta and grep `src` for
`SimpleTextMeasure::measure_raw` and `len() as f64 *`: none may size text. pages-view's
`diagrams/layout/tests.rs` fails if a bump loses the `&` reading.
