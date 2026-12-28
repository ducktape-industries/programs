# pages

Each page as rows of blocks, and every edit a small op on one block id. Two people editing one
page write different rows, or the same block's row in turn: neither re-sends the page, and a text
edit made against an older revision of a block is carried over the edits that landed since
(consensus orders every op, so the program is the one place edits are transformed; no CRDT).

Each page also keeps its history (runs of edits and frozen versions) and each account's read cursor
on it. Its discussion, and the comments on each of its blocks, are the page's conversation in the
conversations program: resource `page` `<id>`, a block's comments at the part `block:<id>`. What lasts is kept by block: a block's id and its whole
shape. Positions inside a block's text move with every edit, so only the live log and feed hold
them, and only for the anchor window.

## State

Every table is keyed by page first, so one page's rows are one prefix (`seen/` by account first,
and the word index by place first).

- `page/` — each page: its place (`Shared`, or `Home(account)`), the page it is under, who made it,
  and the seq of its latest edit.
- `block/` — each block: its parent and position, kind, text, marks, to-do state and revision.
  Block 0 is the page's title.
- `order/` — each parent's children by position. A position is a byte key between its neighbours'
  (`order::between`), so placing a block writes its own row, never a list in its parent.
- `log/` — the splices that made each block revision, for carrying an older edit over them.
- `feed/` — each op's changes as they landed, by seq, with the op's `tag`: what a follower applies.
- `placed/` — each place's pages, listed in one paged read.
- `placed-newest/`, `placed-newest-noted` — the same pages by the height each was made at, the newest
  first, which is the order `Titles` lists them in; and how far the walk "pages newest first" has
  noted the pages an earlier build made. Until it has noted them all `Titles` reads `placed/`, in id
  order, so it leaves none out, and a cursor from then is refused `stale` once it has.
- `removed/`, `removed-newest/` — each removal, by page: who removed it and at what height; and the
  same by who may bring the page back, the one removed last first, which is the order `Removed`
  lists them in, each with the time of its block (null for one removed before that was kept). Both
  go as the page is brought back.
- `alone/` — each removed page whose removal took that page alone.
- `tree/`, `spot/` — which pages an earlier build kept under each page, by position, and each page's
  position: let go as each is told to the workspace (the walk "pages in the workspace"). No op writes them.
- `shape/` — block shapes by hash, each written once and shared by every run and version.
- `run/` — each run by number: its author, the seq and height it opened at, whether it is open,
  and each block's shape before and after it.
- `latest/` — each run by the seq of its latest edit, newest first: the order `Runs`, `RunHeads`
  and `Unseen` read.
- `open/`, `openblock/` — each author's open run on a page, and which author's open run holds a
  block.
- `blockrun/` — each block's runs, the one opened last first, each with the seq of that run's
  last edit to the block.
- `author/` — each standing block's authors by account, each with the seq of its last edit to
  the block and the run that edit was in; a block's rows go when it is removed.
- `highest/` — each page's highest block id ever made or removed: every `Insert`, `Split`, `Join`
  and removal raises it and nothing lowers it, so `WriteMarkdown` never gives a new block the id a removed
  block had (its comments and links stay with that block).
- `title-word/`, `word/` — the words search reads: each word of a page's title as (place, word,
  the height the page was made at, newest first, page), and each word of its other blocks as the
  same with the block. `CreatePage` writes the title's, and an edit that writes words, moves them
  or removes them (with the blocks under it) adds and drops only the words that changed. Words are cut by
  `crates/lib/words`, as chat's search cuts them. A removed page keeps its rows and search leaves
  it out.
- `frozen/`, `frozenblock/` — each version, newest first, and each version's blocks with their
  shapes' hashes.
- `seen/` — each account's read cursor on a page: the page seq it has read through.
- `threads/`, `onblock/`, `notes/`, `resolved/`, `follower/`, `answered/` — the comment threads,
  notes and followers pages kept before its discussions were conversations. The hand stream
  (`Held`, `Handed`) gives each note to conversations as a message under its block's part and each
  follower as a conversations follower, and then these rows go.
- `writer/`, `written-through/`, `writers-pass`: each page with each account that has written it,
  put by every `Edit` and `WriteMarkdown` and with every block author pages notes (an edit's, a
  closed run's, the walk "history by block"'s), and by the walk "writers" for the edits a build that kept no writers
  made; the page seq through which a page's writers are whole, which an edit moves only when it
  follows on from it, so an edit such a build made leaves the page short until that walk reads
  it; and where the walk's pass stands.
- `hidden/`: each account that keeps to itself which block of a page it is on (`ShowPlace`).
- `live/page/<id>/*`: who may say and hear, over the page's live tracks, which block each person
  on it is on (`crates/sdk/program/src/live.rs`), once someone opened it.

The log and the feed keep an entry for 256 blocks after it lands (`KEPT_FOR_THE_FRAME_ANCHOR_WINDOW`),
the anchor window a frame lands within (core `crates/kernel/host` `ANCHOR_WINDOW`). Each write
drops up to two expired entries of what it writes to. An edit whose revision needs an entry the
log let go is refused `stale`: the client reads that block again and rebases. A follower whose
seq the feed let go is answered `Behind` and reads the page again. Runs, versions, shapes, cursors
and threads are never pruned.

## In the reader's language

The view speaks its reader's language (`crates/sdk/view/README.md`, "The language a view speaks").
The `/` menu finds a block by its name in either language, so what a hand learned in one goes on working in the other.
Three texts are one in every language, since others read them: what the manifest names (`NAME`, `CREATES`), the words
a link to a page with no title stands in (`pages_contract::called`), whichever menu put it there, and what the
notifier says, which is never told a language. What the view asks an agent to write goes out as the reader's own comment, in their language
(`offer.rs`).

## Keys and a screen reader

The view (`crates/app/pages-view`) is written, read and arranged without a pointer.

- **The list of pages** is one Tab stop. The arrows go over the pages, → and ← unfold and fold them,
  and Alt+↑ or ↓ takes a page up to carry it: `Pages`' part of the kit's carried rows
  (`crates/sdk/view/README.md`).
- **A block's words** are a field named by its kind, and ↑ and ↓ past its first and last row go to the
  words above and below, through a table line by line. A title or a heading is a heading to a reader
  too, so it goes by headings as the contents do.
- **The caret goes where the words do** (`Row::caret`): after Enter it stands before the words that
  went below, after Backspace or Delete behind what stands above. Enter takes chosen words out as a
  letter does. At the start of a block it opens an empty line above and leaves the block as it is, so
  a heading stays one and a ticked to-do stays ticked.
- **Tab moves a line of a list in, and Shift+Tab out** (`Doc::indent`), its dot, number or tick box and
  the deeper lines under it with it, the caret where it was in the words. A line goes one level past
  the line above it at most. The view claims both keys where the host gives them up
  (`Hosted::gives_up_tab`): an app from before writes an indent among the words, as every app does in
  a paragraph and in code.
- **A numbered list goes on counting** (`doc/numbers.rs`): what is written, moved or taken out in a
  list that counts up one by one is numbered as it stands, and saved so, since every reader of the
  page reads the number an item holds. A list goes on past a block that parts it, an item that comes
  into it is counted in it, and so is another list that comes to stand under it, unless that one
  begins at a number of its own. A list its writer numbered otherwise, like one that names each item
  by its number, keeps every number.
- **A table grows by the keys** (`doc/tables.rs`): Enter goes to the cell below and past the last row
  makes a new one; Backspace at the start of a cell takes an empty row away, and from the first row of
  a table nobody wrote in the table itself, which is a paragraph again. A table whose cells hold words
  takes no other kind, since none has a place for them. A table, a divider or a picture picked in an
  empty block takes that block's place, else it stands right under it, and the caret goes on in the
  table's first cell, or below the divider or the picture.
