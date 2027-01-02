# What the SDK and views already provide

Read this before writing a piece of drawing or parsing in a view: if it is here, link the crate
and call it. What isn't here is written in the view's own crate, and what that cannot carry is left
out of the view. One of Ducktape's owners is asked for a piece only where the SDK should have it for
programs that are not ours, however many of our views want it ([AGENTS.md](../AGENTS.md),
"A feature uses the SDK, it does not edit it").

## Documents, code and tables: `crates/lib/text/markdown`

- **Markdown.** `markdown::parse(text)` (feature `parse`, pulldown-cmark) reads CommonMark plus GFM
  tables, task lists, strikethrough and footnotes into `Block`s of rich `Text`. Drawn with
  `markdown::desktop::render_blocks` or `markdown::phone::markdown`; a link press goes to the
  caller's `OnLink`. forge-view's READMEs, markdown files and change bodies draw this way, and so do files-view's
  `.md` files. `markdown::links::target(dir, dest)` says where a pressed link goes: the web, or a
  path of the document's own tree resolved against its folder.
- **Code.** A fenced block draws with `desktop::code` or `phone::code_box`, a panel that scrolls
  sideways around one rich text naming the fence's language; the host colours it (wire level 44)
  and a host below 44 draws it plain monospace. Inline code is a `Code` mark the host draws.
- **Diagrams and screens.** A fenced block whose language is `mermaid` or `json-render` draws
  as the picture it writes, through [`crates/lib/screens/fence-view`](../crates/lib/screens/fence-view/README.md):
  the one place that says which languages draw, and what every view's `fence` argument to
  `markdown` comes from (`Fences::in_document`). `markdown::as_code` leaves every fence its code.
- **Tables and headings.** `Block::Table(rows)` (the header row first) and `Block::Heading(level,
  text)` draw through `desktop::block` / `phone::block`, one block at a time, for a view that keeps
  blocks of its own. conversations-view reads its tables (`| … |` lines under a `|---|` row) and
  `#` headings out of a conversation's paragraphs this way (`crates/app/conversations/view/src/markup.rs`) and
  links no parser.
- **The document itself.** `Block`, `Text` and `Marks` are `crates/lib/text/prose`'s, which draws nothing and
  links nothing, so what makes or reads a document with no screen takes it from there: a message's blocks
  (`conversations_contract::document`), a mail's page (`mail::page`).
- The crate's [README](../crates/lib/text/markdown/README.md) is its contract.

## Elsewhere in the SDK

- `view`: the runtime a view is written against (elements, lists, text fields, pictures, the host
  methods, and where a list stood kept on the device: `view::scroll`), and `view::design`: the palette, the type ladders (`POINTER`, `TOUCH`: a few sizes, each a role), spacing,
  `divider`, `eyebrow`, `segmented`, and how keys, bytes, times and accounts read to a person
  (`short_hex`, `fingerprint`, `day`, `plural`, `initial`).
- `view::Seat` (`Context::follow_seat`): which program fills a role here, as the programs role answers and on each of
  its changes. A network picks its own programs, so a view offers what another program does (a button, a link into it)
  only while one fills the role, unless its entry in [catalog.toml](../crates/founding/catalog.toml) `needs` it. A
  test says who does with `cx.host().fills(role, Some(program))`.
- `view-wire`: every method a view may ask of the host (`view_wire::methods`). Its
  [README](../crates/sdk/view-wire/README.md) says what each does and what may be added.
- `policy-view`: "Who can edit" on an item, one policy's facts, and a policy and a party in words, by the ownership role.
- `shareable-view`: "Public link" on a thing its program shows to somebody with no account (the trait `shareable`): the
  line that says a link opens it, and the sheet where one is made or asked for, copied and ended. Its
  [README](../crates/lib/screens/shareable-view/README.md) says what the view around it gives.
- `question-view`: a question put to an agent for whoever presses, in a conversation of the two that no program of ours has to
  keep: sent once whatever becomes of the connection, and answered with where it stands. Its
  [README](../crates/lib/screens/question-view/README.md) says how, and programs' guide, `## Put an agent in an app`, when.
- A conversation drawn in a view, about a thing of its program's or one just asked: `view::embed` of `view::talk::link_to`,
  `.body()`, given a `conversation::frame::Given`. The same section of programs' guide has it whole.
- `call-view`: a call at a thing people look at together: the button that starts one there, and the line that says who is
  in one and joins them, for any program whose things are talked about. Its [README](../crates/lib/screens/call-view/README.md)
  says what the view around it gives.
- `writing-view`: the field words are written in with their formatting, Chat's composer's and a letter's: its marks
  while they are written, the presses that format, and what Enter and a paste make of it. Its
  [README](../crates/lib/screens/writing-view/README.md) says what the view around it does.
- `proof-view`: "Encryption details": the bytes the network holds of something sealed and the public keys of who is in its conversation now, for a view that seals something.
- `trust-view`: reporting a message or an account, blocking and suspending someone: the dialogs, their words and their ops.
- `gallery-view`: a picture seen whole over the view it stands in, out of its place and back, with its neighbours, zoom and
  Download, alike in Chat and Tasks. Its [README](../crates/lib/screens/gallery-view/README.md) says how a view opens one.
- `ducklink`: the `duck://` link's one grammar (`duck://<chain>/<id>/<tail>`, an `owner/name` id
  written `@<owner>/<name>`), and a path on the reader's own chain (`path`, `on_chain`) for a
  program, which can't name its chain. It is core's crate of that name,
  and its README there is its contract.
- `typed-link` (`crates/lib/text/typed-link`): the link somebody typed, for whatever reads typed words into
  links: `bare` says where one with no brackets round it ends, and `address` gives a typed address as
  `ducklink` spells it (`chat/pond@3` as `chat/pond%403`, a `/` at the end, a `?…` and a `#…` left
  off). An email address is a link too, typed with `mailto:` or without: `mails` says where those in a
  text's words stand, `mail_at` whether one starts here, and `mail` the `mailto:` link one is, without
  the subject and words it may bring. conversations' messages, pages and `markdown::parse` read links by it.
- `program::is_id` and `program::slug`: a program id's one spelling (a name, or `owner/name`, each
  name `1..=64` of `[a-z0-9_-]`), and the id written as one segment (`/` as `-`) where a channel
  id names its program.
- chat-view's widgets ([widgets.md](widgets.md)): any program's query drawn as a list, columns, a
  table, a stat or a checklist from a TOML file, with no view code.
