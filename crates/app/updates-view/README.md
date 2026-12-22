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
  else the code scheduled for it, else its live code. One the network does not run is passed over:
  the catalog's `needs` names every app another cannot run without, and those join the set.

If anything breaks, the page says why and offers no Update. A view has no interface to judge.

What was judged is what lands, so every change of the set is scheduled for one block (programs
`ScheduleOver`, expecting the code it replaces), in one frame. programs says which code that is, by who sends the
change: a holder's change follows whatever is scheduled for the name, while a vote first removes
what accounts scheduled for it, so a vote is judged against, and expects, the code without those.
The block is `programs::NOTICE` blocks out, and
as many again for each approval it takes, and never before a block the pack's code is already
scheduled for. Each change keeps the app's live params. A role the pack's app fills and nothing
fills here is published with the roles the app fills already.

Who sends each change is schedule-view's to say. Where any of a set needs the validators' vote, all
of it goes by the vote. A set of several apps goes as one `$bulk`, by one approval, and ends with
updates `Whole` (crates/app/updates): core keeps the frame only where programs took every change of
it, or none yet because votes are still being counted. So a set is scheduled whole or not at all, and
a refusal leaves what runs and what is scheduled as they were.

Votes are counted for each change alone, so one frame can pass some of a set and only count the
rest, which `Whole` refuses. The page therefore votes for a set only where every change of it holds
the same votes: it joins the block where validators already voted for exactly these changes, all of
them alike, the one with the most votes first. Where one of them has votes the others lack, as after
a validator updated it alone, the set starts at a block none of its changes has votes for.

A network runs bulks from protocol `abi::bulk::VERSION`. Before that the page updates an app that
needs no other, and for a set says that its validators vote the protocol first: it never sends a set
in parts.

**Take back** cancels what is scheduled and has not landed: a change the reader scheduled by the
reader, the rest by the vote. Where one vote is not enough, each app shows how many validators voted
to take it back, and their Updates pages vote for the same cancel. valset withdraws no vote, so the
page says that votes already cast for the set can still pass until its block.

One press takes back what goes together: first the reader's own, which go at once; then the cancels
this vote is only counted for; then those it passes. Unlike an update, a cancel names a block that is
already set, so uneven votes cannot start again elsewhere, and the last two may be two presses.

Votes for a block that has passed count for nothing, so the page reads the network again as each
block it waits on passes (`chain.heads`) and offers those apps again.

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
