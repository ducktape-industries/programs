# apps-view

The Apps page: the one place a network's apps are managed. It lists every app the connected node's
pack offers (`chain.catalog`) beside what the network runs (programs `Roster`) and what is scheduled
to change (programs `Scheduled`), and each app takes its one act in its own pane: adding it, updating
it, or taking either back before it lands. The shelf (one button for every update that
waits, search, a Running / To add filter, the apps in groups) sits beside the picked app; under a
finger, and where the two do not fit (`design::one_page`), the shelf is a page and each app opens one
of its own.

The view rides the updates program (crates/app/updates), which the founding and the catalog name as
`ducktape-industries/updates` and title Apps.

## One page on every network

A network once had two of these pages: `ducktape-industries/apps`, a view alone, which could only add
apps, and an Updates page, which rode the updates program. A page that can only add takes a name the
network does not run yet and can never replace itself, so this page keeps the updates program's name:
an old network adds it from the page it has, and manages every app from it after that.

Where the network still lists the old page, it is one of the updates that wait (`old_page.rs`).
"Update all" removes it with the rest (programs `RemoveView`), or Remove does in its own pane, and
the network is left with this page alone. Nothing needs the old page and it needs nothing, so it
neither draws the others into the vote nor holds them back: where the reader cannot remove it the way
the rest goes, it waits for a press of its own. A node whose older pack still offers the old page
offers it to nobody here.

## Adding an app

Adding an app adds it with each need it names that the network lacks and has not scheduled yet, in
catalog order, by one press. It lacks one that does not run, unless a program of the network's own
fills its roles (schedule-view `lacks`). The view first asks the host to put their code, as the
catalog offered it, from the node's archive (`op.put` of blobs `Offered`, answered once the blobs program holds
it), then schedules each name:

- not after founding, where nobody holds the name and it has no namespace: programs refuses a new
  id that names no owner, by vote too;
- by the reader's account, as programs `ScheduleOverIn` 60 blocks out (`programs_contract::NOTICE`), where
  the app takes no role and the reader holds its name, or the namespace a new name falls under, or
  nobody holds that namespace, so the reader's change claims it (programs `Owner`, then `Namespace`; a
  group holder is asked of ownership `InGroup`, and a key programs still answers holds nothing);
- else by the validators' vote, as valset `Vote(Role { programs, ScheduleOverIn })` one block out,
  where the reader's key has a voice (valset `Voices`);
- else not at all: the pane says whose it is to add.

An app that takes a role is `Publish`ed with it, a view-only app `SetView`, the rest `Set`. A role
another program fills is not taken, and the pane says which program goes on filling it. If a role vote is
still gathering votes, the operation was refused or its result cannot be confirmed, the pane says so
and stops before scheduling the next app. Once an app is scheduled its pane says when it starts, with
each need that starts before it, and offers Take back until then.

A holder read the node refuses (a programs without `Namespace`) shows in the app's pane, not over the
shelf.

## An app the network runs by another name

A name the pack gives an app and the name the network runs it by can differ, and then they are one app
all the same (`names.rs`). Two things make them differ. A network founded before a name had to say its
owner runs `chat` where the pack says `ducktape-industries/chat`; nothing records that, so the page
takes an app of that bare name for the pack's. And a network renames an app to a name of its choice,
which programs records and answers (`Renames`, at the height the page reads): the page takes it from
there and guesses at no name, and a programs too old to answer it renamed nothing. The page lists such
an app by the network's name, as one that runs, and neither adds nor updates it from the pack: added by
the pack's name it would be a second, empty one, published over the roles the first fills, and code
built for one name does not run under the other. Where updates come from the pack, its pane says both
names. Where the network runs release, a release that names the app as it was before its rename is that
app's update, as release itself lands it.

Code names the apps it calls. So new code that calls or needs an app the network runs by another name
breaks the update, also where that code can run without it, since the network would lose what it has
now; and an app that needs one is not added. Each says which app that is, by both its names, and waits
until they are the same. A network that runs `chat` can rename it (programs' `Change::Rename`, which
this page does not make). One that renamed the pack's own name away cannot take it back, since programs
keeps a name that was renamed retired, so there the pack is what has to name the app as the network does.

## Where updates come from

One of two owners says which updates wait:

- where a program fills release's role (`crosspond/release`), the networks that program follows;
- else the pack the connected node keeps, so a network founded before release existed, or one that
  never added it, updates from its app alone.

