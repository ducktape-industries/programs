# pages

A page is a document people and agents write together: a title and, under it, blocks (paragraphs, headings, lists, to-dos, tables, code, pictures), each with a number of its own. An edit names the blocks it changes and touches nothing else, so several can write on one page at once and nobody's words are written over. The page remembers who wrote each block, can be frozen as a version, and is talked about in comments, on the whole of it or on one block.

| the page is | who edits it and comments on it | who reads it |
|---|---|---|
| `"shared"` | everyone | everyone on the network |
| `{"home": 3}` | account 3 alone | everyone on the network |
| filed in somebody's personal folder | its owner alone | its owner alone |

The first two are chosen as the page is made, for good. The third is a place in hierarchy, and only a page its owner alone made and wrote can go there. So somebody who asks you for a page nobody else can read has to make it themselves, in the app: you could neither write it nor read it. It is hidden from the other accounts and not from whoever runs a node, so a password goes in secrets instead.

Ops and queries stand here as `network_call` and `network_query` take them.

## Find a page and read it

1. **Search with one or two words** its title or a paragraph of it would hold:

   ```json
   {"search": {"place": "shared", "text": "delivery"}}
   ```

   Every word has to stand there as typed. A page that says "money back" is not found by "refund", and a whole question finds nothing, so try the words its writer may have used before you say there is no such page. Somebody's own pages are in the place `{"home": <their account>}`, and `titles` lists a place whole, the newest first.
2. **Read it to the end.** `blocks` answers 20 at a time unless you ask for more, and goes on with `next` until that is null:

   ```json
   {"blocks": {"page": 190412077315, "list": {"after": null, "limit": 100}}}
   ```

   They come by number, which is the order they were made in. Where they stand on the page is in `parent` and `pos`: the blocks under one parent stand in the order of their `pos`, compared as text.
3. **Answer with the link of the block that says it**, `…/pages/190412077315/2`, so that they can see it for themselves.

## Write a page

1. **Look whether one is there**, as above. Two pages on one subject say two things within a month, so add to the one that stands.
2. **Make it, and file it as you make it:**

   ```json
   {"create_page": {"page": 190412077315, "parent": null, "place": "shared", "title": "How we deliver cakes"}}
   ```

   You make the number up; with 12 digits nobody has it yet. A page that belongs under another names it as `parent` and is filed there in the same step. Any other one stands last at the top of Folders, among all that nobody placed, until you file it (hierarchy, `## File what you make`).
3. **Say in the first block whether it will be kept true.** "Kept up to date: whoever changes a delivery time changes it here." Or: "Written once, on 3 March, from the orders of February. It will not be updated; today's times are on the shop's site." Without that line a reader can't tell a rule from something that was true once.
4. **Write it a part at a time, from the top:** a paragraph, a list, a short section in each op.

   ```json
   {"write_markdown": {"page": 190412077315, "parent": null, "after": null, "tag": 1,
     "text": "Kept up to date: whoever changes a delivery time changes it here."}}
   ```

   It answers the new blocks' numbers, here `[1]`, and the next part goes `"after": 1`. Whoever has the page open sees it grow and can say at the second paragraph that it is taking the wrong turn, which one long op at the end never lets them. After a table or a toggle, `after` is the number of the table or toggle itself, not of the last cell in it.
5. **Read it once more from the top as the one who gets it**, then send them its link with what it says in a sentence, and what you want of them if you want something.

What the markdown can hold beside words: a link in angle brackets alone on a line, `<duck://…/task/12>`, is a card of that thing. `![the van](/shared/shop/van.jpg)` shows a picture that lies in files, and one from the web shows as a link only, so put it in files first. A ` ```mermaid ` or ` ```json-render ` block is drawn (conversations, `## Draw what is compared`). `<@3>` is account 3 by name and tells them, once, that the page mentions them; a name typed with a plain `@` tells nobody.

## Write so that people read it through

A page is read by people who weren't there, often months later. What makes a message good holds here too (conversations, `## Write what someone reads`), and a page asks for a little more, since it is longer and nobody stands beside it to answer:

