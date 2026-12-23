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
was added, withdrawn or transferred, indexed by recipient and by object. `Attribute` is the
same report naming no strength. Each change is handed to one program at most: when its
recipient is an active program account whose script names a program (identity's `SetScript`),
and that program registered (`Register`, with the prefix of its own `Op` attribution puts
before the change), attribution hands it the change as it is recorded; its refusal changes
nothing. The reporting program reads back what its object holds with `Relations`. A change
about any other account is recorded and handed to no one, and is read back
by recipient (`ChangesTo`), by object (`ChangesOf`) or one at a time by its seq (`Change {
seq }`, `null` for a seq no change has): something off the network that follows
attribution's `to/<recipient>/<seq>` rows reads each change this way. What an account
holds now is read with `LiveTo`, newest first: each relation as the change that added it,
one withdrawn or transferred out since gone, so a device that never read `ChangesTo`
starts there, and one that read them up to a change catches up with `ChangesToAfter {
recipient, after }`, withdrawals included. `Index` fills those rows for objects reported before attribution kept
them, `limit` objects a call, answering whether the walk is done. chat reports each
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
than the recipient made it: what an account did itself is no notice to it. An `Attribute`
names no strength, so what it adds joins as `quiet`. A change that withdraws a relation whose
addition joined the notices joins them too, at that addition's strength and whoever withdraws
it, so a call answered on one device stops ringing on the others. A strength is fixed when its
relation is added: reporting the same relation at another strength records no change. A source
names `alert` only where an account's act addresses the recipient (a mention, a direct message, a
call to the room, a review or a delivery asked of them) and `quiet` for every other relation
(`Strength::of_act_by(actor, addressed)`; a program's or the chain's act is always quiet), so only
an explicit tag raises a banner or a push.

A reader starts from what stands now (`LiveNotices`, newest first, one withdrawn since gone)
and goes on from the last change it read (`Notices { recipient, after }`, oldest first,
withdrawals included); `Notice { seq }` reads one. A reader that never followed the account
reads `Head`, the newest change number, before what stands, and goes on after it, so it reads
none of the account's past. A reader that catches up on `Notices` after being away asks
`Standing { recipient, seqs }` which of the numbers it read still stand, and raises only those,
so a notice taken back while it was away never rings. Notices keep the numbers of the changes
they are, so a number read from `ChangesToAfter` resumes `Notices`. Something off the network
follows the rows themselves, `seq`, `change/<seq>`, `notice/<recipient>/<seq>`,
`live-notice/<recipient>/<seq counted down>` and `received/<account>`, which the contract's
`tables` name.

What an account has read is its readers' own: nothing here says it. What the record keeps is how
far the account has received its notices. Once any of its devices has shown them through a
change, the device sends `Received { through }` as the account (any key identity says acts as
it; a reader key signs nothing). That moves `received/<account>` forward and never back, and a
number past the newest change is refused. A sender of notices follows that row and sends none at
or below it, so a notice received on one device goes to no other; `Received { account }` reads
it.

A notice's words are its reporter's, asked for when the notice is read. A program that words its
notices reports with `ReportWorded { report, ask }`: `ask` is the tag of its own query that takes one
`Change` and the tag of its reply that answers `Option<Words>` (`WordsAsk::of`). `Worded { seq }`
then answers the whole notice, asking that program, under the name it runs by now, each time: its
title and body, the `duck://` path it opens without the network, for a ring the path that leaves what
was answered, whether someone waits for what the recipient alone can do (`waits`), and the program and
item it is filed under, what that item is called and, for a message, the conversation it was said in.
`filed` is null for a notice about nothing a program shows, and a reader then keeps it under no item.
It says too whether the notice still stands and, of a change that took one back, the number of the
notice it ends (`ends/<seq>`), so a reader that showed a notice by its number knows which to take
down. The words are answered to the role alone (`for_the_seat`), which answers whoever may read the
notice, so a program's Set changes the words of every notice it ever reported, on every reader.

Every notice reads finished. Where its program gives no words (it reports with a plain `Report`, or it
does not answer), the role gives them: the program's name, the reason and the object
(`Words::plain`). `words` is null only where the program itself answers that it has nothing left to
say of the change, as conversations does of a deleted message, and a reader then shows nothing. So no
reader composes words of its own, and none lists the programs it knows: how a notice is told is its
strength's to say, and the rest its words'.

`IndexNotices` fills the notices for changes recorded before attribution kept them, `limit`
changes a call, answering whether the walk is done: an addition another than its recipient
made joins as `quiet` and stands among `LiveNotices` while its relation stands, and every
withdrawal joins as `quiet`.

## Who may call and who is answered

- `Report`, `ReportWorded`, `ReportBatch`, `Attribute`, `AttributeBatch`: a program, about its own objects.
  An op a key signs is refused.
- `Register`: a program, for itself.
- `Received` (the op): an account, for itself.
- `Migrate`, `Index`, `IndexNotices`: anyone; each changes nothing once its work is done.
- What one account was told is that account's alone, on every query that can say it. Its reader is
  a key identity says acts as the recipient or reads as it, the program whose own account the
  recipient is, a program asking for an account whose script calls it (`Query::Runs`, how harness
  asks for an agent), or the chain (`Reading`, `crates/system/identity/contract/src/lib.rs`):
  - by recipient, `Notices`, `LiveNotices`, `Standing`, `Received`, `ChangesTo`, `LiveTo` and
    `ChangesToAfter` refuse anyone else;
  - `Notice`, `Worded` and `Change` answer the recipient and the program whose object it is about,
    and refuse anyone else;
  - `Changes` and `ChangesOf` leave out every row the reader may not read;
  - `Relations` answers the object's program whole, and anyone else their own relations alone.
- `Head` and `Registered` are answered to anyone: neither names a recipient.

That gate is over what a node answers a query. A node's own state and its blocks still show
which account was told of which object and when, as they show who posted where; only sealing
hides what was said, and a notice carries none of it.
