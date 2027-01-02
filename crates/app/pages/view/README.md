# pages-view

The Pages screen: the list of pages, the page that is open, and its sides, Discussion and History. What a page is, and who may change what of it, is the pages program's (`crates/app/pages/README.md`); this says how its view shows it and what it keeps meanwhile. A route names a page, or a place on it, as pages' own links do (`edit::target_of`), and a link of conversations' to a comment as conversations marks it (`page::target_of_route`). A route that names no page leaves what is open as it is, which is the list where nothing was, and is said over it.

## In the reader's language

The view speaks its reader's language (`crates/sdk/view/README.md`, "The language a view speaks").
The `/` menu finds a block by its name in either language, so what a hand learned in one goes on working in the other.
Two texts are one in every language, since others read them: the words a link to a page with no title stands in
(`pages_contract::called`), whichever menu put it there, and what the notifier says, which is never told a language. What the view asks an agent to write goes
out as the reader's own comment, in their language (`offer.rs`).

## Keys and a screen reader

The view (`crates/app/pages/view`) is written, read and arranged without a pointer.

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
- **What is written while a menu is open** searches it only after the sign that opened it
  (`Menu::search`). The phone's + and Turn into open theirs by a press, with no sign, so its kinds are
  pressed, or picked by the arrows and Enter, and the first letter typed there, or what is pasted, is the
  line's own: it stays and closes the menu. A `/` typed there opens the one that searches. A search that
  finds nothing keeps its menu, so one Backspace takes a slip back. The menu goes once its sign is gone or
  a space follows the sign, as in `3 / 4`.
- **An embed whose program offers the reader something to do** (`link_actions`, asked by `crates/lib/screens/link-offers`) stands
  as that thing itself, with no card around it (`in_place.rs`): the switch a tutorial links, a request that waits for a
  yes. Every other embed is a folded card, whoever put it there. Each link is asked once while the page shows it, so what
  the reader pressed doesn't fold under them as its program offers nothing more. A reader without an account is offered
  nothing, and where the page itself stands in a card nothing is asked.
- **A link in editable words** offers its destination and a copy button when the caret is inside it.
  `Pages::link_at_caret` reads the current words and selection of the focused field, including a cell
  on any line of a table. Its chip stands at that field and a Command or Control click there opens
  the link directly. Only a block with a mark the writer can change offers change and remove.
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
- **Five things on a page go by the pane's width**, and each is sent for its own lines alone. The
  faces of who wrote, changed and commented on a block stand only where the margins have room for them
  (`margins_hold_faces`): in a narrower lane they would go on to a next line and make their block
  taller. What an agent alone on a block does is said beside its face only where the margin has room for
  the words (`margin_holds_what_an_agent_does`). On a finger's screen the count of the comments on a
  whole table stands over it where the margins hold no faces (`counts_over`), and the lines of the table
  then keep another room beside them, so every line of a commented block is sent. The others are a bubble
  of what was just said, for where it stands, and a table wider than the page, for how far it can slide.
  The paper asks the last once for all tables (`Marks::slid`), with the room the app keeps beside the
  page for its scroll bar taken away (`of_the_page`).
- **The box of a whole table's comments** stands under its last line (`Row::foot`), so its rows stay
  together, and opening it turns the page to that line. On a phone the count of those comments stands
  on a line of its own over the table, at its end: beside the table it would take a column's room.
- **A table wider than the page** slides to the column the keys come to or that is written in
  (`columns.rs`), and with large letters most tables are. A cell under a hand stays where it is.

A block kind added to `Kind` is given its words in `words::kind`, which its row, its field and what is
told of it read.

## A page nobody has written in

A page just made has an empty title and opens with the keyboard in it, so whatever is typed there is
the title. `Untitled` is the hint of the empty field and what such a page is called wherever it is
named: its pane, the lists, the pages `[[` offers and the link it writes, a frozen version of it, its
conversation, a notice. The contract's `called` says so for every one of them, and a title of nothing
but spaces is no title. A page somebody titled `Untitled` keeps that word as its title. Enter in a
title goes on under it. The bar that turns and marks chosen words stands over a block's words and
never over the title's: a title is the one block that takes no other kind.