- **A paste takes words** and lands them as blocks, or pictures ("Pictures put in a page"). A clipboard
  that holds neither, or that a browser does not hand over, is said over the page, since the key alone
  would show nothing.
- **Backspace under a picture and Delete over one** choose it, as Escape would, and take the line they
  were pressed in with them where it holds nothing. A picture has no field, so words joined to it
  would go into its name, which nobody sees (`Doc::picture_beside`).
- **Escape chooses the block** the words are in. ↑ and ↓ then choose any block, those with no words
  among them (a picture, a divider, an embed), Shift takes more, Ctrl or ⌘ with Shift moves what is
  chosen, Delete takes it off, Ctrl or ⌘ with C copies it, the comment shortcut comments on it, and Enter
  writes in it again, or opens what an embed shows. Each of several says how many are chosen. An open
  embed's grip does the same for a hand alone, so it is no stop, and says it is dragged.
- **A drag chooses the same stretch** (`Doc::stretch`), as does a press with Shift: every block drawn
  from one end to the other, those with no words among them. What stands under a chosen block goes
  with it (`Doc::outermost`), so it is copied, moved and deleted once.
- **What a press opens takes the keys**: History and Discussion opened by a key hold them, and their
  close gives them back.
- **Told as it happens** (`aloud.rs`): what was refused or not saved, a delete that asks to be
  confirmed, what moved blocks now stand under, and a comment someone else makes, once its
  writer's name is read. Each edit another account lands is not: an agent writing a page would never
  let a reader speak.

- **The menu a `/`, a `[[` or an `@` opens** is walked from the block's own field, which names it
  (`walks`): the row the arrows are on is what a reader hears, with its place among the others.
  It stands under its line, and over it where the pane has no room below; the format bar and a
  link's chip stand over theirs, and under it at the pane's top. None covers the line
  (`ui::popup_by`): the menu is no taller than the larger side of its line holds wherever that line
  is, and its rows scroll. It keeps the height of two rows even in a pane with less room than that.
- **A table's rows and columns** are added and deleted beside the caret's cell by words, not by keys
  alone (`ui/tables.rs`): under the table for a pointer, where their line is kept free so nothing
  moves as they come and go, and on the bar over the keyboard for a finger, between its undo and the
  comment. Under a pointer the page's undo stands with them, as "Undo delete", while the last thing
  done was a deletion in that table that still fits it (`Doc::last_deleted_from`), so a slip is
  taken back by a press too; under a finger the bar has it always. The only row or column is emptied
  and stays, and a table nothing is written in goes. The words show while the caret is in a cell and
  stay when a press takes it nowhere.
- **A line is told how wide the pane is only where nothing else will do.** A page sends all of its
  lines, those out of sight too, so what is worked out from the pane's width is sent again for each
  of them, at every step of an edge that is dragged or as it passes one width. The app lays them out
  by one rule at every width instead (`ui/across.rs`): the words stand in the middle and give way as
  the pane narrows, and the lane right of them takes the margin, up to a side's width and never less
  than the widest mark of comments on a line of the block and the faces of the agents at work there need. A table's column somebody sized keeps its width and the
  others share the rest, down to their least (`columns::Width`), and a picture is as wide as it is,
  down to the page's width, in its own shape. A table's lines leave the same room for a toggle around
  it and for the lane, so its last column is whole.
- **The comments on a table's cell are counted right of the cell's line** and open under that line, each
  cell with a mark of its own in the order the cells stand (`page_lines::blocks_on_line`), behind the
  faces of who commented where the margins hold faces. The cell is raised as a block with comments is. What
  just happened, a link and the bar of a changed line find a cell by the same line.
- **An agent at work on a block stands right of its words** (`ui/at_work.rs`), on every pane: its face,
  with a ring going round it while its turn does, behind the count of the comments, so nothing that
  stood there moves as it comes. One called in a table's cell stands right of that cell's line, and
  every line of the table leaves the same room for it. The face takes the same room whatever its agent
  does, so a narrow lane never cuts it and it stays where it is as the turn goes on. What the agent does
  is the face's tooltip and its name to a screen reader, and a press opens the agent's conversation.
- **Four things on a page go by the pane's width**, and each is sent for its own lines alone. The
  faces of who wrote, changed and commented on a block stand only where the margins have room for them
  (`margins_hold_faces`): in a narrower lane they would go on to a next line and make their block
  taller. What an agent alone on a block does is said beside its face only where the margin has room for
  the words (`margin_holds_what_an_agent_does`). The others are a bubble of what was just said, for where
  it stands, and a table wider than the page, for how far it can slide. The paper asks the last once for
  all tables (`Marks::slid`), with the room the app keeps beside the page for its scroll bar taken away (`of_the_page`).
- **The box of a whole table's comments** stands under its last line (`Row::foot`), so its rows stay
  together, and opening it turns the page to that line.
- **A table wider than the page** slides to the column the keys come to or that is written in
  (`columns.rs`), and with large letters most tables are. A cell under a hand stays where it is.

A block kind added to `Kind` is given its words in `words::kind`, which its row, its field and what is
told of it read.

## Text

Offsets are UTF-8 bytes; one inside a character or past the end is refused, whatever the bytes an
edit names add up to (`text::end_of`). `text::transform` carries one splice
list over another read at the same text: text both sides insert at one offset keeps the landed
text first, and a stale delete keeps what was typed inside its span since. Either side carried
over the other ends on one text, so a client that carries its pending edits over what it hears
lands where the program lands them. Marks move with every edit: bold, italic and strike take in
what is typed at their end. A mention is a mark that stays whole (`Style::is_whole`):
`text::apply_keeping_tokens_whole`, which `EditText` applies once an edit is carried, lands text
typed inside a mention at its end and widens a delete that reaches into one to the whole mention, carrying the edit's later splices
over each such move, so no edit ever splits one.

## History

A run is one author's edits over a set of blocks, with no clock. An `Edit` by author X changes a set
of blocks S: every block it wrote, put in or took out, each kept as it stood just before the edit
first changed it (a removal changes the block and every block under it, a `Split` the block and the
new one, a `Join` both blocks and the children it moves). An edit that changes nothing leaves no
history. Any other does, once it has applied:

1. Every other author whose open run holds a block of S has that run closed.
2. If every block of S is in X's open run, the run goes on to this seq.
3. Otherwise X's open run, if any, is closed and X opens a run over S.

Closing writes each block's shape as it stands (or `Removed`); opening writes each block's shape
before the edit (or `New`). Both are read from the rows kept before the change, so a closed run
never carries another author's edit, and a refused edit writes nothing. Two people typing in
different blocks keep one run each; taking turns in one block splits their runs. A run nobody closes
stays open, however long ago its last edit was, so an open run does not say that its author is at
work (`Presence` says who is on the page), and `Freeze` closes every open run on its page. Old apps,
new apps and agents leave the same history, since the rule is the program's and `Edit` is unchanged.

Each block keeps its own history beside its page's: every `Edit` writes, for each block it
changes, the run's row in `blockrun/` and the author's row in `author/`, both with the edit's
seq. A run that opens writes them for each of its blocks; an edit that extends a run writes them
only for the blocks it changes, so a block's seq is its own last edit, not the run's. A removed
block and every block under it lose their `author/` rows in the same edit and keep their
`blockrun/` rows. A block's runs read newest first are also its latest change first: a run on a
block opens only once every other run holding it has closed, so a reader of what changed past a
seq stops at the first run at or below it. Who wrote a
block and when it last changed are one keyed read, never a walk over the page's runs.
The walk "history by block" writes the same rows for runs kept before this, from each run's blocks and the seq
of its latest edit.