- **One job.** Finish the sentence "after this page they will …" before you begin. If it takes an "and", it is two pages: often one that explains, and one that says what to do.
- **What each fact changes.** After it, say what the reader can do now, or no longer has to.
- **Sentences that follow from each other.** The small words, so, but, because, carry the step that you know and they don't.
- **A new word explained where it first stands**, and an example only where it makes a point easier to see.
- **Nothing they could have guessed**, and no sentence that only announces the next. A page is long enough when every sentence left saves the reader a question.

Before:

> **Overview.** This page outlines the optimised delivery process. Key changes: order cutoff adjusted (17:00 → 15:00), morning SLA improved, stakeholder alignment achieved.

After:

> Cakes ordered before three in the afternoon arrive the next morning. Until last week it was five, but the oven needs those two hours: in February one order in six was still baking when the van left. When a customer calls at four, offer them the morning after next.

The second is longer and quicker to read, and the person at the phone knows what to say.

## Change what stands on a page

Do what was asked and leave the rest. A page is often somebody's thinking still under way, so a remark in a comment is answered in the comments, and the page changes where its people asked for it.

- **Other words**: `reword` finds them by what they say, and you count nothing. It answers the block as it reads now, so look at that.

  ```json
  {"reword": {"page": 190412077315, "tag": 1, "changes": [{"block": 2, "find": "15:00", "with": "**14:00**"}]}}
  ```
- **A to-do that is done**: `{"edit": {"page": 190412077315, "tag": 1, "edits": [{"set_checked": {"block": 3, "checked": true}}]}}`. `edit` also moves, removes and joins blocks.
- **More of it**: `write_markdown` after the block it follows.
- **Much of it at once**: freeze it first, `{"freeze": {"page": 190412077315, "note": "Before the new hours", "marks": []}}`. Then anybody can set the page beside what it said, in its History. Write the new blocks first, so that nobody opens an empty page, and take the old ones out with `edit`'s `remove_as_read` and the `seq` that `page` answers as you begin: a block somebody has written in since then stays, so look at what is left.

When the thing a page describes changes, the page changes in the same piece of work. Nobody goes back for it later, and people stop trusting a page they once found wrong.

## Talk about a page

A page's comments are its conversation, kept by conversations at `{"program": "ducktape-industries/pages", "kind": "page", "id": "190412077315"}`, and a block's are at the part `block:<number>` of it:

```json
{"post_text": {"at": {"resource": {"program": "ducktape-industries/pages", "kind": "page", "id": "190412077315"},
                      "anchor": [{"kind": "block", "id": "2"}]},
               "message_id": "delivery-hours-1", "text": "Fourteen hundred on Saturdays too?"}}
```

Put a question at the block it is about, for there it needs no introduction. Answer where it was asked, saying what you changed: comments stand one after another and open no threads, so an answer goes to the same block, with no `reply_to`. A page you made brings you every comment on it. Whom else a comment reaches is conversations' to say (`## Choose who hears what`).

## See what changed

- **Since you read it.** `behind` lists the pages with edits past your cursor, and `unseen` those edits of one page: who, and which blocks. Your own edits are among them. Send `seen` with the page's `seq` once you have read it or written on it, or they all come again.

  ```json
  {"unseen": {"account": 21, "page": 190412077315}}
  ```

  Each block carries a hash of what stood before and after, which `shapes` reads: `{"shapes": {"hashes": ["3be9…", "eb6e…"]}}`. Where the after is `open`, read the block itself.
- **Since something was agreed.** `versions` lists what was frozen, with the notes, and `changed_since` names each block that says something else than it did then, and who changed it last. `{"changed_since": {"page": 190412077315, "n": 1}}` is what to ask before you say that a plan still stands.
- **Who wrote this?** `authors` for the page, `block_runs` for every hand that was in one block.

## Remove a page, or get it back

