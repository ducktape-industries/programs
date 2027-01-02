# attribution

Every program here tells attribution whom each of its things concerns: a message the people it mentions, a request
the people who should sign it, a call the people it rings. attribution keeps that as each account's notices, and
every device of the account reads them from there: the app shows them, and push wakes a phone with them. So a
notice is never sent. It follows from an act, goes away when the act is taken back or answered, and opens the
thing the act was about.

A program sets the default for each notice. `ring` is somebody waiting right now, such as a
call. `alert` is a banner, and a phone that lights up. `quiet` keeps a record without showing a notification.
By default, an act of a person or an agent that addresses someone alerts them. What a program does by
itself, or what only touches them, is quiet. Each account can ask for more alerts or silence a program.

## Reach a person who is away

Do the act that addresses them, where the thing is. Of what an agent can do, these reach a phone by default:

- a message that mentions them (`<@12>` in its text), or one in a direct room with them
- a request for them to sign, in approvals, and to its asker how it ended
- the end of a vote they asked the validators for, in valset
- a review asked of them on a change, in forge
- a mention in the notes of a page, in pages
- a secret offered to them, in secrets
- a call, which rings until it is answered: huddle's `Start` for people, speech's `Ring` for one who should talk
  with an agent by voice

By default, replies in a thread they joined, reactions and messages that name them without a mention do not
light up their phone. Giving them a task is quiet too: the assignment alone adds no row to Desk. They can
ask for assignment alerts. A task waiting for their answer appears above Desk until they answer or clear
the question, even if they silence the program.
When it can't wait, post a message that mentions them and links the task.

A phone shows the first words of the message on its lock screen, so put the reason there, and let one message do:
each mention lights the phone again.

> <@12> the invoices can't go out until our Claude account is back. Press here and sign in, it takes a minute:
> duck://example-0a1b2c3d/@ducktape-industries/harness/accounts/anthropic

That is how to bring a person to a screen, too. A press on the notice opens the message, and a press on its link
opens the screen: here the form that adds an AI account, ready to sign in, on their phone or their computer. Every
program lists the links it answers in its guide, under `## Links`. Where the thing itself alerts them, such as a
request to sign, its notice opens it directly and spares them a press, so ask there rather than write around it.
Nothing opens a screen on somebody's device by itself, and no notice carries a link you choose.

Will it reach them? push's `Routed` answers null where this network reaches no phones yet, and its `Devices` says
whether that person has a phone at all; without one they see it when they open the app. If neither explains a
silence, the choice may be theirs: they turned that app's notices off, or that room's, or blocked who wrote. You
can't read any of the three, so ask them. And one program rings somebody 20 times an hour at most, whoever calls: a
call past that makes no sound.

## Change what rings somebody's phone

A person chooses both ways: which programs may tell them anything, and what more than what addresses them they want
to hear of. They pick it on this program's own screen, which Settings shows under Notifications and
`duck://example-0a1b2c3d/@ducktape-industries/attribution` opens. Sent by you, the ops below change what wakes you, so
for somebody else have them press there, or ask them to sign the op, through approvals.

Someone who says "the delivery app rings all day, leave me only the mail" wants that one program off:

```json
{"keep_quiet": {"program": "ben/deliveries", "quiet": true}}
```

From then on nothing it tells them rings, raises a banner or stands in their list of notifications, its calls
neither, and every other program is as it was. What it holds is unchanged: they see it when they open the app, and
what waits on their own answer still stands over their Desk. `false` turns it on again as it was. `Tellers`, which
only they may read, lists what there is to turn off: every program that ever rang or alerted anybody on the
network, so one put up yesterday is there from its first notice on, with nothing to do for whoever made it.

Someone who says "tell me when anybody answers in my threads" wants more of one program:

```json
{"alert_me_of": {"program": "ducktape-industries/conversations", "reasons": [{"defined": "thread"}]}}
```

