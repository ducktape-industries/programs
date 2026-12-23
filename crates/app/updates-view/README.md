# updates-view

The Updates page: each app a network runs, its live code beside the code it can update to. On a
desktop the shelf sits beside the picked app; on a phone the shelf is a page and each app opens one
of its own. The updates come from one of two owners:

- where the network runs the release program, the channels release follows;
- else the pack the connected node keeps (`chain.catalog`), so a network founded before release
  existed, or one that never added it, updates from its app alone.

The pack stops where release starts because it says only that two codes differ, never which is
newer; release takes only a followed channel's newest release, so it knows.

The view needs no other app: it asks programs whether release runs before it reads it. A network
whose Apps page can only add apps adds this one and updates the rest from it, Apps included.

## From this node's pack

An update is two presses. **Check** brings the new code onto the network and judges it, and changes
nothing that runs. **Update** schedules it. What the check judged holds only while the rest of the
network runs the codes it was judged beside, so the page drops a check once any of them changes, and
reads them again as Update is pressed.

Check starts from the apps asked for and puts their code from the node's archive
(`op.catalog_put`). It then grows the set until nothing joins it: each need the catalog names that
does not run yet, and each app the new code calls whose live code does not meet what that code was
built against, where the pack offers another code for it. Programs call each other both ways, so
most update only together.

The set is judged as the network will run it, by the judgment release's review makes
(`program::schema::judge`), over sections of the code read through the host (`blob.section`):

- the new code reads the bytes of the code it replaces as that code did;
- each program the new code calls meets it. That program's code is the set's where it is in the set,
  else the code scheduled for it, else its live code. One the network does not run stops the update
  only where the new code's `ducktape.requires` section says it cannot run without it
  (`judge::stops`, the rule release holds a release by); such an app the pack offers joins the set by
  the catalog's `needs`, written from the same statement.

If anything breaks, the page says why and offers no Update. A view has no interface to judge.

### The pack's programs goes first

The judgment above says the codes fit each other. Whether a change is taken is another program's to
say: programs refuses or schedules it by the rules of the code it runs when the change is sent, never
by those of the code the pack carries. A pack is made for its own programs, so an older one can refuse
what the pack names: one built before a role name could hold a namespace refuses a chat that fills
`crosspond/messaging`.

A change that only puts new code under an app that runs, with its live params and the roles it fills,
names nothing the running programs has not taken already. A change that adds an app, or fills a role
nothing fills here, does. So where the set names something new and the programs that runs is not the
pack's, Check answers the smallest set that puts the pack's programs on: programs, and what must
update with it by the rules above. The page offers that, says which apps come after it
(`Checked::after_programs`), and drops the check once programs has landed, so the next Check judges
them under the pack's programs. While that programs is scheduled and has not landed, nothing is
offered for them.

That first set is judged by the older programs too, so nothing in it may name what only a newer one
takes: programs calls no app that fills a role in a namespace (crates/sdk/founding/tests/updating.rs).

### Sending the set

What was judged is what lands, so every change of the set is scheduled for one block (programs
`ScheduleOver`, expecting the code it replaces), in one frame. programs says which code that is, by who sends the
change: a holder's change follows whatever is scheduled for the name, while a vote first removes
what accounts scheduled for it, so a vote is judged against, and expects, the code without those.
The block is `programs_contract::NOTICE` blocks out, and
as many again for each approval it takes, and never before a block the pack's code is already
scheduled for. Each change keeps the app's live params. A role the pack's app fills and nothing
fills here is published with the roles the app fills already.

Who sends each change is schedule-view's to say. Where any of a set needs the validators' vote, all
of it goes by the vote. A set of several apps goes as one `$bulk`, by one approval, and ends with
updates `Whole` (crates/app/updates): core keeps the frame only where programs took every change of
it, or none yet because votes are still being counted. So a set is scheduled whole or not at all, and
a refusal leaves what runs and what is scheduled as they were. The page then lists each app whose
change was not taken with the reason programs gave for it, read from that change's own step in the
refused frame's receipt (`vote_view::Undone`).

Votes are counted for each change alone, so one frame can pass some of a set and only count the
rest, which `Whole` refuses. The page therefore votes for a set only where every change of it holds
the same votes: it joins the block where validators already voted for exactly these changes, all of
them alike, the one with the most votes first. Where one of them has votes the others lack, as after
a validator updated it alone, the set starts at a block none of its changes has votes for.

