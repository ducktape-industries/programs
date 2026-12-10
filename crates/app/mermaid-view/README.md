# mermaid-view

The view that draws a mermaid diagram inside the page block that holds its source. It is a
view-only roster entry, `ducktape-industries/mermaid`, and has no program of its own.

## How a page uses it

pages-view frames this view with `view::embed` in a code block whose language is `mermaid`,
passing the block's source as `given`. The view answers through `host.frame_tell` with kind
`mermaid` (`KIND`) and a borsh `Told` from `mermaid-view-contract` (`contract/`), which names the
source it judged:

- `Drawn { source, width, height }`: drawn at that size, in style units. The page holds the
  frame open to that height and the drawing scrolls sideways when it is wider than the block.
- `Failed { source, error }`: nothing drawn, and why. The page shows the source with the error
  line for as long as the block holds that source.

The page ignores a tell about a source its block no longer holds. A framed view that stops (out
of fuel or memory, a trap, a failed load) is told to the page by the host as `FrameStopped`, and
the page files it as `Failed` under the source it last gave that frame. While the reader edits
the block, the page shows its source and frames nothing. pages-view links only the contract
crate: a view crate exports its wasm entry points, so a second view linking it would carry them
twice.

## How it draws

`diagram::lay_out` parses and lays out the source with the vendored rusty-mermaid 0.2.0
(`crates/vendor/rusty-mermaid-*`), measuring each label with the sizes the host told. The first
layout lists the labels it lacks; the view asks the host for them all at once with
`text.measure`, so labels are sized in the faces the host draws them with, then lays out again
and draws. The layout does not wrap text, so one ask is enough. A label still unmeasured after
the answer fails the diagram.

Each scene primitive is its own absolutely placed canvas, boxed to what it paints plus half its
widest stroke, so a large diagram stays within the host's raster limits and stays sharp. Labels
are text nodes at their anchors. Colours follow the app theme (`palette.rs`) and the view lays
out again when the theme changes.

## What it does not do

- Rotated text lies horizontal.
- The drawing is not pixel-identical to mermaid.js.
- `click` links do not open, and external icons are not loaded.
- Inline markdown in a label draws as plain text.
- A single primitive larger than the host's raster side (8192 px) draws blurred.

Opened on its own, outside a page, the view shows one line saying what it is for.