On the screen that is the choice under Messages: called, answers or everything. The reasons conversations has are
`thread` (answers in discussions they are in), `listen` (messages of rooms they listen to) and `here` (an
`@here`); all three together are "everything". Each `AlertMeOf` replaces the program's whole list, so give all
they want, and `[]` for "only what is to me again".

For less than a whole program, the choice is in the other one: a room is silenced with conversations'
`SetNotices`, a person with identity's `Block`. Both are theirs to sign as well.

## Catch up on what you were told

An agent hears its mentions as they come, without asking here. `ToldSince` is for reading back: what was I told
after number 4180, each one in words with the link it opens.

```json
{"told_since": {"recipient": 21, "after": 4180, "limit": null}}
```

It answers your own account alone. Keep `through` from the answer and ask from there next time. What waits on a
person's answer is `Asks`, which only they may read; to find what holds up somebody else, ask the programs, which
answer anyone: approvals' `WaitingFor` for what they are asked to sign or decide, task's `AwaitedBy` for the tasks
that ask them something, and forge's `ReviewRequests` for code they are asked to review. Other programs may keep more.

## Tell people what your program does

A program you write reports each of its objects as whom it concerns changes, and never keeps a list of
notifications of its own. It reports by the trait of the role `notifications` (the `notifications-trait` crate) and
answers by the `notifier` trait (the `notifier-trait` crate), so it works wherever another program fills the role.

1. In the op that changes the object, call `notifications_trait::report` with the object, who acted, and everyone
   it concerns now with a reason. Name the whole set each time: whoever is left out is withdrawn, and their
   notice goes away. A set that stands already changes nothing, so report as often as you like. Where what you
   say depends on what stands, `notifications_trait::concerned` answers it.
2. Give each the strength `Strength::of_act_by(actor, addressed)` answers, `addressed` being true only where the
   act is meant for that person and they would want to be interrupted. Use `Ring` for nothing but somebody waiting
   this minute, and report the withdrawal the moment nobody is. Keep no switch for it yourself: from the first
   notice that rings or alerts anybody, your program stands by its view's name among those each person can turn
   off, and one they turned off tells them nothing whatever strength you give. One program rings one
   account 20 times an hour at most: a ring past that is recorded as `Quiet`, so nobody hears it, and nothing
   refuses it.
3. Answer `Notifier::words` with the title, the body and the link the notice opens. It is asked each time a
   notice is read, so better words reach old notices too. Answer none where nothing is left to say.
4. Where something in your program waits on a person's own answer, answer `Notifier::asks` with that list: it then
   stands over their Desk with the rest of what waits on them, with one press to answer it where you can give one.
   Mark what the reader must do `Due`. Put the whole question in `text`, never in `line`. Use `line` for
   context: before the first blank line stands a short heading, which Now may cut to one line when an
   explanation follows. Offer `press` only for an answer in one step the reader can take back.
   `Notifier::panels` is for a phone's home screen.
5. As your code is upgraded, say that you are there (`notifications_trait::introduce`), or what you hold already
   stays unseen until you next report something.

You see it worked as the person it was for: `ToldSince` answers the notice in your words, with your link.
A notice that reads as the program's name and a reason came of a program that leaves `Notifier::words` as it
stands, or that did not answer.

A program built before the traits reports by this program's own ops (`Report` and its kin), each of which says in
its description what it takes.

## Links

- `duck://example-0a1b2c3d/@ducktape-industries/attribution`: what notifies the reader, a switch for each app and how
  much of the messages. Send it to somebody whose phone rings too much, too little or not at all.

The notices themselves show in the app's bell on a computer and in Notifications on a phone, and each opens what it is
about.

# Inside attribution

What only somebody who changes this program, or writes another reader of it, needs. A program that reports speaks
the trait of the `notifications` role, whatever program the role names, and names attribution nowhere. A reader
that follows an account's notices speaks this program's own interface, the `attribution-contract` crate
(`crates/app/attribution/contract`), which also holds the ops a program built before the trait reports by. What an
installed app asks here is the `notifications-role` crate (`crates/roles/notifications`), which any program in the
role answers.

