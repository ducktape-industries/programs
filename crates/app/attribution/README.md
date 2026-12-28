# attribution

which accounts each program's objects relate to, how strongly each is told, and every change
to that. attribution fills the network's `notifications` role: a program that reports and a
reader that follows speak the role's interface, the `notifications-contract` crate
(`crates/app/attribution/contract`), to whatever program the role names, and name attribution
nowhere.

An object is a kind and an id, each named and with no `/`: `Object::new` in the contract makes
one and refuses any other, so a program that names its objects badly fails its own tests, and
attribution holds what it decodes to the same `well_named`.

A program reports an object of its own (`Report`: its relations as of a revision that only
grows, one no later than the last reported being refused; a mention, an author, an owner, an assignee, or a reason it names, each with the
strength it is told at, or none for a relation that is no notice) and attribution records what
was added, withdrawn or transferred, indexed by recipient and by object. Each change is handed to one program at most: when its
recipient is an active program account whose script names a program (identity's `SetScript`),
and that program registered (`Register`, with the prefix of its own `Op` attribution puts
before the change), attribution hands it the change as it is recorded; its refusal changes
nothing. The reporting program reads back what its object holds with `Relations`. A change
about any other account is recorded and handed to no one, and is read back
by object (`ChangesOf`) or one at a time by its seq (`Change { seq }`, `null` for a seq no change
has). What an account is told of them is its notices (below). chat reports each
message's mentions, in a direct message the counterpart (`chat::attributed::DIRECT`),
and in a thread reply everyone who took part in the thread before it
(`chat::attributed::THREAD`), and whoever takes the message's turn
(`conversations_contract::attributed::TURN`)

## Notices

An account's notices are the changes it is told of, each with its strength: `ring` says someone
is waiting for the recipient now and stands until its source withdraws it, `alert` may raise a banner or a push, `present` is a notice
only for a reader following as it happens, `quiet` stays in the record and is told nowhere (no
notification row, banner or push). A change that adds a
relation joins its recipient's notices when the report names a strength for it and another
than the recipient made it: what an account did itself is no notice to it. What an account does
is no notice either to one that blocks it (identity's `Block`): the relation is recorded, since the
object still holds it, but joins no notices and is handed to no program. A change that withdraws a relation whose
addition joined the notices joins them too, at that addition's strength and whoever withdraws
it, so a call answered on one device stops ringing on the others. A strength is fixed when its
relation is added: reporting the same relation at another strength records no change. A source
names `alert` only where an account's act addresses the recipient (a mention, a direct message, a
call to the room, a review or a delivery asked of them) and `quiet` for every other relation
(`Strength::of_act_by(actor, addressed)`; a program's or the chain's act is always quiet), so
unless its person asks for more, only what calls an account directly raises a banner or a push.
Where one act addresses a recipient by two relations, the source names `alert` for one of them and
`quiet` for the other: a reader tells each notice by itself, so two would wake a phone twice.

What else wakes an account is its own to choose, and no program's. `AlertMeOf { program, reasons }`, sent
as the account, keeps for that program the reasons it wants to be alerted of too, in place of those kept
before; an empty list takes them back. Each is a row of its own (`alerts/<account>/<program>/<reason>`), so a
report asks only for the reasons it begins and never reads what somebody else keeps. A program that does not
run is refused, since a name spelled wrong would otherwise do nothing and say nothing; a reason is
kept as written, since only its program knows which it has. As that program reports, a notice
begun for one of those reasons joins the account's notices as `alert` in place of the strength the source
named (`src/alerts.rs`), so every reader of the record follows the choice and none knows of it. It is
raised once an act: nothing is raised where the report already rings or alerts the account, only the first
of several asked for is, and what else that act tells the account is then `quiet`. A relation with no
strength, one the account made itself and one made by somebody it blocks stay untold, a program that
reports nothing of a place its reader turned off reports nothing to raise, and a notice made before the
choice stays as it was. `Alerts { account, page }` reads the choices back, each reason with its program under
the name it runs by now; one made before a rename stands after it. Which reasons a program has is its own to say
(conversations' README for a message's).

A reader starts from what stands now (`LiveNotices`, newest first, one withdrawn since gone)
and goes on from the last change it read, oldest first. A reader that never followed the account
reads `Head`, the newest change number, before what stands, and goes on after it, so it reads
none of the account's past. A reader that shows notices goes on with
`ToldSince { recipient, after, limit }`: a page of what the account was told since, each notice
finished as `Told` answers it (below), so a device that was away reads a page in one ask and none
by itself. One taken back since is answered without words, so it never rings, and one that takes a
notice back with the number of the notice it ends. Quiet notices are left out and cost the reader
nothing: `through` is the last the page went through, those among them, and the reader goes on
after it while `more` is true. A page that told something is let go for the one after it, or what
it holds is worded again each time the account is told something more. `Notices { recipient, after }`
reads the bare changes, quiet ones and withdrawals included, `Standing { recipient, seqs }` which of
some still stand, and `Notice { seq }` one. Notices keep the numbers of the changes they are. Something off the network
follows the rows themselves, `seq`, `change/<seq>`, `notice/<recipient>/<seq>`,
`live-notice/<recipient>/<seq counted down>`, `received/<account>` and `received-on/<account>`, which the
contract's `tables` name.

What an account has received and what it has read are two facts, and neither moves the other.

How far it has received its notices is a number in the open. Once any of its devices has shown them
through a change, the device sends `Received { through }` as the account (any key identity says acts
as it; a reader key acts as none). That moves `received/<account>` forward and never back, and keeps the
key that moved it in `received-on/<account>` (no key where a program sent it); a number past the newest
change is refused. `Received { account }` reads the number. It says that a device is up and showed them,
never that the person saw them, so a sender of notices skips none for it: the push role's program reads
both rows to give an alert a moment to be seen on that device before it wakes the phone.

How far it has read is one record its devices share, a row a name, and what a row says is theirs
alone. A device that read further sends `Read { after, reads }` as the account: each `SealedRead`
is a 32-byte name for the place that only the account's devices can make out and bytes only they
open. Each row takes the next of the account's read numbers (`KeptRead::at`) and the place of the
row kept under its name, so the record holds one row a name however often its place is read. The
devices give a place a new name with each new key they share, so one that left the account cannot
follow a place by the name it knew; a place then stands once under each, and its reader joins them.
The others go
on with `Reads { account, after }` from the last number they took in, a new one from 0. `after` in
`Read` is the last number its device had taken in: a row under one of its names that is newer
refuses the op whole as `stale`, so a device that was away takes that row in, joins it with its own
and sends again, and an older read never replaces a newer one. attribution keeps and numbers the
rows and marks nothing read by them. What is in a row, how two are joined and what a read place
does to a notice are the readers' (conversations-view's notifier and the app's notice centre). What
anyone sees of it in the node's state and blocks is that an account read something, when, and
whether it was the same place as an earlier row named under the same key.

A notice's words are its reporter's, asked for when the notice is read. A program that words its
notices reports with `ReportWorded { report, ask }`: `ask` is the tag of its own query that takes one
`Change` and the tag of its reply that answers `Option<Words>` (`WordsAsk::of`). `Told { seq }`
then answers the whole notice, asking that program, under the name it runs by now, each time: its
title and body, the `duck://` path it opens without the network, for a ring the path that leaves what
was answered, whether someone waits for what the recipient alone can do (`waits`), and the program and
item it is filed under, what that item is called and, for a message, the conversation it was said in.
`filed` is null for a notice about nothing a program shows, and a reader then keeps it under no item.
It says too whether the notice still stands and, of a change that took one back, the number of the
notice it ends (`ends/<seq>`), so a reader that showed a notice by its number knows which to take
down.
Of a reply it gives `thread`, the seq of the message the thread hangs from, where the program that
reported it says one (`Drawn`). `at` is when the notice's change was recorded, in Unix milliseconds
(`time/<height>`, one row for each block that recorded any), so a device that was away says how old a
notice is and not when it heard of it. It is null for a change recorded before the role kept that,
and a reader then has only the time it heard of it. The words are answered to the role alone (`for_the_seat`), which
answers whoever may read the notice, so a program's Set changes the words of every notice it ever
reported, on every reader.

A program whose notices tell what someone said reports with `ReportDrawn` in place of `ReportWorded`,
and its reply answers `Option<Open<Drawn>>`: the words, and beside them what the notice is made of
(`Said`), for a reader that draws it rather than prints it. That is who said it, the room it was said
in, left out where it was said to the recipient alone, the text by itself, its picture as the blobs
that hold it in order, and `answer`: an op of that program, whole but for its last field, a text.
Where what was said is sealed to its readers, the network cannot say it: `text` then says why the notice
came, and `sealed` carries the MLS message the network holds and the name of the form it holds, for a
reader that opens it on the device (`crates/sdk/sealed-notice`).
`Told` hands `Said` on as it came, with the program that gave it by the name it runs under now. A
reader that takes an answer on the notice puts the borsh of what the person typed after those bytes
and sends the op to that program as the person, so it needs to know no program's ops and can send a
program nothing but words typed to it. A program that gives words alone leaves it null, and the words
are complete without it.

An app on a phone reads `Told` for as long as it is installed, so the answer, the notice and the words
each stand in an `Open`: a field added last to any of them, or a kind of notice an app does not know,
leaves it the rest. `Worded` is the same answer without them, kept for readers built before `Told`.

Every notice reads finished. Where its program gives no words (it reports with a plain `Report`, or it
does not answer), the role gives them: the program's name, the reason and the object
(`Words::plain`). `words` is null only where the program itself answers that it has nothing left to
say of the change, as conversations does of a deleted message, and a reader then shows nothing. So no
reader composes words of its own, and none lists the programs it knows: how a notice is told is its
strength's to say, and the rest its words'.

An upgrade fills the notices for changes recorded before attribution kept them
(`src/upgrade.rs`): an addition another than its recipient made joins as `quiet` and stands among `LiveNotices` while its relation stands, and every
withdrawal joins as `quiet`.

## At a glance

A device shows some of a network where none of its views is open, such as a phone's home screen.
What it shows there are panels, and each is made by the program whose facts they are, when it is
read. A program that has some registers them with `RegisterPanels { ask }`: the tag of its query that
takes one `PanelsFor` (the account, and how many rows of each panel the reader draws) and the tag of
its reply that answers `Vec<Open<Panel>>` (`PanelsAsk::of`). The same registration changes nothing, so
a program sends it as its code is upgraded, or what it holds already stays unseen until its next
work, and again along with that work; one just added or updated needs no op by hand.
`Panels { of }` then asks each registered program and answers every panel with the program it is of; a
program that does not answer is left out, so none keeps the others off the screen.

A panel is a name its program keeps for it, a title, how it is laid out (`Wide`, a line a row with
the one it is about beside it, or `Square`, a short list under its count), how many there are in all,
and its rows: whom it is about, the text, a mark (`Rests`, `Works`, `Waits`, `Due` or `Done`) and
what it opens. It may say what it is for (`PanelAbout`), so that a device offers it by its use, names
that use in its reader's language, and shows what several programs have for one use as one: `Asks`,
what waits on the account, `Work`, what others are at, and `Levels`, how much is left of what runs
out. `Panels` answers them in that order, the ones that say none ahead of `Levels`, and by program
within one. A row may carry the line said of it now, the time it stands so since (of a level, how
much is left and when it is full again), how many more things of the same person's stand as it does,
and a press: what a button says, whole, and the op it sends. That op goes to the program that made
the panel and to no other, signed by the account's own device, as a typed answer to a notice does, so
a program gives none for what nobody can take back or needs more than one press. `clears` is a second one,
for a row that waits on its reader's answer: the op that lets it go without one, and how that leaves it
(`Unanswered`), `Cleared` off their list or `Declined`, which a device says in its reader's language so a
no is never read as less. `progress` names how that program is asked how far along what a row links is
(link_progress), for a device that keeps to one thing.

A device draws a panel's rows in a way of its own, in its reader's language and for every size it
has. A program that wants another look gives the panel one itself (`drawn`, the store crate's `drawn`):
for each size it draws, a tree of a few pieces every device knows how to draw. `Group` lays pieces
across, down or over one another; `Words`, `Time`, `Face` and `Picture` say what is there; `Bar`,
`Ring` and `Graph` show how much; `Press` is a button that holds what it looks like and sends what a
row's press would; `Opens` opens a link. So a widget with a look of its own needs a program and no
new build of an app. A colour is a tone each device has its own for (`PanelTone`) or the program's
own, one for a light ground and one for a dark. A size with no drawing shows the rows, so give rows
too: a device older than the drawing has nothing else. A program says its own words in English and
beside it in what other languages it has them (`PanelTongue::each`, out of its `pack/`), as it does a panel's title (`titles`),
since a panel is asked for no language; a time is always a `Time`, since only the device knows its
reader's zone. There is no scrolling and no typing: what doesn't fit is cut, and `Fits` gives the
device several to choose from as the reader's text grows.

A program answers panels to the role alone (`for_the_seat`), which answers the account they are for.
A panel, each row, each piece and the marks may grow, and an older reader keeps what it knows of
them. task gives three, the work the account asked agents for, what waits on the account itself, and
what was finished in the last day, drawn as a graph; approvals the requests the account has not
answered, while there are any; and model what is left of the network's AI accounts, drawn as bars and
a ring.

## What waits on you

What waits on an account's own answer is kept by the program it waits in: a task its question,
approvals a request to sign. Each registers it with `RegisterAsks { ask }`, the tag of its query that
takes one `PanelsFor` and of the reply that answers `Vec<Open<PanelRow>>`, and answers it to the role
alone, as it does its panels. `Asks { of }` asks each and answers every row with the program it waits
in, the newest first. The sidebar shows them on one line over Desk, so a program that begins to ask
people for something registers its list and is there, and no list of programs is kept anywhere. It
stands apart from `Panels` because a reader follows it all day: it moves only when something begins or
ends to wait on the account, and carries nothing else.

A row holds the question whole: `text` its title, `line` its words uncut, `who` asks, `at` since when,
`press` where one press can answer it, and `clears` where one press lets it go unanswered. What an
account ought to do some day, such as a task it owns, waits on it in no such list.

## Who may call and who is answered

- `Report`, `ReportWorded`, `ReportDrawn`, `ReportBatch`: a program, about its own objects.
  An op a key signs is refused.
- `Register`, `RegisterPanels`, `RegisterAsks`: a program, for itself.
- `Received` (the op), `Read` and `AlertMeOf`: an account, for itself.
- `CarryOn`: any account: the next page of what an upgrade began (`crates/sdk/moves`); nobody has to send it.
- A program's rename writes which id its objects are kept under and moves none of
  them: they are read, and reported on, under the new id where they stand.
- What one account was told is that account's alone, on every query that can say it. Its reader is
  a key identity says acts as the recipient or reads as it, the program whose own account the
  recipient is, a program asking for an account it runs (`Query::Runs`, how harness
  asks for an agent), or the chain (`Reading`, `crates/system/identity/contract/src/lib.rs`):
  - by recipient, `Notices`, `LiveNotices`, `ToldSince`, `Standing`, `Received`, `Reads`, `Panels`, `Asks` and
    `Alerts` refuse anyone else;
  - `Notice`, `Told`, `Worded` and `Change` answer the recipient and the program whose object it is about,
    and refuse anyone else, but that the first three answer the program at the `push` role too: it puts what a
    notice says in the letter that wakes the recipient's phone;
  - `Changes` and `ChangesOf` leave out every row the reader may not read;
  - `Relations` answers the object's program whole, and anyone else their own relations alone.
- `Head` and `Registered` are answered to anyone: neither names a recipient.

That gate is over what a node answers a query. A node's own state and its blocks still show
which account was told of which object and when, as they show who posted where; only sealing
hides what was said, and a notice carries none of it.