The pack stops where release starts because it says only that two codes differ, never which is
newer; release takes only a followed channel's newest release, so it knows. There the pack still
offers what the network does not run yet, to add. The old page goes from here on either network,
since no channel carries its removal.

Either way an update is put on here, by the same presses and with the reader's own right. What a
followed network sent stands in the place of the pack's code for that app (`channel.rs`
`Brought::over`), and is checked, sent and taken back as the pack's is.

The view needs no other app. It knows release by the role and never by a name: it asks programs what
fills `crosspond/release`, and asks and tells that program (crates/sdk/releaser), so a network may run a
release of its own.

## What is read, and what a refusal costs

The page is put together from five reads (`lib.rs`, `shelf.rs`):

- what the node offers, its catalog (`chain.catalog`) and the web app of its pack
  (`chain.packed`);
- what runs (programs `Roster`, `Renames`, `Roles`);
- what others sent (release `Latest`, `Follows`);
- what is planned over those three: what is scheduled, the open votes, the protocol, the clock;
- the networks whose updates come here, by name, over what others sent (`senders.rs`).

No question about its catalog stands at the node, so what it offers is read as the page opens, for
another reader and as the link to the node comes back, since a node that was updated has another
catalog. The rest are programs' answers, and those stand: the node says when one moved, and the page
also reads them after each press and as a block a change waits for passes. The clock is
asked with them. The last two reads are made of the first three, so they start once none of those is on
its way, and the page changes once both are in: an app that has just landed is not shown as one to
update between two reads.

What was read stays as it was where a later read of it is refused. One that was never read costs its
own part of the page, which a line over the list says with a Try again of its own. A press on it puts
"Reading" in the line's place until that part is in or is refused again, and where the app is a page of
its own the pane has the same line for what is planned, since the list is out of sight:

- without what the node offers, no app is there to add, and what others sent is listed and put on as
  ever. The tabs and their numbers are left out, since they would count none. A node that offers no
  app at all leaves the page the same, and says that in place of a refusal;
- without what others sent there is no update from them. Apps are added as ever;
- without what is planned the list stands and nothing is added, updated or taken back, since it may be
  scheduled already. An app whose code differs from the pack's reads "Not checked";
- without whose updates come here, an update names no network it came from, nor says that it installs by
  itself;
- without what runs nothing tells an app that runs from one to add, so there is no list, and Try again
  reads the whole page;
- without what apps may do on a node the list says so, and a press takes the line away until that is
  refused again;
- without the picked app's own part on a node the pane says so where that part would stand.

## Putting updates on

Update is one press. It brings the new code onto the network and judges it, which changes nothing
that runs, and schedules it at once where nothing more would change than the person asked for
(`Pack::is_all_that_was_asked`). Where more apps have to go along, some have to wait for another or do
not fit, or the new code does more on a node, the pane shows that and asks once more. "Update all" does
the same for every app that waits.

What the check judged holds only while the rest of the network runs the codes it was judged beside,
so the page drops a check once any of them changes, and reads them again as the update is sent.

The check starts from the apps asked for and puts their code from the node's archive
(`op.put`), save what a followed network sent, which the network holds already. It then
grows the set until nothing joins it: each need the catalog names that the network lacks, and each
app the new code calls whose live code does not meet what that code was built against, where the
pack offers another code for it. Programs call each other both ways, so most update only together.

The set is judged as the network will run it, by the judgment release's review makes
(`program::schema::judge`), over sections of the code read through the host (`blob.section`):

- the new code reads the bytes of the code it replaces as that code did (`judge::breaks`). An answer
  that gained a kind earlier readers can't read (`Change::Outgrown`) is no reason to stay behind: the
  contract gate refuses it before a pack is made, and a network founded before such a change has only
  this code to go to;