A version (`Freeze`) keeps every block's shape hash under the next number: one op, so concurrent
freezes become consecutive versions.

### The shape contract

`Shape` is a block's every field but its id, revision and author (`parent`, `pos`, `kind`, `text`,
`marks`, `checked`), and `shape_hash` is the SHA-256 of its borsh bytes. `shape/` keys and every
run's and version's hashes are this encoding, and a view compares a block as it stands against a
version by calling `shape_hash` itself. So `Shape` never changes: one more field would make every
unchanged block read as changed. A different shape is a new type with a new hash, never an edit of
this one.

## Ops: who may call each

- `CreatePage { page, place, parent, title }` — any account into `Shared`; into `Home(a)`, only
  account `a`. The id is the caller's; a taken one is refused, naming a free one. With a `parent`, a live
  page of the same place, the page is filed last under that page's entry in the workspace for its
  maker, in the same act (hierarchy's `register_made`, `crates/app/hierarchy/README.md`), so one
  made under a page of its maker's Personal Workspace is the maker's alone from its first moment,
  and where the workspace refuses that filing nothing is made. With none, or made by an account of a
  linked network, which files nothing here, it is registered for
  everyone and is Ungrouped until someone files it. **Which page sits under which is the
  workspace's alone:** pages keeps no copy, so the two can't come apart; a `Page`'s `parent` field
  is retired and null, `where` and `trails` there say where a page sits, and `file` moves it.
- `Edit { page, tag, edits }` — any account on a `Shared` page; on a `Home(a)` page, only `a`. The
  edits apply in order, all or none, each on one block id: `Insert`, `EditText`, `Mark`, `Move`,
  `Remove` (with its children), `SetKind`, `SetChecked` (to-dos), `Split`, `Join` and
  `RemoveAsRead` ("Two people at one moment"). An `Embed { link, show }` block
  holds one duck:// link and nothing about what it names, and `show` says how it is drawn: `Card`,
  `Picture` or `Live`, changed with `SetKind`; the pages view draws every embed, whatever its
  `show`, as one collapsible card that runs it live when unfolded: a Grida canvas starts unfolded and
  anything else folded. A link to another page is its card alone, since the app frames no view in one of
  the same program. An unfolded frame owns presses in its content, including Shift,
  and keys sent to it. The row grip still starts block selection and a drag from a
  previous row can extend through the frame. For example a Sketch board opens for
  reading; choose Edit here inside it to draw, without changing the paragraph selection. An `Insert` or `SetKind` whose link does not read as one is refused. A `SizedTable { aligns, widths }` is a table whose columns were sized: each
  column's width in hundredths of a rem beside its alignment, set with `SetKind`; markdown
  writes it as the plain table it holds. Answers each edit's block
  revision after it, and moves the page's runs (History). A run that opens while the page's newest
  run is another's, or while the page has none, leaves one `edit` notice in the page's
  conversation, written as the editor (a conversations `Relay`) and linking `<page>/run/<n>`,
  which `LinkPreviews` names by the page's title: one entry each time the page's editor changes.

  **Two people at one moment.** An edit carries what its sender changed and nothing they only read,
  so whichever of two edits lands first, the words of both stand. Text is carried over what landed
  since (Text); of two kinds or two ticks the later stands. What a writer means of a whole block is
  its own edit, since only the program sees the block as it stands when the edit lands:
  - `Split { block, rev, at, new, parent, after, kind }` cuts the block at `at` of the text of `rev`
    and moves the words past the cut, as they stand, to the new block. What someone wrote right at
    the cut stays before it, and a cut inside a mention falls after it.
  - `Join { block, into }` puts the block's words, as they stand, at the end of `into`, and its
    children last under `into`, then takes the block away. The title holds no blocks, so the children
    of one joined into it stand first on the page. A block that is gone was joined or removed by
    someone else: nothing is written. An `into` that is gone, or that is under the block, is refused.
  - `RemoveAsRead { block, seq }` removes the block and what is under it as it was read at the
    page's `seq`. Words someone wrote in it since, and blocks they put under it, keep all of it;
    words written since in a block this op cuts or joins count where they went. A `seq` the feed no
    longer reaches back to is refused `stale`.

  An edit whose wish already stands (the kind it sets, the tick, a block already gone) writes nothing
  and is not refused; its event is still told, so its sender hears it land. A block that is gone is
  otherwise refused by its number. The feed tells a split, a join and a removal in the changes it
  always had (`Text`, `Marked`, `Inserted`, `Moved`, `Removed`), so an app older than these edits
  goes on reading it. `crates/app/pages/src/two_writers.rs` holds each case in both orders.
- `WriteMarkdown { page, parent, after, tag, text }` — whoever may edit the page. Reads `text`
  with `markdown::read`, the reader the view's paste uses too, and lands its blocks as one edit
  under `parent` after `after`: `Insert`s (tables as their rows and cells, toggles with their
  blocks) and a `SetChecked` for each `- [x]` to-do, through the same path, history and feed as
  `Edit`. A `<@N>` mention shows account N's name from identity (`Get`), or N when it has none.
  pages picks the ids, from one past the higher of `highest/` and the page's highest block, and
  answers them in document order; markdown that reads as no blocks writes nothing. A duck:// link in
  it is kept as ducklink spells it, however it was typed (`crates/lib/typed-link`), and so is one a
  person types in the view: in a block's words, as a link's address, or alone in a block they embed.
- `Reword { page, tag, changes }` — whoever may edit the page. Each change names a block, the words
  `find` that stand there once, letter for letter, and the inline markdown `with` that takes their
  place, so nobody who writes counts bytes: a count one off spoils a page without a refusal.
  Words that stand twice, or not at all, are refused, and so is a `find` that takes in a part of a
  mention. It splices no more than differs (`reword.rs`), so a mention, a style or another writer's
  words beside the change stay; new words take the styles of the ones they replace, and a link in
  `with` takes the place of the link there. In a block of code or raw markdown `with` is taken as it
  is. It lands through the same path, history and feed as `Edit`, as `Text` and `Marked` changes,
  and answers each change's whole block in markdown as it reads after it.
- `Freeze { page, note, marks }` — whoever may edit the page. Answers the version's number.
- `Seen { page, seq }` — any account, for its own cursor only: a lower seq leaves it, one past the
  page's seq is refused.
- `RemovePage { page }` — a `Shared` page's maker; a `Home(a)` page, only `a`. One they removed
  already stays removed and nothing is refused. It writes one
  `removed` row, that row's place in `removed-newest/` and its `alone/` row (a removal that takes the
  page alone) and nothing else. A
  removal from before removals took their page alone also hid each page under it, by the `parent`
  those pages' rows were left with, which no answer names. As the workspace is told where a page
  sat (the walk "pages in the workspace"), its parent is let go and a page hidden so gets a
  `removed` row of its own; until then its parent hides it. The page alone leaves `Placed` and
  `Behind` (the pages the
  workspace files under it stay), `Page` answers null for it, `Edit` and `Freeze` on it are
  refused, conversations is told to read the page's access again,
  which closes its conversation to posts, and the program filling the hierarchy role is told it
  ended, so it leaves the workspace; the entries filed under it are Ungrouped, or, under a page in a
  Personal Workspace, take its place there and stay its owner's alone. `BringBack` undoes it,
  and nothing is erased: blocks, threads and history still read, by whoever read the page
  as it was removed (a page kept in a Personal Workspace, its owner alone), and the chain keeps
  every write.
