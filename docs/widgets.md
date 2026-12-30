# Chat widgets

A widget is a TOML file in files that a chat channel names in its meta. chat-view reads the file,
asks its one read-only query of any program, and draws the reply in one of six shapes. Nothing is
compiled or deployed per widget: writing the file and setting the meta is the whole of it.

How one is written, and all its file can say, stands in chat's guide, "Keep something in sight beside a
room" ([crates/app/chat/README.md](../crates/app/chat/README.md)), since whoever writes one reads
programs' guides and not this repository. This page is for whoever changes the code. A key or a kind
that `widget.rs` gains goes into that guide in the same change.

## How it is drawn

- The header slot is one line. It says a grouped list as `🔴 waiting 2 · 🛠️ doing 12` and a text's
  first paragraph. On a phone it stands over the timeline.
- A list in parts heads each section with its icon, its value, its rows and how many of them wear each
  badge, `▾ 🛠️ doing   12  ● 3  ◐ 2`; pressed, it folds or opens the section. A section `order`
  names is left out while it has no rows. The tone `agent` is the colour a person chose as Highlight.
- Under a pointer a row is one line (badge, lead, title, chip, trail); under a finger, the badge and
  title over a muted line of the rest. Assistive tech reads its parts and its badge's `label`.
- A table's first cell is the row's link.
- A text is drawn as chat draws a message (paragraphs, `**bold**`, `*italic*`, `` `code` ``, links,
  lists, quotes, fences (a `mermaid` or `json-render` one as its picture), dividers, `#` headings and
  `|` tables; a line is its own paragraph). In its path a doubled `/` counts as one, and a path with
  nothing at it says so ("Nothing at … yet.").
- Filters compare a value as a template writes it: a string as it is, a number or bool as JSON, null
  or missing as nothing. `|name` is the name chat knows, and `|ago` counts back from the chain's newest
  block, so a widget redraws as the minute turns only when a time it shows writes something else.
- A string of the query that is `{me}` alone becomes the number. No widget ever sends an op.

## How it stays current

- The query stands on the node: it is asked again once an answer it read has moved, never on a
  timer nor because the source program wrote something else.
- So does the question of where the file is: another file's commit asks nothing, and the file is
  read anew when its object moved.
- The program's schema comes from its code: programs `Program(name)` → `entry.code`, `blob.get`,
  the `ducktape.schema` custom section. It is read once per code and kept on the device (view
  `store`, key `widget-schema/<program>`, with the code it came from), so the code is fetched again
  only once the program runs other code.
- A widget whose read failed asks again once an answer it read before the failure moves, or as its
  room is opened again.

## Errors

A file that does not parse, a file missing, a program the network does not run, a query the
program refuses, a reply that does not read: the widget says why in its own place. A read that
failed says which: "Reading forge’s code: …" (its entry or its code, for the schema) or "Asking
forge: …" (the query). A `cursor` whose reply has no `next` beside its rows says so rather than
stop after one page.

Before it asks anything, a widget is held to its program's schema, and one that doesn't fit says
"The widget doesn’t fit forge’s schema: …" with the path and what the schema has there:
- the query fits the program's `Query` (a string holding `{me}` or `{room}` stands for any value);
- `rows` is a path of the program's `Reply`;
- with a `cursor`, the query with the cursor put in is still one query of the program, and `next`
  beside `rows` is a path of the reply. A cursor is a path in the query, so it starts at the query's
  own variant: a query renamed without its cursor fails here, on the first page, not on the second.

## Which programs a widget can read

Any program. A view names no programs: the app host answers a view's
`program.query`, `program.watch` and `program.changes` for whatever program it names, and each program decides
what it answers. An older app host, which read a list of programs from the view's manifest, refuses a
program that list doesn't name, and refuses today's chat-view outright (its manifest lists none).

The code: `crates/app/chat-view/src/widget.rs` (the file, templates, filters),
`widget/live.rs` (the data path), `ui/widget.rs` (drawing; `ui/widget/sections.rs`
a list in parts); the codec is core's `borsh-json`.