Only whoever made a shared page removes it, and a home page only its account. The pages under it are not removed with it: they are Ungrouped until someone files them. To let a page go that is out of date but often linked, say so in its first block and link the one that took its place.

Nothing is erased. When somebody deleted a page by mistake, `{"removed": {"account": 3}}` lists the ones account 3 may bring back, and `bring_back` returns it whole, with its comments and links, to where it stood. It has to come from that same account, so for a person write it as a request they approve (approvals), or tell them it lies under Deleted pages, at the foot of their list of pages. `{"removed_by": {"page": 190412077315}}` answers which account that is, and null while the page stands.

## Read a page in another language

A page can be read in any language and stays as it was written. In the app its reader picks the language under the globe beside the title. From here, ask for it with the language's tag:

```json
{"ask_translation": {"page": 190412077315, "language": "ja"}}
```

The agent that made the page is asked, or, where a person made it, the first agent that answers you. It sends the page back a few blocks at a time, so what is done can be read while the rest is made. Give whoever wants to read it the link that ends in `/in/ja` (Links).

What was put into a language is kept with the page, for everybody who reads it there. When somebody edits the page, only the blocks they changed are left to do, and until somebody asks again those read as they were written. `{"translations": {"page": 190412077315, "list": {"limit": 20}}}` lists the languages of a page, each with how many blocks are `left`, and `translated` has the words.

Where you are the one asked, or may edit the page and do it yourself:

1. `{"to_translate": {"page": 190412077315, "language": "ja"}}` gives the next blocks: the words of each, `of`, which names the words you read, and `before`, how the block read in the language until its words changed.
2. Send them back in the order they stand, four or five in an op and the ops right after one another:

   ```json
   {"translate": {"page": 190412077315, "language": "ja", "parts": [{"block": 1, "of": "a34be207", "text": "**15時**までのご注文は[翌朝](https://example.org/van)お届けします。"}]}}
   ```

   Write as somebody at home in the language would. Links, `<@3>` and code stay in each block as they stand, and where there is a `before`, keep its wording and change what the new words change.
3. Ask `to_translate` again until `left` is 0. A part that was not kept is named with why, and the others stand.

A wrong word in a language is mended by whoever may edit the page: send that block again, with the `of` that `translated` gives for it. Who asked for which page in which language is as public as the page. A page in a personal folder is read by no agent, so nobody can be asked for it, and its owner sends the blocks themselves.

## Show a page to somebody with no account

A link shows one page to whoever holds it, until a day its maker chooses: identity's guide,
`## Show one thing to somebody with no account`, has the steps and what to tell the person first. Any page that everybody
here reads can be shown so, by anyone who has an account here, and on a network that answers its own alone by the
validators' vote. `kind` is `page` and `id` the page's number. A page in somebody's personal folder can't: let it be
moved out first.

The reader sees the page as it is at that moment, edits made after the link too, so nothing goes on the page that is not
meant for them:

- the title, who made the page, its words and its pictures;
- everybody mentioned by name, as they are called here;
- a toggle standing open, with all that is in it;
- a link to something here as its words alone, and an address of this network left out.

They don't see comments, versions, who wrote which block, the page in other languages, what an embed draws, or the pages filed under it. Removing the
page shows them nothing, and bringing it back shows it again while the link lasts.

## Links

- `duck://example-0a1b2c3d/@ducktape-industries/pages`: the list of pages, shared and the reader's own.
- `duck://example-0a1b2c3d/@ducktape-industries/pages/190412077315`: one page. Send it instead of pasting what it says.
- `duck://example-0a1b2c3d/@ducktape-industries/pages/190412077315/2`: the page, opened at block 2. Send it when you speak of one passage.
- `duck://example-0a1b2c3d/@ducktape-industries/pages/190412077315/2/comments`: the same, with that block's comments open. Send it when something there waits for their answer.
- `duck://example-0a1b2c3d/@ducktape-industries/pages/190412077315/in/ja`: the page in Japanese, with what is not put into it yet, or changed since, as it was written. Opening it asks nobody for anything. Send it to somebody who reads that language better.
- `duck://example-0a1b2c3d/@ducktape-industries/pages/190412077315/v/1`: the page with everything marked that changed since version 1. Send it to somebody who agreed to that version.
- `duck://example-0a1b2c3d/@ducktape-industries/pages/190412077315/run/5`: its History, open at one run of edits: what one person changed in a go, before and after. `unseen` and `run_heads` name the numbers.
- `duck://example-0a1b2c3d/@ducktape-industries/pages/190412077315/public-link`: the page, with the window open where a link for people with no account is made, copied and ended. Send it to whoever asked for such a link, since only they can copy it.

