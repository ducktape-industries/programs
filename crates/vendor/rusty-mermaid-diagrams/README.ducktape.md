# rusty-mermaid-diagrams for fence-view's mermaid blocks

Taken whole from crates.io, rusty-mermaid-diagrams 0.2.0 (MIT), with the delta below. fence-view
takes it by path; the workspace's `[patch.crates-io]` points its rusty-mermaid-core, -graph and
-dagre dependencies at the vendored copies beside it.

Source: https://static.crates.io/crates/rusty-mermaid-diagrams/rusty-mermaid-diagrams-0.2.0.crate
Archive SHA-256: `a0e9e654d4f8738698f83a1258cf590334ec8de439fcffb486903d53875d2414`.
Published sources retained. The published crate has no license file, so `LICENSE` is upstream's, from the
commit `.cargo_vcs_info.json` names.

The published crate measures text through a caller's `TextMeasure` only in the dagre bridges and
sequence layout; every other kind calls the inherent monospace guess
`SimpleTextMeasure::measure_raw`, and the sequence fragment tag guesses `len * 8 + 12`. fence-view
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

An edge's words read as mermaid's do: a quoted label is anything between its quotes, a bare one runs
to the `--`, `==` or `.-` the edge goes on with, so a hyphen is of it, and quotes are never drawn.

A group inside itself has no layout, and the published bridges loop on it for ever. Which subgraph
holds a node is `FlowDiagram::holders`; the parser answers an error naming the subgraph that holds
itself, and the bridge takes its parents from the same map. In `src/class/bridge.rs` a namespace's
node is kept apart from the classes', since a class may have its namespace's name. A journey's section
with no task is drawn with no width, not a negative one.

The published parsers step over text no rule reads, a byte at a time, so `state "한글" as One` ends in
a slice inside a letter and a panic, which a view answers by dying, and a line written wrong is
dropped without a word. Here a source reads whole or is an error that names its line, and a letter
is a `char`. `src/common/tokens.rs` holds the one way each parser reads a body:

- `read_or_stop` reads one statement or ends the parse at its line (winnow's `Cut`, so a line inside
  a nested block is named itself); `attempt` tries one form of a statement and gives the input back.
  The recovery loops of `src/state`, `src/class`, `src/er`, `src/requirement` and `src/sequence`
  are gone, and so are the lines the other kinds skipped (`architecture`, `c4`, `gitgraph`,
  `journey`, `pie`, `quadrant`, `radar`, `venn`, `xychart`) and the open shape a flowchart swallowed
  the rest of the diagram with.
- `keyword`, `id_of`, `node_id`, `identifier`, `ws`, `skip`, `at_end`, `rest_of_line`, `ignored_line`
  and `bracketed` read letters of any script, whole words in any case, `;` between statements, and
  brackets that may stand the wrong way round. A `-` is of an ID only where no edge starts, so
  `A-->B` reads as one.
- `number`, `comma_list` and `line_ends` read values. One that is no number, no key or no option of its
  statement is its line's error; the published parsers left it out or put a default in its place
  (`architecture`, `block`, `c4`, `er`, `gantt`, `gitgraph`, `radar`, `requirement`, `treemap`,
  `venn`, `xychart`). A `gantt` end that is no date and no length, and a `journey` score, stay as
  mermaid has them: no error.
- `depths` puts each line of a tree under the nearest line above that is indented less (`treeView`,
  `treemap`, `ishikawa`); the published ones divide by a guessed unit and drop lines that do not fit.
- `unclosed` ends the parse at the line that opened a block. A class's and an entity's body end only
  at their `}`, on whichever line it stands: one the source ends inside is an error at the line that
  opened it, unless a line before that is none of its members. Other blocks still end with the source.
- `src/block/parser.rs` is written anew on these: several blocks and links on a line, sizes, empty
  cells as one block of their width, headless and invisible links, and `block … end`, whose blocks are
  drawn in the one grid with no box of their own.
- `src/common/error.rs`: an error says its line and quotes it whole, `ParseError::on_line` replaces
  each parser's `make_err`, and `preprocess` in `src/lib.rs` leaves an empty line for each it takes
  out so the numbers hold.

Read past, because the drawing has no place for it: clicks and links, page settings, a second style on
a point, an architecture's title and its edges' words, a state's note that names no state, a
sequence's `box` and `rect` colours, a block diagram's styles and the box around a group, an xychart
axis's title, what a C4 `$name=` sets.

These forms of mermaid 11.12.0's grammars, which the published parsers stepped over, are read: quoted, spaced and Korean names where each grammar has them, `state "Label" as Name` alone, bare
states, `:::class` wherever a name stands, `create`, `box`, `rect`, `par_over` and `<<->>` in a
sequence, generics and backticks in a class's name, an entity without a block, `<-->` in an
architecture, `RelIndex` and `C4Deployment` in C4, quoted branches, several curves on a line, axes on
several lines, a slash in a trapezoid's label, a gantt task that ends `until` a later one starts, and
its dates by month names (`MMM`, `MMMM`), with `AM` or `PM`, or as unix time (`X`, `x`). A commit's
several tags stand in one label. A gantt's `vert` task and a `dateFormat` with a part not read here (a
week, a weekday, `Do`) are errors at their line, never a chart whose bars all start on one day. Not read, and so an error or read as mermaid would not:
`A@{ … }` in a flowchart, `after a b` with several tasks in a gantt, a title in YAML front matter,
`subgraph id [Label]` with a space (a title), a mindmap's `root((Root))` (its words, brackets and all).

`Cargo.toml` is as published. On a bump, reapply the delta and grep `src` for
`SimpleTextMeasure::measure_raw` and `len() as f64 *`: none may size text, and for `&input[1..]`:
each must follow a check of the ASCII letter it steps over. fence-view's `diagram/layout/tests.rs`
fails if a bump loses the `&` reading, a Korean label, or the line an error names, or stops on any
letter put in any place, a line written twice or a name written for another.