- `CarryOn` — any account: the next page of what an upgrade began (`crates/sdk/moves`); nobody has to send
  it. What pages walks so is `MOVES` in `src/upgrade.rs`. "pages in the workspace" registers each
  live page with the program filling the hierarchy role, each with the pages an earlier build kept
  under it in `tree/`, in their order (or under the parent its row names, where `tree/` never held
  it), and lets go of what it told in the same run, so a page someone has taken out since is never put
  back; its last run sends `RegistersAll`, so the workspace may sweep the entries of pages removed
  before. The hierarchy that fills the role has to be one that files a page registered before (its
  `register`, task 1352): **set hierarchy before pages**, since an older one passes the parents over
  and they are gone. "who reads a kept page" has conversations read each kept page's access again
  (`Retell`), since a kept page's discussion first opened under a pages build that knew no Personal
  Workspace stays open to anyone until then. "removed pages by who may bring them back" notes in
  `removed-newest/` what was removed before that row was kept; until it has, `Removed` leaves those out.
  A row that stands it leaves as it is: nothing else keeps the time a page was removed at.
- `BringBack { page }` — whoever `RemovePage` lets remove the page. It takes away what the removal
  wrote, so the page is again all it was: blocks, history, versions, read cursors, comments and the
  links to it, listed, found and edited as before. Whoever was told of the removal is told of the
  return: conversations reads the page's access again, which opens its conversation, the live room
  of a page everyone reads opens again, and the program filling the hierarchy role is told it stands
  (its `bring_back`), which files it where it sat with the pages it held
  (`crates/app/hierarchy/README.md`, Brought back). pages keeps no place of its own to go back to:
  where a page sits is the workspace's alone. A page that stands stays as it is and nothing is
  refused, so one brought back twice, or from two screens, comes back once. A page kept in someone's
  Personal Workspace is no page at all to anyone else, in the refusal too. **Set hierarchy before
  pages**: one that knows no `bring_back` refuses it, and the page then stays removed whole.
- `Kept { rest }` — the program filling the hierarchy role alone. The page that `rest` names went
  into or came out of a Personal Workspace: pages retells conversations, which reads the page's
  access again.
- `PrepareLive { page }` — any account that reads the page. Opens the live room `page/<id>`, where the
  people on the page now say which block they are on: each account under `at/<its own number>/`
  alone, all of it heard by whoever reads the page. What a track is called and what one object on
  it holds is the contract's (`pages-contract` `presence`), so any view of a page shows the same
  people. A view sends it when the node answers that the
  room is not open yet, so it is sent once in a page's life. Refused for a page that is removed or
  kept in a Personal Workspace.
- `ShowPlace { shown }` — any person, for themselves; an agent, which nobody sees on a page, is
  refused with whom to ask. Whether the others on a page may see which block
  it is on, on every page; they may until it says otherwise. The account's own view keeps it (it
  says no place while this is off), and it still sees where the others are.
- `Handed { through }` — conversations alone. Lets go of the rows conversations took from `Held`
  up to `through`, sends each follower it passes as a conversations `Follow`, and has
  conversations read a page's access again once its last note is handed.

No op registers pages with conversations as a program whose pages are discussed there: `init` does
as pages is founded, and `upgraded` as its code changes (its hooks: `Discussable`, `MayPost`, `Label`, `Link`, its part label hook `PartLabel`, its place hook `PlaceOf`,
its link place hook `LinkPlace`, and the hand stream while pages holds notes from before; and to the program filling the hierarchy role its keep hooks, `Alone` and `Kept`; its switches: `NotifyParent` on, so a
block's comment leaves its bare link as an activity row in the page's conversation, and `Threads` off, so its conversations take no thread reply; the keep hooks and the pages it files follow once the program at the hierarchy role has landed, where both come together). While pages still holds notes from before, it offers conversations its history so the stream can move it. A page's
access there: anyone reads and anyone posts on a `Shared` page, a `Home(a)` page asks `MayPost`
(only `a`), a page in a Personal Workspace is read by its owner alone and asks `MayPost` (its
owner alone), and a removed page is closed. `CreatePage` makes its maker a follower of the page's
conversation.

A version's `Style::Mention` marks are told to whichever program fills the `notifications` role (attribution, where a
founding seats it; none, and no one is told), at the strength an account's act gives (alert), as
one `Report` (object `version`
`<page>.v<n>`, the sender left out) with reason `mention` for each account they name, in the order
they stand; a version that mentions no one tells no one.

An `Edit` that changes the set of accounts a block's marks mention (each block it names, and every
block under a removed one) tells the role that block's whole set as one `Report` (object
`block` `<page>.<block>`, revision the edit's seq), the sender left out unless the block already
mentioned them. Attribution records only who was added or withdrawn, so a mention that stays
through later edits, moves or rebases is told once. `Words { change }` words each for the role: the
page's title and that it mentioned them, filed under the page and opened at the block or version.
Other edits wake no one: an agent reads
`Behind` and `Unseen` and then sends `Seen`.

## Pages kept in a Personal Workspace

A page filed in a Personal Workspace (`crates/app/hierarchy/README.md`, Kept folders) is read and
changed by that workspace's owner alone. pages keeps a row of its own for each such page
(`hierarchy_contract::keeping`, `keeper/`): when the workspace sends `Kept` for one that went in or came
out, pages asks it who keeps the page and writes the answer. So who fills the hierarchy role later,
or that none does, opens no page. `keepers-learned` says how far pages has read what was filed
before it kept rows: each op learns the next twenty, and a page not learned yet is asked of the
workspace, or, with no program in the role to ask, read by the chain alone. pages decides at its
one boundary, `crates/app/pages/src/kept.rs`, which every op and query passes:

- every op that writes a page (`Edit`, `Freeze`, `Seen`, `RemovePage`,
  `WriteMarkdown`, and `CreatePage` under it) is refused to anyone else, and `BringBack` answers
  them as it answers for a page nobody made;
- every query naming a page is refused to any reader but its owner and the chain, read for the
  account its key acts or reads as (identity-contract `Reading`); every listing (`Placed`,
  `PagesOf`, `Search`, `LinksFound`, `Behind`, `Removed`) leaves it out, and `LinkPreviews` answers no title
  for it;
- `Discussable` answers its owner as its one reader and posting `Asked`, and `MayPost` answers its
  owner alone, so its conversation is the owner's alone; the workspace's `Kept` has pages retell
  conversations as it goes in or comes out;
- `Presence` answers its owner null, `PrepareLive` is refused, and `Kept` ends the page's live room
  as the page goes in and opens it as it comes out, so who is on a kept page is told to nobody.

A page made under a private page before the workspace filed pages as they are made is read by
everyone until its maker files it, and so is a page left under a private page that was deleted before
`Kept` went on answering for what had ended. Nothing in the state tells either from a page meant to
be shared, so no upgrade files them.

`Alone { rest, account }` is the workspace's question before a page goes in: the account made the
page and is its one writer, as its `Home` page or by `writer/` for a shared page (false while its
`written-through/` row is short of its seq, until the walk "writers" reads the edits in between). Of the hooks
conversations asks, `Discussable`, `MayPost`, `Hearing`, `PartLabel`, `PlaceOf` and, for the page
itself, `Label` answer conversations and the page's readers: conversations shows a title or a place
to those readers alone, and answers anyone who may read, post and hear. A block or a version has no
conversation, so no one but pages knows its readers, and `Label` of one checks the reader itself.
Which account keeps a page is therefore visible to anyone; its title and text are not.
`Link`, `LinkPlace`, `Held`, `Holds` and `Shapes`, by hash, name no page's content and answer anyone. The boundary itself
(whom the workspace keeps an address for, whether a reader sees it, which ops tell) is
`hierarchy_contract::keeping`, shared by every program whose resources go in; `kept.rs` keeps only pages'
addresses, `Alone` and which op or query names which page. This is a query gate, not secrecy: a node reading the chain's blocks reads
every page.