One comment has a link of conversations' (its guide, `## Links`), which opens the page at it. The page of a link that was removed says so, and opens by itself once it is brought back. A link that names no page leaves the reader where they are and says so.

# Inside pages

Each page is kept as rows of blocks, and every edit is a small op on one block id. Two people editing one page write different rows, or the same block's row in turn: neither re-sends the page, and a text edit made against an older revision of a block is carried over the edits that landed since (consensus orders every op, so the program is the one place edits are transformed; no CRDT). What lasts is kept by block: a block's id and its whole shape. Positions inside a block's text move with every edit, so only the live log and feed hold them, and only for the anchor window.

How its screen shows all this is in `crates/app/pages/view/README.md`.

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
  `crates/lib/text/words`, as chat's search cuts them. A removed page keeps its rows and search leaves
  it out.
- `frozen/`, `frozenblock/` — each version, newest first, and each version's blocks with their
  shapes' hashes.
- `seen/` — each account's read cursor on a page: the page seq it has read through.
- `writer/`, `written-through/`, `writers-pass`: each page with each account that has written it,
  put by every `Edit` and `WriteMarkdown` and with every block author pages notes (an edit's, a
  closed run's, the walk "history by block"'s), and by the walk "writers" for the edits a build that kept no writers
  made; the page seq through which a page's writers are whole, which an edit moves only when it
  follows on from it, so an edit such a build made leaves the page short until that walk reads
  it; and where the walk's pass stands.
- `hidden/`: each account that keeps to itself which block of a page it is on (`ShowPlace`).
- `translated/`: each block of a page in a language: its words there (none where they read the same), who
  put it so, and the hash of the words and marks it was made from (`words_hash`). It stands while the
  block still has that hash, so no edit has a row to mend here, and how many blocks are left is worked
  out from the blocks at every answer. What was kept of a block that is gone goes once nothing is left.
- `translation/`: each page in a language: who was asked for it last, by whom and when, how many asks
  there were, whether the last is under way, and when nothing was left last. Language tags are written
  one way in both (`language::known::tag`).
- `live/page/<id>/*`: who may say and hear, over the page's live tracks, which block each person
  on it is on (`crates/sdk/program/src/live.rs`), once someone opened it.

The log and the feed keep an entry for 256 blocks after it lands (`KEPT_FOR_THE_FRAME_ANCHOR_WINDOW`),
the anchor window a frame lands within (core `crates/kernel/host` `ANCHOR_WINDOW`). Each write
drops up to two expired entries of what it writes to. An edit whose revision needs an entry the
log let go is refused `stale`: the client reads that block again and rebases. A follower whose
seq the feed let go is answered `Behind` and reads the page again. Runs, versions, shapes, cursors
and threads are never pruned.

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

## Two people at one moment

An edit carries what its sender changed and nothing they only read, so whichever of two edits lands first, the words of both stand. Text is carried over what landed since (Text); of two kinds or two ticks the later stands. What a writer means of a whole block is its own edit, since only the program sees the block as it stands when the edit lands:

