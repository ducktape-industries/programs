# markdown

Markdown as a document, drawn the same way in every view that links it (forge-view's READMEs,
files and change bodies; files-view's `.md` files; chat-view's `text` widgets; conversations-view's
code blocks, tables and headings). It links `view` and, with
its `parse` feature, pulldown-cmark. It reads nothing from a network and writes nothing.

- The model, which is `crates/lib/text/prose` and named here as this crate's: `Block` (`Heading(level, Text)`, `Paragraph(Text)`, `Item(marker, body)`,
  `Code(lang, text)`, `Quote(body)`, `Rule`, `Table(rows)`, its header row first) and `Text`, a
  run of prose with its marked ranges (`Marks`: bold, italic, strike, code, quiet, link).
  `Text::push` adds words with their marks; `Text::trimmed` drops the whitespace either side and
  cuts each run to what is left.
- `parse(text)` (feature `parse`): CommonMark plus GFM tables, task lists, strikethrough and
  footnotes into blocks. Raw HTML stays text, an image is its alt text (quiet), a bare `https://`,
  `http://` or `duck://` word links, a `duck://` address is written as ducklink spells it
  (`crates/lib/text/typed-link`), an email address links to `mailto:` and itself, bare, in `<…>` or behind
  words that lead to `mailto:` (`[icon](icon@2x.png)` is a file), and nothing is fetched. A view
  that keeps blocks of its own (chat-view reads its tables and headings out of chat's paragraphs)
  leaves the feature off and links no parser.
- Code: the crate colours nothing. A fenced block is one monospace text naming its language (a
  fence's language or a file name: `rust`, `ts`, `main.rs`), and inline code is a `Code` mark over
  its own text; the host colours the one and draws the other (wire level 44).
- `desktop`: `render_blocks(name, blocks, theme, on_link, fence)` draws a document, `render` parses
  and draws one (feature `parse`), `block(key, block, theme, on_link, fence)` draws one block, and
  `code(key, lang, text, theme)` a fenced block (a bordered panel scrolling sideways).
- `phone`: the same at the touch ladder (the Expo app's forge Document): `markdown(name, blocks,
  on_link, fence, ladder, theme)`, `block` and `code_box`. Code there takes the panel's whole width, so
  a line longer than it is cut by its edge and seen to go on; what `code_box_with` is given (a Copy)
  lies over the end of the first line, which can be scrolled clear of it, on a ground and in an edge
  of its own, since what the panel stands on (a row at rest, lit, pressed) is not known there.
- Between two rules (`ruled.rs`), for a view whose words take their whole width: each design's
  `ruled_table` draws a table whose columns share its width by their longest words, `ruled::code`
  draws code, and `ruled::source` its lines alone where a line stands round them already.
- A table of more columns than fit slides sideways: a phone keeps each cell on one line, and a
  desktop's and a ruled one's columns are never less than words can be read in
  (`design::least_column`).
- Pictures: `fence` (`DrawFence`) is asked for each fenced block, at any depth, by its key, language
  and text, and what it draws stands for the block; where it draws nothing the block is its code.
  Every caller names one, so no document leaves a fence code by oversight:
  [`fence-view`](../../screens/fence-view/README.md)'s `Fences::in_document`, or `as_code` where no fence is a
  picture.
- Links: a pressed link calls the caller's `OnLink` with its raw destination. Where it goes is the
  caller's. `links::target(dir, dest)` reads one: `Web` (an `https://`, `http://` or `duck://`
  link, for the host) or `Path` (a file of the document's own tree, resolved against `dir`, its
  folder, each segment's `%XX` read by ducklink; never above the root). forge-view opens a path
  in the repository, files-view in the network's files; chat-view opens a link or a mention as it
  opens one in a paragraph. `OnLink::drawing` draws a div of the caller's over a link's words, as
  conversations-view does over a mention's. `OnLink::holding` hears the second button and a held
  finger on a link, as conversations-view does to copy it; without it the nodes around the document
  hear them.
- Labels (`crates/lib/text/prose/src/labels.rs`): `labels::bare_links(blocks)` lists the links drawn as their own address, and
  `labels::labelled(blocks, label)` draws each of them as the label `label` gives it (a view's
  `view::labels::Labels::label`), pressed to its address as before; a `[text](url)` link keeps
  its text, and code is left as it is. `labels::redrawn(blocks, drawn)` is what it is made of, for any
  words a program draws otherwise than they are written, as conversations does a mention.
- By ear: a heading is one with its level, a task's box says Done or Not done, a quote and a fenced
  block (with its language) say so before their words, and a table says its rows and columns and
  each cell its column's name before its words (`design::table`, `design::table_cell`). What
  scrolls sideways, a code panel and a table, is named, since the host makes a named scroller with
  nothing to press in it a Tab stop the arrows read.
- Element ids: a document named `name` keys block `i` as `name-i`; a heading's box is `-h`, a
  table `-table` (a desktop's grid in it `-table-grid`, a cell `-r-c-cell`, its words `-r-c`), a code
  block `-code`, a list item `-li`.

## Repository overview

markdown as a document every view draws the same way: the block model (`Block`, `Text`
and its `Marks`), `parse` (pulldown-cmark, behind the `parse` feature a view that keeps
its own blocks leaves off), and both designs' drawing (`desktop`, `phone`: a document, one block, a code panel, a
table), links pressed through the caller's `OnLink`. forge-view's documents and
chat-view's code blocks, tables and headings draw through it;
[docs/sdk.md](../../../../docs/sdk.md) says what else the SDK and the views already
provide; see its [README](README.md)