## Queries (anyone, but a kept page's owner alone)

Every listing takes a `PageRequest` (limit, 20 when null, and a cursor).

- `Page { page }`, `Blocks { page, list }` (a page of block rows), `Since { page, after, limit }`
  (feed events after a seq, or `Behind`), `Placed { place, list }` (a place's pages, each with
  its title; a removed page is left out, so a page of answers may hold fewer than its limit and
  still go on). `Page` answers null for a removed page.
- `PagesOf { place, pages, list }` (the live pages given that stand in a place, in the order
  asked, each with its title; one removed, in another place or missing is left out).
- `Removed { account, list }` (the removed pages the account may bring back, the one removed last
  first, each with its title and the height and time it was removed at). Anyone may ask it of any account, so
  an agent finds what a person deleted; a page removed in a Personal Workspace is told to its owner
  alone, and neither the rows nor the cursor say that one was left out.
- `Titles { place, list }` (the pages of a place, the one made last first, each by its number and
  title alone; of two made in one block the lower number first): what a reader keeping a place's
  pages follows, since no edit under a title moves it.
- `Search { place, text, list }` (the pages of a place holding every whitespace-separated term of
  `text`: first those whose title holds them, `in_title`, then those with a block that holds them
  all, with the first such block, each part newest page first). It joins one `title-word/` or
  `word/` list per word, each skipping ahead to the furthest page any list reached, so the rarest
  word sets the cost, and checks each candidate's text as typed. Words cut as in chat's
  `TextSearch`: the last word may be a start, a page of answers reading some of the words that
  begin so and `next` going on to the others (beside whole words it is joined with them where few
  words begin so, and read for in each candidate where many do), and a script written without
  spaces is found inside words. A page of answers ends once it has spent what one question may, and
  before a page it can't pay for unless it began there (`words::Budget`), so it may hold fewer than
  its limit, or none, and still go on: a reader goes on while `next` is there. A text with no word
  is refused; a removed page is left out.
- `LinksFound { text, page }` (the contract `store::found`): what `Search` finds in the reader's
  `Home` and in `Shared`, as links, every page titled so in either before any that says so, the
  latter by the block that says it with its title beside. One question spends what one search may
  over all of it.
- `Runs { page, list }` (the one edited last first), `Versions { page, list }` (newest first),
  `Frozen { page, n, list }` (version n's blocks and hashes), `Shapes { hashes, list }` (the
  shapes asked for, a page of the hashes at a time).