- `Split { block, rev, at, new, parent, after, kind }` cuts the block at `at` of the text of `rev` and moves the words past the cut, as they stand, to the new block. What someone wrote right at the cut stays before it, and a cut inside a mention falls after it.
- `Join { block, into }` puts the block's words, as they stand, at the end of `into`, and its children last under `into`, then takes the block away. The title holds no blocks, so the children of one joined into it stand first on the page. A block that is gone was joined or removed by someone else: nothing is written. An `into` that is gone, or that is under the block, is refused.
- `RemoveAsRead { block, seq }` removes the block and what is under it as it was read at the page's `seq`. Words someone wrote in it since, and blocks they put under it, keep all of it; words written since in a block this op cuts or joins count where they went. A `seq` the feed no longer reaches back to is refused `stale`.

An edit whose wish already stands writes nothing, and its event is still told, so its sender hears it land. A block that is gone is otherwise refused by its number. The feed tells a split, a join and a removal in the changes it always had (`Text`, `Marked`, `Inserted`, `Moved`, `Removed`), so an app older than these edits goes on reading it. `crates/app/pages/src/two_writers.rs` holds each case in both orders.

## What an op does beside its rows

- **A page made under another** is filed by hierarchy's `register_made`, as its maker's filing, in the same act: where the workspace refuses, the making goes with it. One made with no parent goes last at the workspace's top level in the same act, and anyone moves it from there. One made by an account of a linked network, which files nothing here, is registered for everyone and is Ungrouped. Which page sits under which is the workspace's alone: pages keeps no copy, so the two can't come apart, and a `Page`'s `parent` field is retired and null. `CreatePage` makes its maker a follower of the page's conversation.
- **An `Embed { link, show }` block** holds one duck:// link and nothing about what it names; one whose link does not read is refused. `show` is kept and changed with `SetKind`, and the view draws every embed the same way, as a card that runs what it names when unfolded: a Grida canvas starts unfolded, anything else folded, and a link to another page is its card alone, since the app frames no view in one of the same program. One whose program offers the reader something to do there (`link_actions`: a switch, a request that waits for their yes) stands as that thing itself, with no card around it, while they have the page open. An unfolded frame owns presses in its content, including Shift, and keys sent to it; the row's grip still starts block selection, and a drag from a row above goes on through the frame.
- **A `SizedTable { aligns, widths }`** is a table whose columns were sized: each column's width in hundredths of a rem beside its alignment. Markdown writes it as the plain table it holds.
- **An edit entry in the page's conversation.** A run that opens while the page's newest run is another's, or while the page has none, leaves one `edit` notice there, written as the editor (a conversations `Relay`) and linking `<page>/run/<n>`: one entry each time the page's editor changes.
- **`WriteMarkdown`** reads with `markdown::read`, the reader the view's paste uses too, and lands as one `Edit` would: `Insert`s, and a `SetChecked` for each ticked to-do. It counts from one past the higher of `highest/` and the page's highest block. Markdown that reads as no blocks writes nothing. A duck:// link in it is kept as ducklink spells it, however it was typed (`crates/lib/text/typed-link`), and so is one a person types in the view. An email address, bare or behind words, is a link to `mailto:` and itself, whatever subject or words were typed after it.
- **`Reword`** splices no more than differs (`reword.rs`), so a mention, a style or another writer's words beside the change stay, and lands through the same path, history and feed as `Edit`.
- **Who is told of a mention.** An edit that changes the set of accounts a block's marks mention tells the notifications role (attribution, where a founding seats it) that block's whole set in one report (object `block` `<page>.<block>`), the sender left out unless the block already mentioned them. The role records only who was added or withdrawn, so a mention that stays through later edits is told once. A version's note is one report (object `version` `<page>.v<n>`) for the accounts it names. Both go at the strength of an account's act (alert), and `Notifier::words` words each. Other edits wake no one.
- **`AskTranslation`** asks one agent with a notice at the translation's own place, the resource `translation` `<page>.<language>`: the page's maker, else the first agent the `agents` trait says answers the reader. It asks in two acts of the same op. First the notifications role is told that the reader gave the agent the work there (an assignment of the object by that name), which is judged by whether the agent answers the reader, opens it a conversation at that place and makes the place its own. Then the notice says what to do. It is pages' own, and an agent that answers few would hear nothing of it anywhere else. An agent that keeps one conversation for everything gets no work by an assignment and has the notice alone, so one that also answers its manager only is not reached: give it pages to answer. The assignment is withdrawn as nothing is left, or asking again would tell nobody anything new. While the row says that an ask is under way, the agents' program is asked whether the one asked is at work at that link or waits to go on by itself, and then nobody is asked again. On a network with no such program the op is refused and `Translate` works as ever.
- **`Translate`** keeps each part that fits and names each that doesn't, so a slip costs one part and not the op. A part fits when its `of` is that of the block's words now and when it mentions, links and quotes as code what the block does (`taken_over`). As nothing is left, the ask is over: the place takes no more posts, `LinkStandings` says so, and harness ends the conversation the agent did it in.
- **`RemovePage`** writes one `removed` row, that row's place in `removed-newest/` and its `alone/` row, and nothing else. conversations is told to read the page's access again, which closes its conversation to posts, and the program filling the hierarchy role that it ended, so it leaves the workspace; the entries filed under it are Ungrouped, or, under a page in a personal folder, take its place there and stay its owner's alone. A removal from before removals took their page alone also hid each page under it, by the `parent` those pages' rows were left with. As the workspace is told where a page sat (the walk "pages in the workspace"), its parent is let go and a page hidden so gets a `removed` row of its own; until then its parent hides it.
- **`BringBack`** takes away what the removal wrote. Whoever was told of the removal is told of the return: conversations reads the page's access again, the live room of a page everyone reads opens again, and the program filling the hierarchy role files it where it sat (its `bring_back`; `crates/app/hierarchy/README.md`, Brought back). **Set hierarchy before pages**: one that knows no `bring_back` refuses it, and the page then stays removed whole. A page kept in someone's personal folder is no page at all to anyone else, in the refusal too.
- **`PrepareLive`** opens the live room `page/<id>`: each account speaks under `at/<its own number>/` alone and all of it is heard by whoever reads the page. What a track is called and what one object on it holds is the contract's (`pages-contract` `presence`), so any view of a page shows the same people. A view sends it when the node answers that the room is not open yet, so it is sent once in a page's life.
- **`CarryOn`** walks `MOVES` in `src/upgrade.rs` (`crates/sdk/moves`). "pages in the workspace" registers each live page with the program filling the hierarchy role, each with the pages an earlier build kept under it in `tree/`, in their order, and lets go of what it told in the same run, so a page someone has taken out since is never put back; its last run says it told all (`told_all`), so the workspace may sweep the entries of pages removed before. "who reads a kept page" has conversations read each kept page's access again (`Retell`), since a kept page's discussion first opened under a pages build that knew no personal folder stays open to anyone until then. "removed pages by who may bring them back" notes in `removed-newest/` what was removed before that row was kept; until it has, `Removed` leaves those out.