A network runs bulks from protocol `abi::version::Version::Bulk`. Before that the page updates an app that
needs no other, and for a set says that its validators vote the protocol first: it never sends a set
in parts.

**Take back** cancels what is scheduled and has not landed: a change the reader scheduled by the
reader, the rest by the vote. Where one vote is not enough, each app shows how many validators voted
to take it back, and their Updates pages vote for the same cancel. valset withdraws no vote, so the
page says that votes already cast for the set can still pass until its block.

One press takes back what goes together: first the reader's own, which go at once; then the cancels
this vote is only counted for; then those it passes. Unlike an update, a cancel names a block that is
already set, so uneven votes cannot start again elsewhere, and the last two may be two presses.

Take back cancels changes of code alone. What the update's votes allowed on a node stays allowed to
the app, on the code it keeps, and such a vote still being counted can still pass, since valset
withdraws none. The next update needs it anyway; the validators' vote can narrow halo's row before.

Votes for a block that has passed count for nothing, so the page reads the network again as each
block it waits on passes (`chain.heads`) and offers those apps again.

### The web app

The pack also holds the web app, which the page lists with the apps, checks and updates by the same
presses. The node lists what its pack holds with each blob's kind (`chain.pack`), and the page takes
the one of kind `web` (valset `web::KIND`) and passes over every kind it does not know. It is an
update waiting where the archive the network serves (valset `Web`) is another, or where the network
has voted for none.

Only the validators' vote puts it up (valset `Vote(Web)`), so it is the reader's where the reader has
a voice. No app needs it and it needs none, so it neither draws an app into the vote nor holds one
back: whether apps can go together is asked of the apps alone, and its vote goes beside them where the
reader has a voice and the network runs bulks, or by a press of its own after them. It names no block:
it goes up as soon as the vote passes, and the apps land at theirs. An open page works with programs
older than itself, as an app does. Votes for it stand until it goes up, so it waits for no block where
every vote starts level.

An app or a node too old to say what a pack holds, and a valset too old to know this vote, list no
web app, and the rest updates as it did. On such a network the first update brings the new valset, and
the web app is the next one waiting. The page asks the app what it answers (`host.methods`) before it
asks for the pack, so nobody is told to update an app that has no newer one to get.

## What an app may do on a node

Part of an app may run on a node, and halo keeps what the network allows it there: its grants row,
which only the validators' vote changes. An app's code states what that part needs
(`Program::REQUIRES`), and changing the code leaves the row as it was. So new code that needs more
would land with that part of it not working, as Models did where no account could sign in. The page
asks `hosting_view::lacks` of both codes (`nodes.rs`):

- **the code an update brings.** Wherever Update sends the votes that allow what it newly asks for,
  the page shows it above the button (`Pack::asks_with`), also to a validator who joins a vote
  others began. It votes for nothing the check did not show, so where halo's row lost something
  since, the app stands under "Not allowed yet" once it lands. The votes go in the frame of the
  update, so one approval does both. They stand after the changes and `Whole` does not count them:
  halo refuses such a vote while a node the app runs on does not take the grant, and that node's
  owner must not hold up the update. The page then says which vote was refused and why. Where the
  network runs no bulk they go first, one by one. A reader with no vote updates what they hold and
  reads that the validators' vote has yet to allow the rest.
- **the code that runs.** An app that lacks something stands under "Not allowed yet" with one button,
  Allow, which sends the votes. It is there for a network that updated before its page knew this, for
  one whose release channel set the code, and for votes still being counted when the code landed.

The lanes that part of an app answers on need no vote: its code opens them itself once a node runs it
(`halo_contract::placed_opens`).

## From release's channels

Each subject's newest arrival (release `Latest`) whose code is not the live code is an update, with
its release, its note and where it stands. release decides which is newer and whether it breaks
what runs, and holds a breaking one for review (its README).

Update all sends release `GoLatest` a page of subjects at a time until it answers no next subject.
release says go to each newest arrival that waits for one and whose go the reader may give, and
passes over the rest, so an update held for review stays with the agent its channel rings. The
button shows when one update waits for the reader's go, as `Latest` answers asked with the reader's
account (`waits_for_go`, `gives_go`). Otherwise the page says whose updates they are, and on a
network that follows no channel, that nothing arrives until it does (release `Follows`).

The view rides the updates program (crates/app/updates), which the founding and the catalog name as
`ducktape-industries/updates`.