While a page holds nothing but its title and empty lines and nobody commented on it or on a block of
it, the view offers under them to have an agent write it (`crates/app/pages/view/src/offer.rs`): the
first agent the `agents` trait's `Askable` lists for the reader, by face and name, then a few jobs and the
reader's own words. A job goes out as the reader's own comment on the page (the `messaging`
trait's `Post`) that names the agent, and Discussion opens on it. That comment is what ends the offer,
for every reader, once the page hears it: pages keeps nothing of the offer, and the view holds the
job only until then, so a page says one job at a time. The agent goes on from there as from any
comment, and whatever more is wanted is said in the comments. Own words open Discussion with the
keyboard in its composer and a line that says to name the agent, since a comment that names nobody
calls no agent to a page none has spoken on.

The offer asks pages' own `Discussable` and stands only where anyone may read and post: an agent
writes on nobody's `Home` page and reads no page kept in a personal folder. Where no agent answers
the reader there is no offer. So the app's New and the phone's + make a `Shared` page, which people
and agents write together, and a `Home` page is made with the + beside Mine.

## The talk about the page as a whole

What people write about a page and not about one block of it stands in Discussion, and one line under
the title says that it is there (`src/talk_line.rs`, `src/ui/talk_line.rs`): the faces of who wrote
last, how many messages and the newest cut to one line. A press opens Discussion. Where nobody has
written, the line asks for a word instead and opens Discussion with the keyboard in its composer,
raised under a finger too, since that press is one to write (`Given::write`). The button of Discussion
says the same number, so it is seen wherever the page is scrolled to. The number is of messages alone:
Discussion also tells of every edit, and those would make it say nothing.

All of it is one question, the `messaging` trait's `Gist`. It counts up to a hundred, so past that the
page says `99+`. Somebody the reader blocks is counted and neither shown nor quoted, as with the
comments on a block.

The room of the line is kept under every title, so the text below stays where it is as the answer comes
and as the first word is written on a new page. It stays empty where a word is not asked for: while the
page is blank, since there the offer of an agent stands, and on a page kept from others, where nobody
would answer. Whoever cannot write is shown no line. A comment on the title would be one on the whole
page, so the title's lane offers none.

## A call at the page

People who have a page open call each other from it (`src/calls.rs`, `call-view`): the headphones among the page's
buttons start a call at the page, on a phone the first row of the menu its title opens, and while one is on, a line
under the title says who is in it and joins them. It stands at the same address as Discussion, so whoever may post on
the page may start one. A card shows none of it.

## Where nobody can write

Where no key opens on this device at all (`Pages::only_reads`, from the host's `WatchKey`) the page is
drawn as every reader sees it, but its words stand as a text and in no field (`words_to_read`, for a
block's and a cell's alike). Its links open as they are pressed, a find marks what it matched, words
are chosen and copied, and a list folds. With no field there is no caret, so nothing the page offers
at one stands there: a mark, a menu, a row more. The keys and the drop on the paper that change the
page ask the same of `only_reads`. A version of the page and a card draw through `history::to_read`,
which has sizes of its own and shortens an address to its label; here a find's places count in the
words as they were written. A page read in another language is drawn so too (`Pages::only_shows`), where keys
do open and the original is a press away.

## On which days it stands

Where the network keeps a calendar, a page says under its title by when it is due, which meetings are about
it and what comes after it, and each opens its day; the page's menu puts it on one. The calendar keeps all of
that and the page nothing: it is asked and drawn by `crates/lib/screens/days-view`, as on a task. While the page
has days, the same stream of heads that settles an edit in doubt tells the view which dates have passed.

## Shown outside

A page that everyone here reads can be shown to somebody with no account by a link (the pages program's
guide says how it reads there). `src/outside.rs` names the page to `shareable-view`, which draws the
sheet its button opens and, while a link opens the page, a line under its title that says so to everyone who has it open. The
link `<page>/public-link` opens the page with that sheet over it (`Target::Outside`). A
page conversations' `Access` keeps to some readers, a version, a card and a page that was removed name
none, so they offer no link. A page with nothing sealed on it has no shared settings, so the view opens
them, for the passwords of the reader's own links, when the sheet first opens.

## Read in another language

The globe opens the languages a page can be read in. Pages keeps the words (its guide, "Read a page in
another language"); which language a page is read in stands in the view, for each page of this tab
(`Pages::languages`), and a link that ends in `/in/<language>` sets it.

**The original stays the page.** `Pages::doc` is the page as it was written, and whatever writes, counts
comments, reads history or takes back goes on with it. The page in a language is a second `Doc`
(`languages.rs`, `Paper`), laid from the same tree with the words of `Translated` in place of each block's
own, and `Pages::on_paper` is the one that is drawn, found in, copied from and walked by keys. So only the
lines whose words came are drawn again. A block that was not put into the language yet, or whose words changed
since, keeps its own words, and once the page has been whole in the language such a block has the mark a changed
one has beside a version. Nothing is written there (`Pages::only_shows`), since words typed in a second language
would make a second original.

**Only a press asks.** Picking a language sends `AskTranslation` where the page is not whole in it, and so does
the line's own button. Opening a link asks nobody, since whoever sends a link around would spend the plan of
somebody's agent. Words changed while the page is read in a language wait for a press too, or each half-typed
sentence would be put into it.

**The line under the title says how it stands**, and every sentence of it is one `Stands`. That is worked out from
the two who know: pages has who was asked and what is left (`Translations`), and the `agents` trait's `At`, asked
by the same link, whether that agent is at it, waits, or stopped. To the one who asked just now an agent at
rest is one that has not begun, until it was seen at work.

**Adding a language** is a line in `languages.tsv`, which has its tag, what it is called by those who speak it and
the other locales whose readers read it, and its name in the sentence `language_names` of each pack. No code names
one. The list has the languages the page is kept in first, then the reader's own, then the others.

## In a link's card

The card's own line says the page's title and a press on it opens the page, so in one (`view::Given::inline`)
pages-view draws the page's words to read and nothing of the screen around them (`card.rs`). They are drawn as
a version's are (`frozen::lines`, `ui::history::to_read`) and never with the editor, so nothing is written, ticked
or commented there and no menu opens. A picture is drawn as on the page, and an embed is its link. The list is
as tall as its lines up to what the card gives it (`ListSizingBehavior::Infer`) and scrolls past that. What it
shows last fades into the card's ground, so a card that ends between two lines, or two rows of a table, still
shows that more comes; the last line has room of its own under the fade, so none is covered at the end. An edit
that lands changes its lines alone and leaves the reader where they were (`Rows`). The link of a block opens at the
line that holds it. The link of a comment (`Target::Message`) shows that comment alone, as conversations draws
it, and the link of a version or an edit the page's history with no Freeze and no bar over it. Whatever is
pressed, a link to this same page too, opens in the app, for nothing leads back in a card. Until the host has
said what frames the view (`Pages::framing_heard`) it draws nothing, and neither until the page and all that is
drawn of it are read (`Pages::settle_opening`), so the card opens once and never shows the list of pages; a page
that is refused or gone says so at once.

## Opening a comment

A conversation link that names a message leads to where that message was said, one a notification
opens and the quotation in Discussion included. A message of the page's own conversation opens Discussion at it. A comment on a block
brings the page to the block, out of the folds around it, and opens the box there at that comment; on
a touch screen the sheet that lies over the page goes, as it does for any link to a block.
A link to a block's comments alone opens the box there too, at no comment.

Only where the block is gone does Discussion tell of the comment: the view asks whichever program
keeps the conversations for the activity in the page's conversation that links it, among the messages
around the comment's number there (the `messaging` trait's `Messages`). A page and its parts share a
sequence space and the notice is told in the comment's own act, so it stands right after it, but the
two are distinct messages, and Discussion opens at the activity's. A block the page does not hold is
not taken for gone by that: the page may not have heard of it yet, so the view asks pages whether it
stands (`PartLabel`) and, where it does, looks again as the page hears on (`settle_jump`). It looks
again too where the block goes before its box stands at the comment.

The link of the box, or of Discussion, names the message until the conversation tells that it stands
there (`LANDED`), and the conversation's address alone from then on. So the same link pressed again
leads there again, and a box that is closed and opened by hand opens as any other does. Back to a
visit a comment's link began puts the box and Discussion back as they were left and leads to no
comment: a return names the page alone (`return_to`).

A comment box the reader opens at its block (the lane's control, the toolbar or the shortcut)
asks its conversation for the keyboard (`conversation::frame::Given { compose }`), so the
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

A box that opens stands in sight (`crates/app/pages/view/src/sight.rs`). The app tells the page where
its paper is and where the block's line and its box are, and the page moves by what the paper
hides of the box's foot, where the composer is, as the box opens, as it grows with what it holds,
and as the paper gets shorter over a keyboard. The app tells places in the drawing itself and where
the list stands only after it, so the page moves by places told while the list stood still, and asks
for them once more when it was turned to the block first. A box the reader scrolls out of sight is
left there, and one a return to a visit opens again leaves the page where the reader stood.

## What just happened to a page

What others do to an open page shows once where it happens and rests (`crates/app/pages/view/src/fresh.rs`,
`ui/fresh.rs`). Another account's edit, heard on the page's feed, lights its line under the editor's
name and clears; a to-do it ticks is struck and slides instead (below, "What a tick does"), and an
item numbered again as its list counts on is no line written in. A comment
newer than those the page opened on (the `messaging` trait's `Heads`) rises by its block's comment mark: the
face and name of who said it and how it opens, which is its paragraphs up to the first list, code or
table, cut between words, without the reader's own name where it begins by calling them. It stands
over the lines above the mark, or in the margin where the margin holds it, for as long as its words
take to read, and folds into the mark; a press opens the comments to be read. A ring beside the
title shows how many of the page's to-dos are done and sweeps on as one is turned, the reader's own
too; a page with no to-do has none. Only a line in view is told, and one that leaves view is
forgotten, so scrolling back plays nothing again. The reader's own edits and comments are not told,
and neither is a comment on a block whose comments are open.

## What its view keeps until it is answered

The view holds what is typed by account and page (`crates/app/pages/view/src/unsent.rs`), whether the page is open or was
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
rules (`crates/app/pages/view/src/replay.rs`). Every change heard is taken in that one way, whatever
the reader was doing: their words are carried to where the ones around them went, into the block
theirs was joined to or cut into. A block someone removes while the reader has unsent words in it, or
has put a block under it, stays on their page whole and goes back with the next save. A block the
reader removed stays when someone has written in it since.

The page's row tells the view once that the page moved. Where no node answered as the view then read
on, the connection having gone just then, nothing is decided and nothing is said here: the app says
that the network is away. The view reads the page again as soon as a node may answer
(`Pages::ask_once_answered`, over the view crate's `AskAgain`), whole where it was to be read whole. So
what someone wrote meanwhile comes without a further change of the page, and what is typed behind an
edit whose end no node told goes by itself once one does.

What is sent is the difference between the page shown and the page heard (`sync.rs`), and in a text
only the places that differ (`splices.rs`), so words the reader left alone are in no edit. A cut and a
join can't be told from a difference: each is kept as the key that made it is pressed, with what was
typed before it, until it lands, and over a restart. An edit can name a place only in words the page
has had, so what follows a cut in the same block goes with the save after it.

A block's field is the host's while someone types in it (`crates/app/pages/view/src/hand.rs`). It is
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
caret where it already stood moves nothing. A field tells what the view put in it too
(`ChangedBy::View`), such as the words someone else wrote in it. That moves nobody: the line in hand,
the blocks chosen, an open menu and the column a table shows stay as they are (`Pages::changed`).

What floats at words, the bar over chosen ones, a link's chip and a menu, stands only while the
person is at them (`Focus::is_at_the_words_of`): the keys are in the words or in what floats there. The
app tells of the keys coming to a block's line and leaving it, so the bar goes as they go to a side of
the page, to the block's comments or to another pane, and is back with them. That is another fact than
whose words the caret is in, which outlives an app that lies behind another: a block that joins
another meanwhile still takes the caret along. A mark's button on the bar, and on the one over the
keyboard, stands lit while all the words chosen have its mark, which is when a press takes it off.
A press on the bar over the keyboard that marks the words, or makes their line a list or a to-do,
leaves the caret in them, so the keyboard stays up and one writes on.

A block whose kind shows no words (a divider, a table) keeps none: turned into one, its words go to a
paragraph right below it, and words this view's edit lands in one go there too. What a block holds is
drawn under it whatever its kind, unless it is a toggle its reader has folded.

**Whose a toggle's fold is.** The page keeps how a toggle starts (`Toggle { open }`), and each reader
folds and unfolds it for themselves: reading a page writes nothing in it, leaves no run in its history
and moves nothing under another reader. The view keeps what a reader pressed as long as it is open,
over pages left and opened again (`Doc::unfolded`). One made here starts folded for who reads the
page and stands unfolded for its writer, who goes on writing in it. What leads to a block inside a
folded one, a link, a comment or a word that find steps to, unfolds it (`Doc::unfold_to`).

**Where a link in a page opens.** On a computer, pressing a link to another page in the text or
opening a page listed in a block asks the app for `Beside` (`Pages::follow`). The original page
keeps its scroll position. A desktop that matches `Beside` by item brings up the tab showing that
page or opens a new one. Earlier desktops always open a new pane. A link within the same page
takes the reader there in the same pane.
On a phone the next page replaces this one, and Back returns to the line the reader left. Only links
on the same network can open in place: the app handles links to other networks.

**Where a page stands when a link leads to a block of it.** One opened by that link opens with the
block's line at its top: nothing of the page was in sight before, so there is no place to keep
(`Listed::lay`). In a page shown already the list moves no further than it must to show the block,
and the caret goes to it. Under a finger the keyboard stays down, since the link was followed to read
and the keyboard would cover half of the page; no caret then tells which block was meant, so its line
stands at the top there too (`Pages::reveal_block`).

New blocks take numbers far apart (`blocks.rs`, `mint`), as `WriteMarkdown` and an agent count up from
the page's highest one and would otherwise take the next of this view's.

Each page with something unsent also lies in a record on the device
(`crates/app/pages/view/src/records.rs`, over the view crate's `Slots`) from the first letter until
nothing of it is unsent, a page of a personal folder too. It lies in parts: the words not sent
yet, and the page they were written on in pieces of up to 64 blocks
(`crates/app/pages/view/src/pieces.rs`), so a letter writes those words and the one piece it moved,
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
hidden) is told by its end (`Host::ended`): where the node gave no answer, the view waits until a block
is found to have carried the op or none can any more, and says which. Until then the page being deleted
or frozen shows it is on its way, also when its reader comes back to it, and **New page** waits. A page
made after its maker went elsewhere is not opened over what she reads. A pane the app opened to make a
page (`WatchCreateAsks`) stands at that page from the ask on, blank until it is read
(`Pages::was_opened_to_make_a_page`): Back leads to the list from there as from any page, and so does a
page that was not made, under the reason.

A page deleted leaves the screen, and a line over the list says so with **Undo delete**, which brings
it back and opens it (`crates/app/pages/view/src/removed.rs`). The line goes by itself once there was
time to read it, and at once where its reader opens a page or puts it away: the page still waits in
**Deleted pages**, folded, after Shared and Mine and under what a search found, and only where there is
one to bring back. A page brought back from there opens when that is asked, since several may be
wanted. Where a page was open as it went, or a link opened Pages at it while it was gone, it stands
again by itself once it is back; one asked for from the list only says there that it is gone. What was
typed in a page as it went goes out once, looked for first as any edit whose end was not heard.

A page asked for is read while the one on the screen stays whole. As it opens, all that was of the
one before goes with it (`crates/app/pages/view/src/open_page.rs`): what was found, selected or
half asked for, and its reads still on their way. Its unsent words alone are kept.

A sub-page picked in a page is linked there at once and made by the edit that first saves the link:
the `CreatePage` and the `Edit` go as one `op.bulk` (`crates/app/pages/view/src/sub_page.rs`). Both are kept or neither,
a refusal is the edit's, and a link taken out before it was saved makes no page. A network that runs no bulk yet
(`view::bulk`) takes the two in turn. Where the `Edit` is refused there after the page was made, the page stands under
its parent, and the next edit links that page: its number is the view's own, so `already_exists` is the page made before.

### Pictures put in a page

A picture's place is a block of the page from the start: an `Image` with no address, named as its file
is. The page alone holds that place, so whoever moves it, writes around it or deletes it does what
they do to any block, and what went wrong with a picture leaves a place to choose another in, never a
picture that does not open. A file picked from the `/` menu, pasted, or let go over a line goes these
steps (`crates/app/pages/view/src/pictures.rs`):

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

A picture that moves has a line hanging from its lower edge that says how far it is and is dragged to take it
elsewhere (`design::play_line`). How far it is is kept with the picture as read (`open_page::Picture`), once for
every block that shows it, and whether it stands is the app's to say. A line of the page is drawn again as that look
changes and never for each second.

**A page only some may open takes no picture yet**, and says so. files hands a file to whoever asks for
it and has no way yet to keep one to a page's readers, so a picture of a personal folder's page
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
⌘⇧Z makes it again. `crates/app/pages/view/src/doc/past.rs` keeps the steps for as long as the page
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
(`crates/app/pages/view/src/todos.rs`). It sends that `Move` beside the `SetChecked`, so everyone
reads one order. pages itself moves nothing: a `SetChecked` alone leaves its block where it is. The
reader who finished it feels it (`Haptic::Done`), and one they take back touches as any box does; a
tick someone else made is seen and not felt.

A box, like the fold of a toggle or of an embed, takes the keyboard as a mouse presses it. Whoever was
writing in the page as that press began goes on in the same words once it is done, the page staying where it
is; one who came to the box by Tab stays on it, so Space takes the tick back
(`crates/app/pages/view/src/focus.rs`).

The app slides what moves within one line of a list, never the lines themselves, so the view turns a
move of lines into one within each of them (`crates/app/pages/view/src/slides.rs`):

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
(`crates/lib/screens/fence-view`), with a switch to the source. The source stands while the caret is in it,
and where it does not read, with the reason under it. The ops a reader settled on a screen stay on
their device as marks, never their words, under `reader/<account>/fences-settled/marks`.

## What its view reads again

The pages view (`crates/app/pages/view`) reads its side a level at a time, and only while the side
shows. A place's top is its pages by number and title (`Titles`), the newest first, a hundred at a
time, less those the `hierarchy` trait's `Located` puts under a page. A place says who may edit, so
the first list, Workspace, holds the pages of the reader's personal folder among those everybody
reads; the trait's `Kept` tells them apart, and each has a lock, in a search too. The level under an
unfolded page lists every entry `Beneath` returns, in workspace order, and its first row for each page
says which of them unfold. Pages get their titles from `LinkPreviews`; other entries are links, named by
their own program through `view::labels` and opened in their own app. Only pages can be carried. “Show
more pages” at the top and “Show more” below a page read the rest of that level. A page opened by its link is unfolded to by the pages `Located`
names above it. A page let go elsewhere in the side is filed there, or taken to the top, with the
trait's `File`, which refuses what would show others something one account keeps, so a drop never shows a page of a personal folder to
others: it goes back with the reason, or to the top of that workspace. It stands where it was let go
until the levels it left and joined are read again: under a page that is the place it was given, and
at the top, which nobody orders by hand, the place its making gives it. An edit to a page's blocks
leaves those answers as they were, to the byte, so nothing is sent or drawn for an edit of another
page. On a network with no hierarchy every page is listed at the top. After the places come the pages
the reader may bring back (`Removed`), twenty at a time. What was on the screen as a
page was asked for, the side or another page, stays there until that page is read; one opened by its
address with nothing on the screen yet stands as shapes of a title and its lines, under its title
where that is known.
The sidebar asks pages itself what it lists and what a page is called (`LinksListed` and `LinkThings`,
`crates/app/pages/README.md`). For one from before that, the notifier reads the first pages of a place,
as many as the widest list open shows, and the title of each page asked for; one the reader does not
have, deleted or kept by another, it tells ended (`notify.endings`), so it leaves that sidebar. A `[[` menu lists the newest pages of the
places, then the ones `Search` finds by title, and an `@` menu the people identity finds by name;
every other name drawn is asked of identity for the accounts drawn alone. Of the open page the view
keeps its row (`Page`), which says that it moved, that it was deleted or that this account may no
longer read it; its pictures, each on its file, so one replaced is drawn anew; the comment counts of
its blocks (the `messaging` trait's `Heads`), what is said of the page as a whole (its `Gist`) and who
works for each block (the `agents` trait's `At`).
While an agent's mark at a block runs a tool of the kind that looks, a soft light passes over the
block: it says that the block is read, never which line. The languages a page is kept in are asked for only while
their list is open or the page is read in one, since that answer counts the page again at every edit. Each stands on the node, which answers
again as a block moves the answer, wherever the answering program keeps it: the view names no table.
A block's commenters, the first page of the `messaging` trait's `Speakers`, are read as the block nears the
screen, and again when that block's comments move.

The History side reads the page's runs by their heads (`RunHeads`), the blocks of the run opened as
far as it is scrolled (`RunBlocks`) and, while a version is compared with, who changed each block
since (`ChangedSince`). A block of a run is one text, so it wraps in a narrow side: what was cut and
what was written in it, or what kind of block it is where it never held a word. A line whose block is
still in the page leads to it, as a link to the block does; on a phone the sheet goes first, since it
lies over the page. A version opened is
the document it was (`crates/app/pages/view/src/frozen.rs`): its blocks become the `markdown`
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
`crates/app/pages/view/src/ui/reads.rs` names all a line is drawn from. What a line newly reads of
the view is named there too: a debug build draws each line that stands once more and fails where it
would now read otherwise.