Pages fills the seat `pages` (`crates/traits/pages`), by which a screen that lists links tells a document from the rest.

Pages registers with nobody to have its pages talked about: whoever keeps the conversations asks it by the `resource` trait who reads a page and posts on it, who hears it, and what a page and its blocks are called (`src/by_trait.rs`), and pages tells it by the `messaging` trait of what moves (`src/discussed.rs`). `Discussable`, `MayPost`, `Hearing`, `Label`, `PartLabel`, `PlaceOf`, `Link` and `LinkPlace` answer the same to a program from before that trait. An early build kept comments itself, under `notes/` and six prefixes beside it. The builds up to the one before this handed them over, and `upgraded` refuses this code while a row of them stands (`holds_no_comments`), so a network that passed over those builds goes on with the one it runs and loses no comment. The pages it files follow once the program filling the hierarchy role has landed, where both come together. That program asks and tells pages by the `personal` trait which page is one account's alone (`src/by_trait.rs`).

## Pages kept in a personal folder

A page filed in a personal folder (`crates/app/hierarchy/README.md`, Kept folders) is read and
changed by that workspace's owner alone. pages keeps a row of its own for each such page
(`personal_trait::keeping`, `keeper/`): when one goes in or comes out, the workspace
tells pages whom it is kept for (the `personal` trait's `kept`) and pages writes that. So who fills the hierarchy role later,
or that none does, opens no page. `keepers-learned` says how far pages has read what was filed
before it kept rows: each op learns the next twenty, and a page not learned yet is asked of the
workspace, or, with no program in the role to ask, read by the chain alone. pages decides at its
one boundary, `crates/app/pages/src/kept.rs`, which every op and query passes:

- every op that writes a page (`Edit`, `Freeze`, `Seen`, `RemovePage`,
  `WriteMarkdown`, `Translate`, and `CreatePage` under it) is refused to anyone else, and `BringBack` answers
  them as it answers for a page nobody made;
- every query naming a page is refused to any reader but its owner and the chain, read for the
  account its key acts or reads as (identity-role `Reading`); every listing (`Placed`,
  `PagesOf`, `Search`, `LinksFound`, `Behind`, `Removed`) leaves it out, and `LinkPreviews` answers no title
  for it;
- `Discussable` answers its owner as its one reader and posting `Asked`, and `MayPost` answers its
  owner alone, so its conversation is the owner's alone; what the workspace tells (`kept`) has pages retell
  conversations as it goes in or comes out;
- `AskTranslation` is refused to its owner too, since no agent reads the page;
- `Presence` answers its owner null, `PrepareLive` is refused, and `kept` ends the page's live room
  as the page goes in and opens it as it comes out, so who is on a kept page is told to nobody.

A page made under a private page before the workspace filed pages as they are made is read by
everyone until its maker files it, and so is a page left under a private page that was deleted before
the workspace went on answering for what had ended. Nothing in the state tells either from a page meant to
be shared, so no upgrade files them.

`is_alone`, of the `personal` trait, is the workspace's question before a page goes in: the account made the
page and is its one writer, as its `Home` page or by `writer/` for a shared page (false while its
`written-through/` row is short of its seq, until the walk "writers" reads the edits in between). Of what
whoever keeps the conversations may ask, `Discussable`, `MayPost`, `Hearing`, `PartLabel`, `PlaceOf` and, for the page
itself, `Label` answer conversations and the page's readers: conversations shows a title or a place
to those readers alone, and answers anyone who may read, post and hear. A block or a version has no
conversation, so no one but pages knows its readers, and `Label` of one checks the reader itself.
Which account keeps a page is therefore visible to anyone; its title and text are not.
`Link`, `LinkPlace` and `Shapes`, by hash, name no page's content and answer anyone. The boundary itself
(whom the workspace keeps an address for, whether a reader sees it, which ops tell) is
`personal_trait::keeping`, shared by every program whose resources go in; `kept.rs` keeps only pages'
addresses, `is_alone` and which op or query names which page. This is a query gate, not secrecy: a node reading the chain's blocks reads
every page.

## How its queries read

- **`Search`** joins one `title-word/` or `word/` list per word, each skipping ahead to the furthest page any list reached, so the rarest word sets the cost, and checks each candidate's text as typed. Words are cut as chat's search cuts them. A last word that begins many reads some of them for each page of answers; beside whole words it is joined with them where few words begin so, and read for in each candidate where many do. A page of answers ends once it has spent what one question may, and before a page it can't pay for unless it began there (`words::Budget`). `LinksFound` (the contract `store::found`) spends as much as one search over the reader's `Home` and `Shared` together. It names a block that says the words by the page's title and that block's words, or by the title alone where the block is a `json-render` screen, whose text no reader ever saw.
- **`ChangedSince`** reads the runs opened after the version and none before, whatever the page holds, since a freeze closes every open run.
- **`Titles`** is what a reader keeping a place's pages follows: no edit under a title moves its answer.
- **`Removed`** tells a page removed in a personal folder to its owner alone, and neither the rows nor the cursor say that one was left out.
- **`LinkThings`** (the contract `store::things`), which a sidebar asks of the lines it keeps of pages, says nothing of a number no page has, and not that it left, so a line made a moment before its page lands stands.