- each program the new code calls meets it: it reads each op and query the new code can send as the
  new code writes it, and answers with nothing the new code cannot read (`judge::meets`, over that
  program's `ducktape.schema` and `ducktape.answers`). That program's code is the set's where it is
  in the set, else the code scheduled for it, else its live code. One the network does not run stops the update
  only where the new code's `ducktape.requires` section says it cannot run without it
  (`judge::stops`, the rule release holds a release by); such an app the pack offers joins the set
  where the network lacks it, by the catalog's `needs`, written from the same statement;
- the network runs the protocol version the new code runs since (`ducktape.since`, `judge::since`),
  which programs asks of it again as it lands. An app that needs a newer one says so in plain words,
  and waits for the core that brings it.

An app that breaks one of these stays on the code it runs, and so does every app that needs it. Its
pane says why (`Checked::unfit`), and Try again checks it anew. It holds nothing else back: the rest is
judged again without it, and goes. Anyone may run an app of their own under any name, so the pack's app
of that name may never fit, and it must not keep a network from the updates that do. A view has no
interface to judge, and neither has the old page's removal.

### The pack's programs goes first

The judgment above says the codes fit each other. Whether a change is taken is another program's to
say: programs refuses or schedules it by the rules of the code it runs when the change is sent, never
by those of the code the pack carries. A pack is made for its own programs, so an older one can refuse
what the pack names: one built before a role name could hold a namespace refuses a chat that fills
`crosspond/messaging`.

A change that only puts new code under an app that runs, with its live params and the roles it fills,
names nothing the running programs has not taken already. A change that adds an app, or fills a role
nothing fills here, does. So where the set names something new and the programs that runs is not the
pack's, the check answers the smallest set that puts the pack's programs on: programs, and what must
update with it by the rules above. The old page's removal and the web app go beside it where they were
asked for, since an older programs takes the one and is not asked about the other. The pane offers
that, says which apps come after it (`Checked::later`), and drops the check once programs has
landed, so the next one judges them under the pack's programs. While that programs is scheduled and
has not landed, nothing is offered for them.

That first set is judged by the older programs too, so nothing in it may name what only a newer one
takes: programs calls no app that fills a role in a namespace (crates/sdk/founding/tests/updating.rs).

### Sending the set

What was judged is what lands, so every change of the set is scheduled for one block (programs
`ScheduleOver`, expecting the code it replaces), in one frame. programs says which code that is, by
who sends the change: a holder's change follows whatever is scheduled for the name, while a vote
first removes what accounts scheduled for it, so a vote is judged against, and expects, the code
without those. The block is `programs_contract::NOTICE` blocks out, and as many again for each
approval it takes, and never before a block the pack's code is already scheduled for. A vote's is
the next multiple of `NOTICE` from there: a motion is its op's bytes, block and all, so two
validators who press moments apart, neither yet seeing the other's vote, must come to one block for
their votes to count together. Each change keeps the app's live params. A role the pack's app fills
and nothing fills here is published with the roles the app fills already. A role a program of the
network's own fills stays with it, and an app the pack offers for that role is not brought by the
apps that need it (schedule-view `takes` and `lacks`).

Who sends each change is schedule-view's to say. Where any of a set needs the validators' vote, all
of it goes by the vote. A set of several apps goes as one `$bulk`, by one approval, and ends with
updates `Whole` (crates/app/updates): core keeps the frame only where programs took every change of
it, or none yet because votes are still being counted. So a set is scheduled whole or not at all, and
a refusal leaves what runs and what is scheduled as they were. The pane then lists each app whose
change was not taken with the reason programs gave for it, read from that change's own step in the
refused frame's receipt (`vote_view::Undone`). Where one of the set was scheduled for another block a
moment before, no change was refused, and `Whole` itself says who scheduled it and for which block.
It names changes of code, so the old page's removal is no part of it: one programs refuses leaves the
updates scheduled and the old page waiting as before.

Votes are counted for each change alone, so one frame can pass some of a set and only count the
rest, which `Whole` refuses. The page therefore votes for a set only where every change of it holds
the same votes: it joins the block where validators already voted for exactly these changes, all of
them alike, the one with the most votes first. Where one of them has votes the others lack, as after
a validator updated it alone, the set starts at a block none of its changes has votes for. Each vote
that joins one names the block the page read it at (vote-view `Waits`), so a change others passed while
the press was on its way counts as taken and is not voted anew. The old
page's removal is not asked about there: it goes at the block the apps go at, and where the reader's
vote for either is already in, only the other is sent.

A network runs bulks from protocol `abi::version::Version::Bulk`. Before that the page updates an app that
needs no other, and for a set says that its validators vote the protocol first, with a button to Network
settings (`ui::to_network_settings`), where that vote is: it never sends a set in parts. The old page's removal and the web app are no part of a set, and there each goes by a press
of its own once the reader has sent the app.

### Taking a change back

Take back stands in the pane of an app that is scheduled and has not landed, added or updated from
here, and cancels it with what cannot stay without it (`Pack::goes_back_with`), which the pane lists:

- with each update that goes back, the updates the pack scheduled for its block or a later one, which
  were judged with it in place;
- what names a new app that goes back as a need;
- a new app that was added only for what goes back.

Everything else stays. Adding is judged beside nothing, so what lands after an added app stays unless
it needs that app, and the old page's removal goes back alone. Where release runs, only what a
followed network sent is an update, so a change to what runs is among these only where it puts on that
code. One release scheduled by itself goes back the same way, by the vote.

A change the reader scheduled goes back by the reader, the rest by the vote. Where one vote is not
enough, each app shows how many validators voted to take it back, and their Apps pages vote for the
same cancel. A cancel takes back none of the votes cast for an update (valset's `Unvote` takes back
only its signer's own), so the pane says that they can still pass until its time.

One press sends one frame: the reader's own cancels, which go at once; then those this vote is only
counted for; then those it passes. The app whose pane it is goes last in each frame, and where the
reader scheduled it the reader's frame goes last, so the button stays until all of it is sent. Unlike
an update, a cancel names a block that is already set, so uneven votes cannot start again elsewhere,
and one set can take more than one press.

Take back cancels changes to what runs, and nothing else. What the update's votes allowed on a node
stays allowed to the app, on the code it keeps, and such a vote still being counted can still pass,
since a cancel takes back no vote. The next update needs it anyway; the validators' vote can narrow halo's
row before.

Votes for a block that has passed count for nothing, so the page reads the network again as each
block it waits on passes (`chain.heads`) and offers those apps again.

### What goes up by a vote of its own

The web app is an update like the apps, in the same list and by the same presses, but programs does not
land it. It goes up as the validators' vote on it passes (`by_vote.rs`), in the same frame as the apps,
which land at their block. So it is the reader's where the reader has a voice. It turns no app's update
into a vote and holds none back: whether apps can go together is asked of the apps alone, and its vote
goes beside them where the reader has a voice and the network runs bulks, or by a press of its own after
them. A vote stands until it passes, so it waits for no block where every vote starts level: the page
joins the vote for the same thing that is furthest along, as it read it (vote-view `Waits`), and opens one
where there is none. An app, a node or a valset too old for it lists no row for it, and the rest updates
as it did. The page asks the app what it answers (`host.methods`) before it asks, so nobody is told to
update an app that has no newer one to get.

The network's own core is not here. It is one thing for the whole network, restarts its computers and
belongs to no app, so Network settings (crates/app/network-view) updates it by a press of its own, and
"Update all" never takes it along. An app that needs a newer one says so and names that page.

### The web app

The pack also holds the web app. The node lists what its pack holds with each blob's kind
(`chain.packed`), and the page takes the one of kind `web` (valset `web::KIND`), puts it under that
kind and passes over every kind it does not know. It is an update waiting where the archive the
network serves (valset `Web`) is another, or where the network has voted for none. Its vote is
`Vote(Web)`. An open page works with programs older than itself, as an app does: a valset that cannot
read a vote that names a block is sent votes without one, or no second validator could update it.

## From the networks it follows

Each subject's newest arrival (release `Latest`) from a channel still followed (release `Follows`),
whose code is not the live code, is an update. What came from one no longer followed is left out, so
nobody puts on what a network they stopped trusting sent. release says which release is newer and
fetches an app's code as it arrives (its README), so most updates wait with their code already here.
release keeps one arrival of each app, whichever of its names a release gave it. The page reads it by
the name this network runs that app by (above), and the code it brought stands on the pack's row for
that app, whatever the pack names it.

An arrival is here (`Update::is_here`) once release holds its code and it changes the code alone. Its
pane says who sent it, by the name their link goes by (crosspond `Link`), its release and its note,
and Update and "Update all" put it on as above. release needs no right for that and holds none while
nothing is automatic.

- What is not here yet, a web app no one said go to or a fetch that failed, is fetched first
  (release `Go`), where release takes a go from the reader. "Update all" has those fetched and puts on
  what is here by one press; the next puts on what was fetched, where release does not do it by itself.
- What is being fetched is stopped, that one alone, by Stop fetching in its pane (release `Withdraw`),
  where release takes a go from the reader. It then waits for Update like any other.
- What also changes an app's own settings is not put on here, since the page keeps the live params. Its
  pane says that whoever holds the app's name does.
- What release held for review, because the new code may not fit, waits like the rest. The check
  here judges it with all that goes beside it: it goes where it fits, and where it does not the pane
  says why.

A press that sets or takes back what a network sent tells release nothing: release hears it from
programs and valset. `Whole` is the frame's last step: vote-view names each change programs refused
only where that one undid it.

release puts up no web app: once it holds the bytes, the pane and "Update all" put it to the
validators' vote here, as above, and bring nothing onto the network again. Its row goes once the vote
has passed. A core it brought is no app: Network settings shows it.

Who is followed, and whether what they send installs by itself, is one setting for the whole network, so
Network settings changes it, and a network that follows none is given the button there under the line
that says so. The page reads only the names of those followed and whether each installs by itself
(`senders.rs`), to say which updates need no press.

## An app's part on a node

An app whose code runs partly on nodes states what it asks for there (`Program::REQUIRES`, packed as
`ducktape.requires`). The picked app shows that in plain words, where it runs, and one button for
each node of the reader's that can run it, with what pressing it also allows there; for one whose
computer does not accept what the app asks for, what to change there (`crates/sdk/hosting-view`). A
running app halo has a grants row for and that runs on no node reads "Needs a node" on the shelf.

halo keeps what the network allows an app there, its grants row, which only the validators' vote
changes. Changing the code leaves the row as it was, so code that needs more would land with that part
of it not working. The page asks `hosting_view::lacks` of three codes and sends the votes that add
what is missing, halo's `ChangeGrants` and `ChangeOptional`, each naming that alone:

- **the code an app is added with.** A founding seeds halo's rows for every app its catalog offers; on
  a network founded before that the row is missing. The votes go first, read from the code just put,
  and only then is the app scheduled.
- **the code an update brings.** Wherever the update sends the votes that allow what it newly asks
  for, the pane shows it above the button (`Pack::asks_with`), also to a validator who joins a vote
  others began. It votes for nothing the check did not show, so where halo's row lost something
  since, the app stands under "Not allowed yet" once it lands. The votes go in the frame of the
  app's own change, so one approval does both, and a press that sends only the old page's removal or
  the web app carries none. They stand after the changes and `Whole` does not count them:
  halo refuses such a vote while a node the app runs on does not take the grant, and that node's
  owner must not hold up the update. The pane then says which vote was refused and why. Where the
  network runs no bulk they go first, one by one. A reader with no vote updates what they hold and
  reads that the validators' vote has yet to allow the rest.
- **the code that runs.** An app that lacks something stands under "Not allowed yet" with one button,
  Allow, which sends the votes (`nodes.rs`). It is there for a network that updated before its page
  knew this, for one whose release channel set the code, and for votes still being counted when the
  code landed.

Nobody can agree to what is not said to them, so where the code asks for a grant this page is too old
to name, the page sends no vote for that app, whichever of the three codes it is, and says so where
the button would stand (`Row::votes`, `Row::unnamed`). The app is added or updated all the same, and
stands under "Not allowed yet" until a newer page allows it.

The lanes that part of an app answers on need no vote: its code opens them itself once a node runs it
(`halo_contract::placed_opens`).

## By the keys and by ear

The list is one Tab stop (`design::composite`): an arrow picks the next app and its pane follows
beside the list, so the next Tab is the pane's own act. Where the page covers the list an arrow
only moves and Enter opens: the keys go to the page's Back, and Back gives them to the list, at the app it left. A row is named by its app and describes itself by its state
and its words, and a search says how many apps it leaves.

A press says what was sent as it is taken (`Apps::sent`), since the pane that then changes may be out
of sight, and what it was refused for is an alert. What a check found is the pane's own line, said as
it comes. A code is drawn whole, and a press on it copies it (`design::value_to_copy`).

## What the pane says

The pane leads with the app's name, how it stands and its id. On a page of its own, on a phone or where
the list and the pane do not both fit, the page's head says the name and the id, so there the pane leads
with how the app stands.

Nobody decides anything by a hash, so the codes, where the new one comes from, the block a change
lands at and release's reason for holding one stand behind one closed row, Code, at the pane's foot.

When a change lands is said as a time of day (`view::block_clock`): the time of the tip the node
applied last (`chain.status`) and the blocks still to go at the network's block time. It is worked out as the page
reads the network and not followed block by block, so the page redraws only where something it shows
changed.

A change's block is the first it can land in: programs keeps it scheduled past that block while the
network has not prepared its code, or while an earlier change of the same app still waits (programs'
README). Such a change stays on the page, is not offered again and can still be taken back, and the
pane says "once the network is ready for it" in place of a time. Changes scheduled for one block
then land each by itself, and the page hears each as programs' answers move.

What a press was refused for stands in the pane it was pressed in, and not on the app picked next.
What "Update all" could not have fetched is about no one app, so it stands over the list. Both stay
while no account is told, and go once another account is here, with the page as it was read for the last
one and with what is left of a press under way, so nobody signs the rest of what another began.