- `RunHeads { page, list }` (the same runs in the same order, each with its first block and how many
  it holds in place of them all: a run holds every block one author wrote in one go, a whole page
  of them when it was written at once), `RunBlocks { page, run, list }` (one run's blocks, in the
  order it first edited them, each with its shape's hash before and after).
- `ChangedSince { page, n, list }` (the blocks that stand otherwise than version n kept them, or
  were made since, each once with who edited it last, those of the newest run first). A freeze
  closes every open run, so it reads the runs opened after the version and none before, whatever
  the page holds; it reads `list.limit` of their blocks at a time, so a page of answers may hold
  fewer than its limit and still go on. A version the page has none by is refused.
- `Unseen { account, page, list }` (the runs edited past the account's cursor),
  `Behind { account, place, list }` (a place's pages edited past it; a page of the place is read
  at a time, so a page of answers may hold fewer than its limit and still go on).
- For conversations: `Discussable { kind, id }` (a page's access, null for no such page),
  `MayPost { kind, id, sender }`, `Label { kind, id }` (what a page, or an object pages tells
  attribution about, is called and where it opens: a `page` `<page>` reads as its title and
  `[page]`, a `block` `<page>.<block>` as its page's title and `[page, block]`, a `version`
  `<page>.v<n>` as its page's title and `[page, v, n]`; null for a removed or missing page), `Link { tail }` (the page a page link's tail `<page>` names, so a link to a page
  names its conversation), `LinkPlace { tail }` (the conversation place a tail names, read from
  the tail alone: `<page>` the page's own conversation, `<page>/<block>` and
  `<page>/<block>/comments` the page's `[block:<id>]` part, so whoever waits on a link to a block hears that block; null for a
  version or a run), `PartLabel { kind, id, anchor }` (a block `[block:<id>]` of a live
  page: its first line and its link path `[page, block, comments]`, which opens that block's
  comments; null for a removed page or block or any
  other part), `PlaceOf { kind, id }` (where an object pages tells attribution about is
  discussed: a page and a version at the page's own conversation, a block `<page>.<block>` at the
  page's `[block:<id>]` part, so an agent a block's mention woke shows as working beside that
  block; null for a removed or missing page or block), `Held { limit }` (the next rows of the hand stream) and
  `Holds { message_id }` (whether a note by that message id has not been handed yet).
- `Editing { page, list }` (in block order, each block an open run holds with that run's
  author, however long ago its last edit was: a run says which edits belong together, never that
  its author is at work now, which only `Presence`'s tracks say of a person). `EditingOf { page, blocks,
  list }` answers the same for the blocks given, in the order asked, leaving out one no open run
  holds: what a reader asks of a few blocks alone.
- `BlockRuns { page, block, list }` (the runs that edited one block, the one opened last first,
  each with only that block's shape before and after and the seq of its last edit to it),
  `Authors { page, list }` (each block's authors in block order, each with the seq of its last
  edit to the block and its run), `Cursor { account, page }` (the seq the account has read the
  page through, 0 when never).

- `Presence { page, account }`: the live room where the people on the page now say which block they
  are on, and whether `account` lets the others see its own; null for a page that is missing,
  removed or kept in a Personal Workspace. Who is on the page is only ever in that room's tracks,
  each up while its person has the page on screen, so nothing of it is on chain and none of it is
  answered here.

Cursors are on chain, so who has read which page through which seq is public.

`LinkPreviews { paths, page }` answers the link_previews contract (`store::labels`): a page link
(`[page]`, `[page, block]`, a block's comments `[page, block, comments]` or a version's
`[page, v, n]`) reads as what the page is called (`called`), and a removed or missing page as null.

## A page nobody has written in

A page just made has an empty title and opens with the keyboard in it, so whatever is typed there is
the title. `Untitled` is the hint of the empty field and what such a page is called wherever it is
named: its pane, the lists, the pages `[[` offers and the link it writes, a frozen version of it, its
conversation, a notice. The contract's `called` says so for every one of them, and a title of nothing
but spaces is no title. A page somebody titled `Untitled` keeps that word as its title. Enter in a
title goes on under it. The bar that turns and marks chosen words stands over a block's words and
never over the title's: a title is the one block that takes no other kind.

While a page holds nothing but its title and empty lines and nobody commented on it or on a block of
it, the view offers under them to have an agent write it (`crates/app/pages-view/src/offer.rs`): the
first agent harness's `Askable` lists for the reader, by face and name, then a few jobs and the
reader's own words. A job goes out as the reader's own comment on the page (conversations
`PostText`) that names the agent, and Discussion opens on it. That comment is what ends the offer,
for every reader, once the page hears it: pages keeps nothing of the offer, and the view holds the
job only until then, so a page says one job at a time. The agent goes on from there as from any
comment, and whatever more is wanted is said in the comments. Own words open Discussion with the
keyboard in its composer and a line that says to name the agent, since a comment that names nobody
calls no agent to a page none has spoken on.

The offer asks pages' own `Discussable` and stands only where anyone may read and post: an agent
writes on nobody's `Home` page and reads no page kept in a Personal Workspace. Where no agent answers
the reader there is no offer. So the app's New and the phone's + make a `Shared` page, which people
and agents write together, and a `Home` page is made with the + beside Mine.

## In a link's card

The card's own line says the page's title and a press on it opens the page, so in one (`view::Given::inline`)
pages-view draws the page's words to read and nothing of the screen around them (`card.rs`). They are drawn as
a version's are (`frozen::lines`, `ui::history::to_read`) and never with the editor, so nothing is written, ticked
or commented there and no menu opens. A picture is drawn as on the page, and an embed is its link. The list is
as tall as its lines up to what the card gives it (`ListSizingBehavior::Infer`) and scrolls past that; an edit
that lands changes its lines alone and leaves the reader where they were (`Rows`). The link of a block opens at the
line that holds it. The link of a comment (`Target::Message`) shows that comment alone, as conversations draws
it, and the link of a version or an edit the page's history with no Freeze and no bar over it. Whatever is
pressed, a link to this same page too, opens in the app, for nothing leads back in a card. Until the host has
said what frames the view (`Pages::framing_heard`) it draws nothing, and neither until the page and all that is
drawn of it are read (`Pages::settle_opening`), so the card opens once and never shows the list of pages; a page
that is refused or gone says so at once.

## Opening a comment

A conversation link naming a message opens Discussion at that message. For a block comment,
including one opened from a notification, the view selects the requested sequence in the
block's `MessagesAroundAt` result. It uses that message's ID to find the corresponding
activity in the page conversation (`MessageById`). A page and its parts share a sequence
space, but a comment and the activity quoting it are distinct messages. Both links target
the activity's sequence in Discussion.
This path needs no live block. The quotation in Discussion still opens the block and its
comment box through the block's comments link, which names no message.

A comment box the reader opens at its block (the lane's control, the toolbar or the shortcut)
asks its conversation for the keyboard (`conversations_contract::frame::Given { compose }`), so the
reader writes at once. One opened by a link, a notification's included, or by a comment that just
rose is opened to be read and asks for nothing. A box closed leaves its block in hand, with the
caret in its words, a cell's in that cell, under a pointer and with the keyboard down under a finger.

Where the page itself brings the keys to words, nothing stays chosen there
(`Doc::chooses_no_more`): a box closed, a link or a line of History that leads to a block, find
closed, an arrow from the words beside, a step to the row under. What was chosen in them once is not
seen as the reader comes back, and the first letter typed would take it away. What goes on with the
words chosen, such as a mark, a link or an undo, keeps them chosen.

Under a finger a block with no comments shows the control to start one while it is the block in
hand: the one the last press landed on, its own control being part of the block wherever it is
drawn. Where the page's margins have no room for faces, as on a phone, only a block that takes no
caret does (an embed, a picture, a divider, a drawn code block): a control that came beside pressed
words would wrap them anew under the finger, and the bar under the page has Comment for the block
that holds the caret. The page hears each press before the block under it does, so it lets the block
in hand go only as a press that no block heard comes up, never as it goes down: the control being
pressed would be taken away under the finger, and its click lost.

A box that opens stands in sight (`crates/app/pages-view/src/sight.rs`). The app tells the page where
its paper is and where the block's line and its box are, and the page moves by what the paper
hides of the box's foot, where the composer is, as the box opens, as it grows with what it holds,
and as the paper gets shorter over a keyboard. The app tells places in the drawing itself and where
the list stands only after it, so the page moves by places told while the list stood still, and asks
for them once more when it was turned to the block first. A box the reader scrolls out of sight is
left there, and one a return to a visit opens again leaves the page where the reader stood.

## What just happened to a page

What others do to an open page shows once where it happens and rests (`crates/app/pages-view/src/fresh.rs`,
`ui/fresh.rs`). Another account's edit, heard on the page's feed, lights its line under the editor's
name and clears; a to-do it ticks is struck and slides instead (below, "What a tick does"), and an
item numbered again as its list counts on is no line written in. A comment
newer than those the page opened on (conversations' `Quotes`) rises by its block's comment mark: the
face and name of who said it and how it opens, which is its paragraphs up to the first list, code or
table, cut between words, without the reader's own name where it begins by calling them. It stands
over the lines above the mark, or in the margin where the margin holds it, for as long as its words
take to read, and folds into the mark; a press opens the comments to be read. A ring beside the
title shows how many of the page's to-dos are done and sweeps on as one is turned, the reader's own
too; a page with no to-do has none. Only a line in view is told, and one that leaves view is
forgotten, so scrolling back plays nothing again. The reader's own edits and comments are not told,
and neither is a comment on a block whose comments are open.

## What its view keeps until it is answered

The view holds what is typed by account and page (`crates/app/pages-view/src/unsent.rs`), whether the page is open or was
left. One edit is out at a time and what was typed after it goes next. Refused, the words stay in
the page. Where the page has moved since the edit was made, it is made again of the page as it now
is and sent by itself; where it has not, the reason is shown beside the words until the next save,
and a reader who has left is told on whatever is open, for as long as those words are not saved and their
page is not open (`Pages::left_unsaved`). A page that is only read sends nothing.

What stands is held as what happened (`Saving`), and said as it is drawn, so it follows its reader's language: a reason
the view found itself is a `Loss`, and only a refusal of the program's is held as its words. A record on the device
keeps it so too, which is why a new state goes last in the enum: a record an older view wrote is still read.

### Someone else's edit, and mine not sent yet

What the screen shows is what was heard, with this view's own edits played over it by the program's
rules (`crates/app/pages-view/src/replay.rs`). Every change heard is taken in that one way, whatever
the reader was doing: their words are carried to where the ones around them went, into the block
theirs was joined to or cut into. A block someone removes while the reader has unsent words in it, or
has put a block under it, stays on their page whole and goes back with the next save. A block the
reader removed stays when someone has written in it since.

What is sent is the difference between the page shown and the page heard (`sync.rs`), and in a text
only the places that differ (`splices.rs`), so words the reader left alone are in no edit. A cut and a
join can't be told from a difference: each is kept as the key that made it is pressed, with what was
typed before it, until it lands, and over a restart. An edit can name a place only in words the page
has had, so what follows a cut in the same block goes with the save after it.

A block's field is the host's while someone types in it (`crates/app/pages-view/src/hand.rs`). It is
asked for the words others wrote and never made anew, so the caret, a half-composed letter and what
can be undone stay; the page holds the asked words at once and what is typed before the field
answers is carried over them. Each place somebody else wrote at goes in as theirs
(`TextField::take_in`), so the reader's undo takes back what the reader wrote and nothing of theirs;
an app from before that is asked with one `replace`, which undo there takes back. What the view
edits for the reader (a cut line, a paste) is a `replace`, a step of the undo that field keeps. A
field the host may not have, one nobody has typed in or drawn elsewhere than before, is made anew
over the words, and so is one whose own undo is not to go on (below). A table's cells are
held as blocks are, by their own block's id, so a line put above leaves the reader's keys in their
cell. Where the block the reader types in is joined into another or drawn in another place, the
caret goes with its words.

The page goes by which words have the caret in what follows it: a pressed box gives the keys back to
them, a menu opens at them. It learns that from their field, which tells where the caret moved, and
from the keys coming to the box around the words (`Pages::came_to_words`), since a press that puts the
caret where it already stood moves nothing.

What floats at words, the bar over chosen ones, a link's chip and a menu, stands only while the
person is at them (`Focus::is_at_the_words_of`): the keys are in the words or in what floats there. The
app tells of the keys coming to a block's line and leaving it, so the bar goes as they go to a side of
the page, to the block's comments or to another pane, and is back with them. That is another fact than
whose words the caret is in, which outlives an app that lies behind another: a block that joins
another meanwhile still takes the caret along. A mark's button on the bar, and on the one over the
keyboard, stands lit while all the words chosen have its mark, which is when a press takes it off.

A block whose kind shows no words (a divider, a table) keeps none: turned into one, its words go to a
paragraph right below it, and words this view's edit lands in one go there too. What a block holds is
drawn under it whatever its kind, unless it is a toggle its reader has folded.

**Whose a toggle's fold is.** The page keeps how a toggle starts (`Toggle { open }`), and each reader
folds and unfolds it for themselves: reading a page writes nothing in it, leaves no run in its history
and moves nothing under another reader. The view keeps what a reader pressed as long as it is open,
over pages left and opened again (`Doc::unfolded`). One made here starts folded for who reads the
page and stands unfolded for its writer, who goes on writing in it. What leads to a block inside a
folded one, a link, a comment or a word that find steps to, unfolds it (`Doc::unfold_to`).

**Where a page stands when a link leads to a block of it.** One opened by that link opens with the
block's line at its top: nothing of the page was in sight before, so there is no place to keep
(`Listed::lay`). In a page shown already the list moves no further than it must to show the block,
and the caret goes to it. Under a finger the keyboard stays down, since the link was followed to read
and the keyboard would cover half of the page; no caret then tells which block was meant, so its line
stands at the top there too (`Pages::reveal_block`).

New blocks take numbers far apart (`blocks.rs`, `mint`), as `WriteMarkdown` and an agent count up from
the page's highest one and would otherwise take the next of this view's.

Each page with something unsent also lies in a record on the device
(`crates/app/pages-view/src/records.rs`, over the view crate's `Slots`) from the first letter until
nothing of it is unsent, a page of a Personal Workspace too. It lies in parts: the words not sent
yet, and the page they were written on in pieces of up to 64 blocks
(`crates/app/pages-view/src/pieces.rs`), so a letter writes those words and the one piece it moved,
whatever the page holds. The pieces stay for as long as the page is open, since a pause in typing
would otherwise write the whole page again. The next Pages pane goes on with what a closed pane or
the app's last run left there: it shows the words, merges them with the page as it is now and saves
them.

An edit the view never heard the end of is looked for before it is sent again. Its tag is its name
in the feed, but the program refuses no tag it has seen, so an edit that is not in the feed goes
again only once no block can carry the first: `KEPT_FOR_THE_FRAME_ANCHOR_WINDOW` blocks after the
first one the view hears. Where the feed no longer reaches back that far, the page itself tells
(`Sync::fate`). An edit lands whole or not at all, so one block it touched decides: at the revision
it was sent from, the edit never landed; standing as the edit left it, it landed. Where someone
changed those same blocks since, nothing tells. The words then stay on the page unsent, with the
reason, until the reader saves them.

Every other op the view sends (a page made, moved or deleted, a version, one's own place shown or
hidden) is told by its end (`Host::ended`): where the node gave no answer, the view waits until a
block is found to have carried the op or none can any more, and says which. Until then the page
being deleted or frozen shows it is on its way, also when its reader comes back to it, and **New
page** waits. A page made after its maker went elsewhere is not opened over what she reads.

A page deleted leaves the screen, and a line over the list says so with **Undo delete**, which brings
it back and opens it (`crates/app/pages-view/src/removed.rs`). The line goes by itself once there was
time to read it, and at once where its reader opens a page or puts it away: the page still waits in
**Deleted pages**, folded, after Shared and Mine and under what a search found, and only where there is
one to bring back. A page brought back from there opens when that is asked, since several may be
wanted. Where a page was open as it went, or a link opened Pages at it while it was gone, it stands
again by itself once it is back; one asked for from the list only says there that it is gone. What was
typed in a page as it went goes out once, looked for first as any edit whose end was not heard.

A page asked for is read while the one on the screen stays whole. As it opens, all that was of the
one before goes with it (`crates/app/pages-view/src/open_page.rs`): what was found, selected or
half asked for, and its reads still on their way. Its unsent words alone are kept.

A sub-page picked in a page is linked there at once and made by the edit that first saves the link:
the `CreatePage` and the `Edit` go as one `op.bulk` (`crates/app/pages-view/src/sub_page.rs`). Both are kept or neither,
a refusal is the edit's, and a link taken out before it was saved makes no page. A network that runs no bulk yet
(`view::bulk`) takes the two in turn. Where the `Edit` is refused there after the page was made, the page stands under
its parent, and the next edit links that page: its number is the view's own, so `already_exists` is the page made before.

### Pictures put in a page

A picture's place is a block of the page from the start: an `Image` with no address, named as its file
is. The page alone holds that place, so whoever moves it, writes around it or deletes it does what
they do to any block, and what went wrong with a picture leaves a place to choose another in, never a
picture that does not open. A file picked from the `/` menu, pasted, or let go over a line goes these
steps (`crates/app/pages-view/src/pictures.rs`):

1. Its first bytes say whether it is a picture the page draws. One that is not is named over the page,
   and the others go on without it. No place is set down before that, nor before a picker is
   answered, so one closed without a choice leaves nothing.
2. Its place is set down: where the caret was as it was asked for, with a line under it to go on in;
   under the line it was let go over, the writer staying where they are; or at the page's end where
   that line went meanwhile. A page left by then takes none, which is said over whatever is open.
3. Its bytes go to the network (`op.put`), the place showing the picture as the host gave it under a
   ring of how much is up.
4. Once pages holds the place, files takes the picture at `/pages/<page>/<a number of its own>/<its
   name>` (`FILES_ROOT`), and the block takes that path for its address. Where pages did not take the
   place, the picture stops there.

A place deleted, or given another kind, before step 4 ends what goes up to it. So a picture taken out
again, or one whose place pages refused, never comes to be in files, which everyone reads. Once files
is asked nothing calls that back: where the place went meanwhile the file is removed by a second
commit. A page left goes on taking its pictures: it is kept like one with an edit unanswered. One that
does not go up says why in its place, with **Choose a picture** beside it, or on whatever is open where
the page was left. The address is no act of the writer's, so it is no step of the ones below: each step
that knew the place empty is told what stands in it (`Past::filled`), and taking back and making again
never bring back an empty one.

**A page only some may open takes no picture yet**, and says so. files hands a file to whoever asks for
it and has no way yet to keep one to a page's readers, so a picture of a Personal Workspace's page
would be everyone's. The view goes by the page's own `Discussable`, which it reads again as it moves
and which the offer on an empty page goes by too: before a picker opens, once the files are seen, and
right before step 4, as the page may be kept from others while a picture goes up.
A page in another account's home takes none from anyone else, since pages would refuse its place, and
that is said before a picker opens too (`Doc::is_anothers`). What is said of the page open goes as that
page is left (`OpenPage::said`); what is said over another names what it speaks of (`Pages::note`).

Words pasted win over a picture that came with them, since a sheet or a document copies its words with
a picture of themselves. Where the text only names the files, as a file manager's does, the pictures
are what was copied (`file_reads::picked::only_names`).

### Taking back what was done

⌘Z takes back the newest thing this writer did to the page, whatever it was: letters typed, blocks
deleted or moved, a line cut or joined, a paste, a mark, a tick, a block turned into another kind.
⌘⇧Z makes it again. `crates/app/pages-view/src/doc/past.rs` keeps the steps for as long as the page
is open, up to 500 of them. Every edit a person makes goes through `Pages::edited`, and a step is
what the page showed before it and after it, so a new kind of edit is taken back with nothing more
written for it. An edit made elsewhere, by an agent or on another screen, is no step here.

A field has an undo of its own, which the host keeps and a view can neither read nor hear the key of
until nothing is left in it. So one field at a time may hold the newest steps, the ones its undo
knows: what was typed in it, and what a `replace` put in it. The page keeps the same steps beside
it. A change the field says came of its undo is matched with them by its words, and the block's
kind, which the field knows nothing of, goes with them. As a step is made anywhere else, in more
than that one block, or in that field by what its undo does not know (a mark), the field is made
anew, so its undo is empty and the key comes up to the page. It is made anew too once its words
would no longer tell a step taken back from one made again (`Past::cannot_tell`): `- ` typed, made a
bullet and taken back leaves an empty line both ways. Text and blocks go back in one order that way.
Letters typed one after another are a step for each word once the page holds them, and as many as the
host joined while the field does.

A step is taken back over what others wrote since, by the rules their edits are taken in with
(`replay.rs`), but for one: a block they took out stays out, with whatever was done in it, where
letters being typed in it would put it back (`Missing`). Their words stand, and a step that would
change nothing any more is passed over. A cell's column is its place in its row and has no id, so
what gives a table a row back, or gives or takes a column, goes back only while the table has the
columns it had then, and for a column its rows and the words in the cells that go (`doc/grid.rs`);
else that step is passed over too, since its words would stand under another column. A block that
comes back has the id it had, so its comments and the links to it go on. The blocks that came back
are chosen and brought in view; otherwise the caret goes to the words that changed. What floats over
the page with a field of its own, a link's address or a comment, keeps these keys to itself
(`consumes_keys`). A soft keyboard has no ⌘Z, so under a finger the bar over it has an Undo.

## What a tick does

The pages view sends a to-do that is ticked to the end of its run (the to-dos of one depth that
follow one another, with what is under them), and what is under it goes along; one that is no longer
done goes back above the row it stood before while that is open, else above the first finished one
(`crates/app/pages-view/src/todos.rs`). It sends that `Move` beside the `SetChecked`, so everyone
reads one order. pages itself moves nothing: a `SetChecked` alone leaves its block where it is. The
reader who finished it feels it (`Haptic::Done`), and one they take back touches as any box does; a
tick someone else made is seen and not felt.

A box, like the fold of a toggle or of an embed, takes the keyboard as a mouse presses it. Whoever was
writing in the page as that press began goes on in the same words once it is done, the page staying where it
is; one who came to the box by Tab stays on it, so Space takes the tick back
(`crates/app/pages-view/src/focus.rs`).

The app slides what moves within one line of a list, never the lines themselves, so the view turns a
move of lines into one within each of them (`crates/app/pages-view/src/slides.rs`):

1. The lines stay in their old order while the app tells where the ones at the ends of the move
   stand. It tells the paper's place last, so a line it has not told by then is out of view.
2. They are laid in their new order, each set back to where it stood.
3. They are let go: each belongs where it is laid, and slides there. The app starts a slide in the
   drawing after the one it saw the move in, so the motion stays on for those two and no longer, or
   a pane pulled narrower would play it.

Only the lines in view and as many below them are drawn for a slide, however long the run is. A line
whose new place is out of view leaves over the paper, as a copy whose box still unticks it. One that
goes to or from above the view changes places at once. A scroll, or lines that move for anything
else, ends the slide with every line where it belongs.

## Code blocks that draw

A `Code` block whose language is `mermaid` or `json-render` is stored as its source, as any
code is, and the program judges none of it. The view draws it as the picture it writes
(`crates/sdk/fence-view`), with a switch to the source. The source stands while the caret is in it,
and where it does not read, with the reason under it. The ops a reader settled on a screen stay on
their device as marks, never their words, under `reader/<account>/fences-settled/marks`.

## What its view reads again

The pages view (`crates/app/pages-view`) reads its side a level at a time, and only while the side
shows. A place's top is its pages by number and title (`Titles`), the newest first, a hundred at a
time, less those the hierarchy program's `Where` puts under a page; the level under an unfolded page
is that program's `Level`, titled by `LinkPreviews`, and `Holds` says which pages unfold. "Show more
pages" reads the rest of a level. A page opened by its link is unfolded to by the pages `Trails`
names above it. A page let go elsewhere in the side is filed there with that program's `FileKept`,
or taken to the top with `UnfileKept`, so a drop never shows a page of a Personal Workspace to
others: it goes back with the reason, or to the top of that workspace. It stands where it was let go
until the levels it left and joined are read again: under a page that is the place it was given, and
at the top, which nobody orders by hand, the place its making gives it. An edit to a page's blocks
leaves those answers as they were, to the byte, so nothing is sent or drawn for an edit of another
page. On a network with no hierarchy every page is listed at the top. After the places come the pages
the reader may bring back (`Removed`), twenty at a time. What was on the screen as a
page was asked for, the side or another page, stays there until that page is read; one opened by its
address with nothing on the screen yet stands as shapes of a title and its lines, under its title
where that is known.
The sidebar notifier reads the first pages of a place, as many as the widest list open shows, and
the title of each page asked for; one the reader does not have, deleted or kept by another, it tells
ended (`notify.endings`), so it leaves the sidebar. A `[[` menu lists the newest pages of the
places, then the ones `Search` finds by title, and an `@` menu the people identity finds by name;
every other name drawn is asked of identity for the accounts drawn alone. Of the open page the view
keeps its row (`Page`), which says that it moved, that it was deleted or that this account may no
longer read it; its pictures, each on its file, so one replaced is drawn anew; the comment counts of
its blocks (conversations `Parts`), whether anyone commented on the page itself (`Started`, since
`Parts` lists no page's own conversation) and who works for each block (harness `MarksInParts`).
While an agent's mark at a block runs a tool of the kind that looks, a soft light passes over the
block: it says that the block is read, never which line. Each stands on the node, which answers
again as a block moves the answer, wherever the answering program keeps it: the view names no table.
A block's commenters, the first page of conversations' `Writers`, are read as the block nears the
screen, and again when that block's comments move.

The History side reads the page's runs by their heads (`RunHeads`), the blocks of the run opened as
far as it is scrolled (`RunBlocks`) and, while a version is compared with, who changed each block
since (`ChangedSince`). A block of a run is one text, so it wraps in a narrow side: what was cut and
what was written in it, or what kind of block it is where it never held a word. A line whose block is
still in the page leads to it, as a link to the block does; on a phone the sheet goes first, since it
lies over the page. A version opened is
the document it was (`crates/app/pages-view/src/frozen.rs`): its blocks become the `markdown`
crate's, a toggle standing unfolded as a list item with what it holds under it, an embed as a link
that says where it leads. It takes the list's place once it is read, its button busy until then; one
refused says why under its line in the list, until View is pressed again, which asks again, or
another version is viewed. A version compared with says under its line how many
blocks changed since, since the marks on the page may be under the phone's sheet, in a folded toggle or
none at all. `ChangedSince` leaves out blocks that are gone, so `Nothing has changed since v1` is said
only where no run wrote after the version. A version asked for is frozen as soon as the list has it,
which may be before its op's own end is told.

A line of the page is drawn again only when what it is drawn from moved, so a letter, a scroll or
an edit that arrives costs what is on screen and never what the page holds.
`crates/app/pages-view/src/ui/reads.rs` names all a line is drawn from. What a line newly reads of
the view is named there too: a debug build draws each line that stands once more and fails where it
would now read otherwise.
