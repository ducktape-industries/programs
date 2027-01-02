# fence-view

A fenced code block, the same in every view that shows it: a `mermaid` block draws its diagram, a
`json-render` block its [json-render](../json-render/README.md) screen, and any other stands as its
code with a Copy that answers where it was pressed. Which languages draw is decided here alone
(`draws(lang)`, `Picture::of`), so a language added here draws in every view at once, and a view
never matches a language itself.

A picture stands only where its source reads whole. A diagram that does not parse, or a spec that
does not read whole or names no element at its root, stands as its code with the reason under it.

## Drawing a view's fences

A view keeps one `Fences` (a handle: a clone holds the same blocks; `#[serde(skip)]` in its
snapshot), makes it with `Fences::new(cx)` first in its `attach`, and lists `Capability::Text`, by
which a diagram's labels are measured with the faces the app host draws (`text.measure`),
`Clipboard`, without which the host refuses its Copy, and `Program`, `Host`, `Store` and `Blob`, by
which a screen asks what its `queries` name.

- A document `markdown` draws: `fences.in_document(document, drawn_as, ladder, theme, cx)` is the
  `DrawFence` its drawing takes. `document` names what is read (a file's path, a blob, a part of a
  change), so what a reader did to one document's blocks is never another's; `drawn_as` is the name
  `markdown` draws it under there.
- A block a view lays out itself (a message, a page's block): `fences.draw(Fence { .. }, ladder,
  theme, cx)`, with the `code` that stands where the picture does not and the block's `source`:
  `Read` where it is only read, `Editable` where the reader may switch to its source and write it,
  and `Edited` while they do, when it stays code and nothing is laid out. Its `stance` is
  json-render's: `Boxed`, or `Ruled` where a picture only read, a screen or a diagram, stands between
  two rules and on no ground. `written` is when the block was written, where the view knows it
  of the block and not of its page: a screen that asks says it beside a value nothing answered.
  `asks_its_reader` is true in a message, whose reader may reject what a screen's button would send,
  and false in a document, which asks nobody.
  `fences.read(key, ..)` draws one only read, `Boxed`, with `markdown`'s code and Copy.

## A block and its places

One block may stand in several places at once: a message in its room, its thread and a quote of
it, or a file in two panes. A `Key` says both facts, and neither stands for the other.

- `block` is the block itself, the same key in every place. A screen goes by it: its state, what its
  reader settled there, and its elements. An op approved in one place is settled in all of them, and
  what this device kept of it is read back wherever the block is drawn next.
- `place` is one drawing of it. A diagram's room, zoom and source go by it, since each place is as
  wide as its own column: `{place}-switch` turns between the picture and the source,
  `{place}-shrink` and `{place}-grow` zoom, `{place}-copy` copies its code, `{place}-failed` says why
  nothing drew. What a press on a screen gives the keys to goes by it too, so that they stay where the
  press was.

`Key::of_one_place` is for a block with only one place, such as a page's.

Each place and each screen is an entity, and so are the labels' sizes, so a row or a part that a view
keeps (`cx.memo`, `cx.part`) draws again when a block drawn in it moves, a quoted message's too, and
names nothing of it among what it depends on.

## What it keeps

- A diagram is laid out once for its source and the theme. The labels no drawing has asked for yet
  are measured in one ask for the whole frame, once it is drawn, and a size once measured serves every later diagram.
  It is drawn at its room's width, never larger than its true size, and zooms between the two by its
  buttons or a pinch, scrolling sideways past its room. By ear it is a group whose name says what
  it is and that its source reads how the words join: the lines between them are drawn alone.
- A screen's state and the ops its reader settled are json-render's `Surfaces`, which
  `fences.screens()` hands out: `screens().keep_at(key, cx)` keeps which ops are settled on this
  device, as digests that hold none of their words, under a key of the reader's own. An op is sent
  only once the reader approves it on its card.

## Who draws with it

conversations-view (every message, wherever it is read: rooms, threads, pages, tasks and
changes), files-view (`.md` files, and through `screens()` a `.spec.json` file), forge-view
(a README, a markdown file, a change's description, reviews and replies), chat-view (a `text`
widget) and pages-view (a page's code blocks). What a person is still typing and a line quoted out of a
source file are not fences, and stay text.

`diagram/layout` turns a parsed diagram into boxes, lines and labels with the vendored rusty-mermaid
(`crates/vendor/rusty-mermaid-*`), whose deltas its tests hold.