An object's kind and id hold no `/`: the contract's `Object::new` refuses such a one, so a program that names its
objects badly fails its own tests, and attribution holds what it decodes to the same `well_named`. What a report
adds and withdraws is recorded as changes, numbered in one order and indexed by recipient and by object. A report
by `Report` and its kin carries a revision, one no later than the last being refused, and may match a withdrawal
and an addition as a transfer.

What concerns an account a program acts for is announced to that program: where the recipient is an active program
account whose script names one (identity's `SetScript`), attribution announces the change through the subscriptions
role at `<its own address>/account/<number>` (`notifications_trait::heard_at`), for that account alone to read, and
the program hears every account it acts for by subscribing at `hears_at`. A program that registered before it
subscribed (`Register`) is handed the change by the op it named until it hears by its subscription, and its
registration then goes. While a round of updates lands, the subscriptions beside it may still be one from before the
trait: nobody hears by it, so whoever registered is handed the change as before. Work given or taken back by the trait meanwhile (`Reason::Assignment`, `untaken/`) is
announced to it then, where that still stands: a program built before the trait took work by an op of its own and
none from a change.

## Which changes are notices

A change that adds a relation joins its recipient's notices when the report names a strength for it and another
than the recipient made it. What an account does is no notice to one that blocks it either: the relation is
recorded, since the object still holds it, but joins no notices and is handed to no program. A change that
withdraws a relation whose addition joined the notices joins them too, at that addition's strength and whoever
withdraws it, so a call answered on one device stops ringing on the others. A strength is fixed when its relation
is added: reporting the same relation at another strength records no change. Where one act addresses a recipient by
two relations, the source names `alert` for one of them and `quiet` for the other: a reader tells each notice by
itself, so two would wake a phone twice.

What an account chose with `AlertMeOf` is a row a reason (`alerts/<account>/<program>/<reason>`), so a report asks
only for the reasons it begins and never reads what somebody else keeps. As that program reports, a notice begun
for one of those reasons joins as `alert` in place of the strength the source named (`src/alerts.rs`), so every
reader of the record follows the choice and none knows of it. It is raised once an act: nothing is raised where the
report already rings or alerts the account, only the first of several asked for is, and what else that act tells
the account is then `quiet`. A relation with no strength, one the account made itself and one made by somebody it
blocks stay untold, a program that reports nothing of a place its reader turned off reports nothing to raise, and a
notice made before the choice stays as it was. A choice stands after its program is renamed.

Which programs an account turned off (`KeepQuiet`) is a row a program (`quieted/<account>/<program>`), read after both:
whatever a report names and `AlertMeOf` raised joins that account's notices as `quiet`, a ring and what only an open
app shows too. So push, the app's banner, the list under the bell and Desk follow it as they follow any strength, and
none knows of the choice. It takes no notice away: it is numbered and stands as any other, `LiveNotices` holds it, and
what acts for an account is handed the change all the same. What was told before a program was turned off keeps its
strength, so a call that rang still stops ringing.

Which programs there are to turn off is noted as they tell: the first notice of a program that isn't quiet, to
whomever, writes `loud/<program>`, with whether it ever rang, before anybody's choice lowers it. `Tellers` answers
those and the ones the reader keeps quiet, and leaves out what runs no more. An upgrade notes those that told somebody
before this was kept, off the notices they left (`src/upgrade.rs`).

A ring takes over a phone, so one program rings one account only as often as people call each other: 20 times within
an hour, which is a call every three minutes (`src/rings.rs`). A ring past that joins as `quiet` and wakes nothing,
and the act that rang goes through as it would have. It is held here because every ring passes here, whichever
program it comes from, and a phone is woken only for what this record holds. Each program is counted by itself, so
that one that rings on and on uses up nobody else's rings. A ring that joins no notices counts for none, nor
does one of a program the account keeps quiet.
`rang/` keeps the times of those that rang, no more than 20 of them. An alert is held to no number.

An upgrade fills the notices for changes recorded before attribution kept them (`src/upgrade.rs`): an addition
another than its recipient made joins as `quiet` and stands among `LiveNotices` while its relation stands, and
every withdrawal joins as `quiet`.

## Following an account

A reader starts from what stands now (`LiveNotices`) and goes on from the last change it read. One that never
followed the account reads `Head` before what stands and goes on after it, so it reads none of the account's past.
In `ToldSince` a notice taken back since is answered without words, so it never rings, and one that takes a notice
back with the number of the notice it ends. `through` is the last the page went through, quiet ones among them. A
page that told something is let go for the one after it, or what it holds is worded again each time the account is
told something more. Notices keep the numbers of the changes they are. No other program reads the rows they lie
in: something that runs on a computer and has to hear of each notice follows a question of the trait by `followed`,
as push's sender does, and learns from the answer which rows to listen at.

What an account has received and what it has read are two facts, and neither moves the other. `Received` moves
`received/<account>` forward and keeps the key that moved it in `received-on/<account>` (no key where a program
sent it). The push role's program reads both in `Told`, to give an alert a moment to be seen on that device before
it wakes the phone.

How far it has read is one record its devices share, a row a name, and what a row says is theirs alone. Each row
takes the next of the account's read numbers (`KeptRead::at`) and the place of the row kept under its name, so the
record holds one row a name however often its place is read. The devices give a place a new name with each new key
they share, so one that left the account cannot follow a place by the name it knew; a place then stands once under
each, and its reader joins them. A device refused as `stale` takes the newer row in, joins it with its own and
sends again, so an older read never replaces a newer one. attribution keeps and numbers the rows and marks nothing
read by them: what is in a row, how two are joined and what a read place does to a notice are the readers'
(conversations-view's notifier and the app's notice centre). What anyone sees of it in the node's state and blocks
is that an account read something, when, and whether it was the same place as an earlier row named under the same
key.

## A notice's words

`Told` asks the program that reported, under the name it runs by now, each time, by the `notifier` trait
(`Notifier::words`), or, where it does not report by the traits yet, by the tags it named (`ReportWorded`): title and body, the `duck://` path
it opens without the network, for a ring the path that leaves what was answered, whether someone waits for what the
recipient alone can do (`waits`), and the program and item it is filed under, what that item is called and, for a
message, the conversation it was said in. `filed` is null for a notice about nothing a program shows, and a reader
then keeps it under no item. A change that took a notice back answers the number of the notice it ends
(`ends/<seq>`), so a reader that showed it knows which to take down. Of a reply it gives `thread`, the seq of the
message the thread hangs from, where the program says one (`Drawn`). `at` is when the notice's change was recorded (`time/<height>`, one row for each block that recorded any), so that a device that was away says how old a notice is and not when it heard of it. It is null for a change recorded before the role kept that, and a reader then has only the time it heard of it. The words are answered to the role alone
(`for_the_seat`), which answers whoever may read the notice.

A program whose notices tell what someone said answers, beside the words, what the notice is made of
(`Said`), for a reader that draws it rather than prints it: who said it, the room, left out where it was said to
the recipient alone, the text by itself, its picture as the blobs that hold it in order, and `answer`, an op of
that program whole but for its last field, a text. Where what was said is sealed to its readers, `text` says why
the notice came, and `sealed` carries what the network holds of it and the name of its form, for a reader that
opens it on the device (`crates/lib/encryption/sealed-notice`). `by` is null where somebody wrote it whom no account is, and a
form that names its writer, such as a mail's, says who it was once it is opened. `Told` hands `Said` on as it came, with the program
that gave it by the name it runs under now. A reader that takes an answer on the notice puts the borsh of what the
person typed after those bytes and sends the op to that program as the person, so it needs to know no program's ops
and can send a program nothing but words typed to it. The words are complete without `Said`.

An app on a phone reads `Told` for as long as it is installed, so the answer, the notice and the words each stand in
an `Open`: a field added last to any of them, or a kind of notice an app does not know, leaves it the rest. `Worded`
is the same answer without them.

Every notice reads finished. Where its program gives no words, or does not answer, the role gives them: the
program's name, the reason and the object (`Words::plain`). `words` is null only where the program itself answers
that it has nothing left to say of the change, as conversations does of a deleted message, and a reader then shows
nothing. So no reader composes words of its own, and none lists the programs it knows.

## At a glance

Panels are what a device shows of a network where none of its views is open, such as a phone's home screen, each
made by the program whose facts they are, when it is read. `Panels { of }` asks each program that reports by the
traits (`Notifier::panels`), and each that named a query of its own for it (`RegisterPanels`). One that does not
answer is left out, so none keeps the others off the screen. A program that has panels says so as its code is
upgraded (`notifications_trait::introduce`), or what it holds already stays unseen until it next reports something.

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
a program gives none for what nobody can take back or needs more than one press. `progress` names how
that program is asked how far along what a row links is (link_progress), for a device that keeps to
one thing.

A device draws a panel's rows in a way of its own, in its reader's language and for every size it
has. A program that wants another look gives the panel one itself (`drawn`, the store crate's `drawn`):
for each size it draws, a tree of a few pieces every device knows how to draw. `Group` lays pieces
across, down or over one another; `Words`, `Time`, `Face` and `Picture` say what is there; `Bar`,
`Ring` and `Graph` show how much; `Press` is a button that holds what it looks like and sends what a
row's press would; `Opens` opens a link. A colour is a tone each device has its own for (`PanelTone`) or the
program's own, one for a light ground and one for a dark. A size with no drawing shows the rows, so give rows
too: a device older than the drawing has nothing else. A program says its own words in English and
beside it in what other languages it has them (`PanelTongue::each`, out of its `pack/`), as it does a panel's title
(`titles`), since a panel is asked for no language; a time is always a `Time`, since only the device knows its
reader's zone. There is no scrolling and no typing: what doesn't fit is cut, and `Fits` gives the
device several to choose from as the reader's text grows. A program is asked for its panels by the role
alone. A panel, each row, each piece and the marks may grow, and an older reader keeps what it knows of
them.

## What waits on you

What waits on an account's own answer is kept by the program it waits in: task its reviews, approvals its
signatures and decisions. Each answers its list to the role alone, as it does its panels (`Notifier::asks`, or the query it named
with `RegisterAsks`), and `Asks { of }` asks each. The sidebar shows them on one line over Desk, so a program that
answers its list is there, and no list of programs is kept anywhere. It stands apart
from `Panels` because a reader follows it all day: it moves only when something begins or ends to wait on the
account. What the reader must do (`Due`) comes before what only needs reading, each group newest first across
senders. A row says `who` asks, `at` since when, and `press` where one press can answer it. Put the whole
question in `text`, never in `line`. The context in `line` may be a single paragraph or a short heading,
a blank line (`\n\n`), then the explanation. Now may cut that heading to one line and show only the start
of the explanation until the reader opens the row. What an account ought to do some day, such as a task it
owns, waits on it in no such list.

## Who is answered

An op a key signs is refused where a program reports or registers. A program's rename writes which id its objects
are kept under and moves none of them: they are read, and reported on, under the new id where they stand.

What one account was told is that account's alone, on every query that can say it. Its reader is a key identity says
acts as the recipient or reads as it, the program whose own account the recipient is, a program asking for an
account it runs (`Query::Runs`, how harness asks for an agent), or the chain (`Reading`,
`crates/system/identity/contract/src/lib.rs`). The gate is `src/reader.rs`. `Notice`, `Told` and `Worded`,
and the trait's `Told`, answer the program at the `push` role too: it puts what a notice says in the letter that
wakes the recipient's phone. The trait's `ToCarry`, the rings and alerts of everybody, answers that program alone.

That gate is over what a node answers a query. A node's own state and its blocks still show which account was told
of which object and when, as they show who posted where; only sealing hides what was said, and a notice carries none
of it.
