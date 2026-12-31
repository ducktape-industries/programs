# store

optional typed storage over `program`'s contexts: the `Map`/`Set`/`Item` descriptors
with `KeyCodec`, and `PageRequest`/`PageResponse`
(`PageRows` for a listing readers follow: it says no height, so it reads the same until a row moves).
`Budget` is what one page may spend in fuel, three quarters of what a network is founded to give a
question: a page whose cost its limit does not tell counts what it does on one and ends once it is spent.
`Renamed` keeps what each renamed program became, so a rename is the same work whatever number of
rows name it: a program id in a key goes through `stored` when it is written and when it is read,
one in a value is written as it is and read through `now`, and the program's `renamed` hook calls
`follow`.
`labels` is the link_previews contract every
program answers for its own duck:// paths: `LinkPreviews { paths, page }` asked, `Labels` (a page
of `(path, label)`) answered, `answer(ctx, ask, label)` the one handler, which answers a blank
label as none so a reader keeps the link's address. `standings` is the link_standings contract a program
whose links name things that get finished answers for the same paths: a `Standing` each (how far the
thing has got, `Stage`, and since when), none for a path that names nothing finishable. A thing held says by
what (`On`): an account's or several accounts' next move, words of the program's own, or a duck:// link, which
a reader names by that link's own `link_previews`, so no program words another's things. `sizes` is the
link_sizes contract a program whose links name work to do answers for the same paths: a `Size` each, what kind of work
is left in it (`Small`, `Middle`, `Large`), none for a path that names no work or whose size nobody said. Whoever
gives the work to somebody by it asks on chain (`asked`), as harness does for the model of a conversation. With feature `json`,
`query` writes a reader's ask and `page` reads its answer. `progress` is the link_progress contract a
program whose links name things that move on their way to an end answers for the same paths: a
`Progress` each (title, who does it, its line now, its stages and the one under way, how it ended),
none for a path that names nothing of the kind. It announces at the thing's address what changes that
answer, and a `ProgressAsk` lets a reader that knows no program's queries carry the question. Asked of one link
alone, the answer comes with its look (`Progress::drawn`): a drawing for each size it is shown in outside the
app, a card of a lock screen with its sign and its tail, and the widget that shows one thing. `look` draws the
usual one, which a program sends or replaces with its own, and which a device draws for a program that sends
none. `within` fits a `Progress` in a room of bytes: the drawing of its card in place of its words for a device
that draws, or else its words, of which its line gives way first, then its title, then its stages. `drawn` is
what such a look is made of, for a panel of the notifications role too. `glance` is the link_glances contract a
program with something to say of itself answers for the same paths: a `Glance` each, the few words that
stand now beside its name for whoever reads them, what they are to that reader (`GlanceMark`: it rests,
something works there, or a person's hand is wanted) and the accounts they count. The path with
nothing in it is the program itself. None says there is nothing to say. `found` is the links_found contract a
program with things to find answers for the text a reader typed: a page of `FoundLink`, each a duck://
address without the network (its own, or another program's it finds by something of its own, as the
hierarchy does what a folder holds by the folder's name), what the thing is called, the few words beside it that tell it from another
so called (the program's own words there, such as Direct message, are English whoever asks, like all a
program answers, and a finder shows them as they came), and what holds the text (`FoundBy`: its name, or its words, where `name` is what it says from
the first word found on, or the name of something put away, as an archived room is, which no list shows
and which a finder places as it sees fit; one from before that word reads it as found by its words). A finder
asks every program whose schema has the query, so a program is found in by answering it and registers
nowhere. The program gives every thing found by its name before any found by its words, and what is put away
last, only what the reader may see, and reads both from an index of its own. A word of the name that starts
so finds it, and in a script written without spaces a letter inside a word does. `next` stands while anything
is left, over an empty page too, and an index not whole yet is a refusal, since a finder says there is no
such thing only once every program answered to the end. `answer` trims the text and answers one with no word
in it with nothing; with feature `json`, `query` writes a finder's ask and `page` reads its answer. What a program keeps
no index of the words of, such as the text of files, it answers to `links_inside`, a query of its own in the same
contract, since reading contents through is no answer to each key somebody types: several texts at once, for each the
links whose contents hold it, and in `unread` what was not read (`READ_THROUGH`) with the words that say how to look
there. harness's `network_search` asks both. `things`
is the two questions of a reader that keeps lines of programs it knows none of, as a sidebar does.
link_things answers for the paths a program's own links have: a `Thing` each, the thing the link belongs to
by the path every link into it shares, what a line calls it, whether it left every list and whether the
program's own links_found finds it by that title. links_listed is what the program lists for whoever asks,
the same `Thing`s in its own order. None of a path says nothing, and so does an answer that lacks the thing's
path: the line stands, called as it was, so a program that has no such query yet loses nobody's line. Both
are asked as the account whose lines they are, and neither says its height, since both are followed. A
program asks link_things of another on chain as itself (`asked_each`). `ends` is the link_ends contract a
program that announces at its own addresses answers for the same paths: what ends a wait there
(`WaitEnd`), a settling activity still to come (`Comes`), one that came (`Came`, saying what it was) or only an
account's act (`AnAct`), and none where nothing ever does. A thing below the path that is over itself
(announced `closed`, as one check of a commit) ends a wait at the path only once the path answers `Came`:
whoever waits asks again as it settles. It is answered from the rows the program
announces from, in the change that moves what it announces, since whoever waits is woken by nothing
else. `asked` asks any program by the query's name, at the tags its live code gives it, so nobody
registers an answer and a program that says nothing reads as `Said::Unsaid`. It learns the tags from the
programs role (`ctx.schema_of`) and reads no code, so it costs a block no wait for the disk. `contents` is the
link_contents contract a program whose links name bytes answers, one path and one range of it at a time:
which blobs hold that range (`Span`), how many bytes there are in all, and the program's own `version` of
them, which is another once they change, so whoever shows, plays or saves what a link names reads any
program's by the query's name and fetches the blobs itself. None says no bytes stand there. With feature
`json`, `query` writes a reader's ask and `read` reads its answer. A read takes `&QueryCtx` (an
`&ExecCtx` serves it), a write `&ExecCtx`. A view links it and calls none of it

## Packed tables

A stored row costs a node far more than its bytes: its key and its place in the commitment are kept
beside it, in the state and in the log, some 200 bytes a row. A program that writes a short row for
every frame, call, word or request fills disks with that and little else. `Map::packed(prefix,
packs)` and `Set::packed(prefix, packs)` declare the same table with its rows kept many to a stored
row. `prefix` is what its keys and cursors begin with, as in any table, and `packs` the prefix the
packs stand under.

- Every read and write is the plain table's own, and so are its keys and cursors. `put_all` and
  `insert_all` write many rows and each pack once. `insert_some` does so until a run has written as
  many packs as it may, and answers the key the next run begins at. Rows that come in key order find a
  pack in one look, which also tells where the row after its last one goes. Only a pack that takes rows
  past the last one it holds costs up to two looks more.
- A pack holds the rows from its key up to the next pack's, compressed. It is cut in two past 2 KiB
  of plain rows, so a write rewrites little. The keys between the two parts go to the part the new
  row is in, so rows that come in order, rising or falling, leave full packs behind, whatever lies
  beside them.
- Pack a table of small rows, many of them, seldom rewritten: each write rewrites its pack. Rows that
  come a few at a time to many packs, as the words of one message do, cost a pack each, and two ops that
  write the same pack can't run side by side: conversations keeps such rows waiting and brings in many
  messages' at once (its README, "Search"). A row
  other programs read by `rows_of`, or one someone owns, is stored by itself.
- A table that was plain is packed in place: declare it `packed` under its old prefix, list
  `packs_table()` beside `table()`, name the walk that packs it with `brought_by`, and list that walk
  in the program's `MOVES` as
  `Move::new(TABLE.walk(), |ctx, after| TABLE.bring(ctx, after)).into(&[TABLE.packs_table()])`.
  A row no pack has taken yet reads where it lies.
- A read or a write looks for such rows from the place the walk has reached on, and nowhere once it has
  ended. A node keeps a mark for each row removed until its store next merges that part, hours later on a
  large one, and a read steps over every mark in its range. While the 1.1 million rows of one
  account were being packed and reads still began at the first of them, its newest frames took 1.9 s
  to read, and other accounts' 13 to 80 ms.
- So nothing reads a row stored alone behind the walk's place. A network that went back to code older
  than the walk may hold some: the code it goes forward to gives the walk a new name, and it packs
  them from the start.
- A write to a pack that does not read stops the run, as there is no refusal to answer with. A read
  of one is refused as corrupt.
