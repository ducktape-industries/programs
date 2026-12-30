# node-view

What every view shares is in [Writing a view](../../sdk/view/README.md).

Nodes is laid out as Compute is: the list beside the one picked where both fit; under a finger and
where they do not (`design::one_page`), the list as the root page and the one picked as its own page
with Back (the phone's own Back too), which takes the keys and gives them back to its row. The page
header names the view, how many validators are in sync, the residents and the block.

The view rides halo, the program of a network's computers, and is about computers alone. What the whole
network agrees on is in Network settings, a screen of Operations (crates/app/network-view), which valset
carries and which shows the votes that are open, and the network's pane says so. What the computers run
and what is new for them is in Software (crates/app/software-view).

What the connected node tells of itself and its network is asked by the names of `node_wire::tells`,
over the app's `chain.ask` (view-wire's README, "The network"), so a thing a node learns to tell needs
only this view. A node or an app too old for one refuses it `unknown_request`, and a node that does not
tell this reader, as at an address that shows a visitor less, `unauthorized`. Either stands
(`host::stands`): the page says in one line that the node does not report what it would have told, with no
Try again, which would be answered the same.

## The list

The network first (its chain id, Connected or Not live, the block, the block time
and an epoch meter), then the reader's own computers, Validators and Residents with their counts, and last
every other computer. Each computer is one row, whatever it is to the network and however many keys it has: the
node on it and its halo may each have one, and halo says that the two are one computer's (`Beside`). The reader's
own stands under Your computers alone, with its seat said there, and the two groups are then named Other
validators and Other residents, so that what they count is what they list. Whose a member is, is read and kept
with the members (`queries::Listed`), so a row stands in its place from the first draw. A
member's row says its key, its state (In sync, N behind, Quiet, or Doesn't sign for a
resident), this node, where it is reached, the newest block it signed as the node tells it
(`tells::Network`), the path to it as the node has it for every member (`tells::Traffic`), and who operates
it or that its key is on no account; this node's row carries a Storage meter of its disk. Who operates a computer
is its owner in halo. Where it has none, or its owner is the account of the computer itself or of a program, it is
whoever manages the account its key is on (`Nodes::who_operates`, `src/others.rs`). A node the app
is connected to may follow the network without being a member: it has no row among them, and its page (`here`) shows
its storage and traffic all the same, says that it isn't a member and offers no vote on it. On a phone the network's height,
block time, epoch and validators in sync come first. Rows are buttons; beside its pane the one shown
reads as toggled.

No row moves as what it says is read. The rows come once the members, the status and the votes are each
answered or refused, and the members once the reader's own computers are too, since those stand over them
however many they are (`Nodes::reads_the_readers`). From then on every line of a row stands, empty until it is
read, and so does the room of the disk's meter, which goes only where the disk can't be told. The same holds
beside the list: a block of a pane comes once the ones above it are answered.

### Your computers

Above the members stand the reader's own computers (halo's `NodesOf`) and those that ask to be theirs
(`Asking`), read by hosting-view's `computers`. A row says the name the computer's account has, or the
short form of its key while it has none, which one is this computer, and how many things run on it. It
does not say whether the computer is reachable, since nothing on chain does. A computer set up anew
comes with a new key under its old name, so where two of the rows share a name each says its key and
the day it joined, as every computer's page does. That page says the key's fingerprint too, on a phone in
its header, since the app names a computer by it where it asks for the reader's yes, and has no name for
one. One that is a validator or a resident too says so there, with
how far its vote is and, where it is this node, the meter of its disk.

A computer's page begins with one switch, whether anyone in the network can use the computer
(`for_everyone` in `src/ui/computers.rs`, halo's `OpenMachine`). While it is on, every program there answers
everyone, and so does each one switched on later. While it is off, each answers whom its owner named, and those
lists stand untouched under an open computer until it closes again. Work that names no computer, such as an
agent's AI calls, goes only where the network says, whoever a program answers, since whoever does that work reads
it and could answer it falsely. So the same press asks the network for it (halo's `SendWork`), and the page says
how far that is, with a press that asks again where no vote is open.

Under that stands what it runs (`runs`): a switch for each program whose own code says that accounts ask it there
(`Program::ON_A_COMPUTER`, `works_for`). Its title and its sentence come from there too, so this view names no
program. On puts the program on the computer and off takes it off (halo's `Place`, `Unplace`): there is no yes
beside it, and what a program does there is on the card the app shows before the owner's key signs. Once on, a row
says whom the program answers, its owner alone at first, and what it can do there. Change (`src/whom.rs`) ticks
the reader's agents, those let in already and whoever is found by name (`src/ui/picking.rs`), or everyone. Who
manages an agent decides nothing about it: a team that manages itself is let in by name like any other. An agent
that is left out asks the owner by itself as soon as it needs the computer, and their yes puts it on this list.

After an update a program may ask for more than it does there. It goes on without that, or stands still where its new
code needs it, and the row says which, with one press that lets it. That press brings the network's vote too
where it passes with the reader's alone, and else the row says what waits for the network (`waits`). What a
program can do without and would share with nobody else there (halo's `placing` leaves it out, as the servers
inside a computer) is not asked for here: whatever needs it asks for it.

A program whose work only the network gives, or that nobody calls, has no switch to put it there. Those are one
folded row under the switches, which opens in place: each with its name, its sentence and how many computers run it
now, and a press opens it in Software, whose page of an app says where it runs and runs it on one of the reader's.
Once one stands on the computer it has a row like the others, whose switch takes it off. That row stays where it
was pressed until the page is left or opened again (`Owned::keeps_the_row_of`), and its switch puts the program
back: a row that left at the press would bring the next one's switch under the same finger. A program whose code
says nothing yet goes by its id, and one whose code has no part on a node any more is left out, whatever row halo
still keeps for it.
Where the computer told halo why it cannot do something a program needs, its words stand in place of
the switch. A computer tells which grants it takes before it tells why not the others, so a page opened
in between, as the one of a computer that has just arrived is, says that it has not said why.

A press takes every press of the page out of reach until what it changed is read (`cx.once_read_anew`), so
none is offered on what no longer stands. A vote waits so too. The switch pressed moves only once its
reader has nothing left to approve (`Host::under_way`): while the app asks them, and where they decline, it
stands as it stood. Nothing here says that they declined, whether it was a switch, a vote or a storage
(`Undone::is_declined`). Why the network refused a press stands under the switch or the button it was
(`Refused::switch`), so it says of itself what was refused.

Under those switches stands how much of the computer the network may use (`src/ui/limits.rs`): the owner's word in
halo (`LimitUse`), which the computer's halo holds everything it starts there to, all of it together. Nothing is
limited until they say so, and the page says that beside the most there is as the computer is set up (`Lent`'s
`most`), which is less than the computer has where its system holds the halo to less. Set a limit asks in the
page's place for as many of CPUs, memory and disk as `most` names (disk alone on a Mac), each beside the most there
is; an empty one is no limit, and one nobody changed goes back as it stood, to the byte (`src/limits.rs`). A
gigabyte is 2^30 bytes, as in Compute. A computer whose release knows no limits yet says to update it, and one that
can be held to nothing, since it starts no program, has no such section. Where the program that runs builds here
(the role `runner`) runs on the computer, a press opens its screen, which shows what they use of it.

Where the computer got no account of its own its page says why (`Writes`).

Where the computer has a seat, or is this node, a line over the switches says which and opens what its node
keeps: the page of a member or of this node, below, from which Back leads to the switches. Whose votes nobody is
asked for is said under that line.

Remove takes the computer out of the network whole (halo's `TakeOut`), from any device its owner signs on,
and its question says what goes with it (`Seat`): the vote of one that votes, and that a copy of the
network stays on one that keeps it. The only validator has a sentence in the place of the press, since
valset refuses to lose it. A computer that asks is taken (`Claim`) or turned away (`Unlist`). A name is
whatever a computer calls itself, so its row and its page show its key in the short form its own terminal
prints, and the page asks to compare the two. The computer the reader is at asks with no key to compare,
since no terminal stands beside it. Neither that press nor the line
starts anything there, and both pages say so: the computer's own page then stands open with its switches.

Once Remove or Turn away is done the page closes. One whose computer left otherwise says so, as any key's does.

Add a computer (`src/computers.rs`) makes one line to paste on the other computer. Until the line is there
the page has only its title, for a full node what one is, and that the line is being made, or why it could
not be and that a computer with the app needs none. What to do with the line, how often it works, whose the
computer that
runs it becomes and the way to a full node come with it: whose that computer becomes only the line's own
answer says, and nothing that stands is pushed down. The line is an invite this
device made (`invite.device`), kept on identity as one for a computer (`InviteNode`), so whichever
computer runs the line first is the reader's at once and no person comes in by it. Nothing of it is this
page's alone: `ducktape invite-computer` makes the same line, and whoever sends `InviteNode` with no key of
their own, as an agent does, is answered a whole one, whose computer then asks its owner here. Where the app
can make no invite (`invite_unsupported`), as in a browser, the page takes such a line itself, says that its
computer will ask, and opens the one that does. The line holds the
invite's secret, so it stays in this view's memory alone: reopened, the page shows the same line, and a
restart forgets it, though the invite stands among the reader's invites until it is used or withdrawn.
On a network whose halo names no server that leads a computer to it, the line brings one in only from the same
Wi-Fi or a private network, which the page says beside it, with the vote that names a server below (meeting-view).
Only an app knows where a computer of the network is, so in a browser the page says there to make the line in one,
and makes it itself once a server is named. An app or a node from before invites said that makes one that leads nobody:
it is not submitted, and the page says what to update. A full node joins by no such line, so the page then says what
that waits for in place of the way to one.
The computer that comes while the page is open opens by itself. The line for a full node also carries a
node's invite (`invite.create`), by which the network takes it as a member; its own halo uses the first
one, so a full node is one of the reader's computers too. Only an app beside a validator's node is given
one, which no view can tell before the press, so the words over it say so; it is asked for first, and a
refusal leaves no invite behind. An app that makes none (`invite_unsupported`) makes none on another try
either, so the page then says where to add the full node, with the app's own reason, and offers no Try
again. Any other refusal does. An older app says that code of a failure that may pass too: its reason, which
stands there, names the failure, and the same way in asks anew.

### Other computers

Under the members stands every computer that halo lists and that is neither one of them nor the reader's
(`src/others.rs`): others lend theirs to the network too, and anybody may see which, whose and for what. halo lists
them by key, any key may list itself, and there may be many, so they are read a page at a time (`Paged`) with
Show more under them. What stands elsewhere in the list is left out of the rows read, not of the question, so a
page may bring fewer rows than it asks. The heading counts them once all are read. A row says the name of the
account its key is on, or the short form of the key while it is on none, who operates it, or whose it asks to
be, or that it is nobody's yet, and its key, since a computer calls itself what it likes.

The page of a computer that is not the reader's says the same, with its key to copy, and what it runs: each
program that halo has standing there (`Does`), with its name and its sentence as its code states them, whom it
answers there, and why it does not run where it does not (hosting-view's `seen`). Where only a program of the
network or the computer's own account may call it there, it says that it is for the network itself; a person
or an agent whose account the computer's key is on is named like any other. A press opens the program in
Software. Nothing on it can be changed, since only its owner may. What a member runs stands under its page the
same way.

## The network

Height (with the epoch and when the next starts), Save interval (the mean of the newest blocks'
measured intervals), Transactions per second over them, and Validators in sync: all of now, whatever
window History shows. History
reads lightweight `chain.facts` pages for block intervals, transactions per block and per second.
The window starts with the network's epoch length, includes a predecessor when available, and is
navigable with Older, Newer and Latest, which stay where they are, whatever blocks the line under them
names, and are off where they lead nowhere. A
press steps from the window asked for, so pressing one again and again goes on. The window drawn stands,
named by its own blocks and with a bar running over it, until the one asked for is read; Latest needs no
read. A window that was refused says so in the charts' place, also while Try again reads it. The
page-size wire field is `u32`; a larger epoch is browsed in representable pages, not silently treated as
retained history.
The charts are the design charts Compute draws, on a block-height axis: a value now, the peak (or
the value at the block pointed at), a 0/half/top grid, a dashed cadence line named under the plot,
and a pointer that picks one block on every chart. One pick (`History::picked`) marks the charts, fills
the row under them with its full timestamp and measurements, which Previous and Next step on
from, and chooses the block whose processing is listed. It lasts as the pointer leaves the plot and
goes with a press on Latest, with another window, or as the block leaves the window. With none picked
the charts say their peaks and the row the window's last block. Until the first range is read each chart
stands as a faint frame in its place.

The heart by the network's name beats once for each block, its height rolls to the next, and a strip
of the newest 26 intervals slides on by one (`ui/pulse.rs`), its frame standing before they are read and
whatever window History shows. Nothing moves between blocks.

An interval requires consecutive heights, matching ancestry and strictly increasing timestamps.
Missing facts or an unknown interval are not zero throughput and are shaded on the charts; a
measured empty block can have zero throughput.

Finalized-head events refresh node status, validator observations, every member's path, storage, the
latest history window, while this node's pane is open its traffic, and while the network lists a
storage what this node let go of. A window that follows the tip asks for the blocks it does not hold,
since those it holds are final. Historical windows stay put.
All of it is read for the page alone: hidden, it follows no head and asks its node nothing, and drawn
again it reads everything anew (`Nodes::drawn`). What each head reads is asked on `Host::at_heads`, so a
refusal that stands is asked once a visit, and again once heads come after a silence, since the node may be
a newer one by then. Any other refusal is asked again at the next head. An older window comes of a press,
which asks the node whatever it refused before.
A live facts read finishes before a newer head is fetched, keeping the last completed range visible
while updating. Leaving an older window cancels its read rather than waiting for it. What each head
reads again has no Refresh of its own: a press would change nothing.
Stream failure or completion is explicit. There is no clock subscription or inferred silence
threshold.

When the app connects to another network everything the view holds is made anew except what
`network_changed` (`watch.rs`) names: what is picked, the route, the chain and the names of accounts.
A read of the last network then has nowhere to land, a vote that waits for its second press is gone,
and the votes left of a press are not sent.

The blocks the connected node was slow to apply (`tells::SlowBlocks`) are drawn as phase-stacked
columns in the Processing chart. The picked block's timing,
slowest transaction and slowest commit step are listed under the charts, and with none picked one line
asks for a pick. Its age at delivery and
preceding commands are outside processing; proposer/history durations are already within recording
and are not stacked again. Inconsistent phase sums are not drawn as valid stacks. Only slow blocks
are remembered, locally and since the node started; missing records are neither zero processing
nor proof a block was fast, and no overall processing percentiles are inferred. A node that does not
report them, or a refused range, leaves facts-derived history available and is said in the chart's place.

A row of the list is named by its key or the network's name and describes itself by its state, so a
person who doesn't see the dots hears which node is behind. A row of a table is read with the name of
each value beside it, the columns a phone leaves out among them. A vote that asks first does so at the
top of the page: the keys go to its Not now and back to what was pressed once it is answered, and
what it did is said.

### Storage

Between Height and History, where the network's `blobs` takes storages (an older one refuses
`Storages`, and there is no block): where the contents of its files are. The rows come from
`Storages` and are read again as they change; the amounts come from `Stowage`, which is the
connected node's own word, so it is asked again at each new head while the network lists a storage,
and never recorded as a read. Another node may have let go of more or less, so what one said goes as
the app connects to the next.

- With no storage it says what one is. Add storage is for whoever can bring one about: a reader whose key
  votes, who votes for it, and one with a computer of their own, who has those who vote asked (`cannot_add`).
  One with neither reads that a computer comes first, and where nobody can be asked, since each validator
  votes with its node's own key, that it takes a vote. While blocks of a program still read what a storage
  would take (`Readers`), Add storage waits and the program to update first is named.
- With storages: In storage (what this node let go of) and Not moved yet (what it still has), then a
  row for each: Taking files, Has every file, Stopped with its reason, or Giving files back after the
  rule went back to Never. A storage has every file once this node was told so of each one and the
  pass over the files from before the first storage ended (`Stowing::Done`). One storage alone says
  that losing it loses the files.
- A storage the network has yet to list stands under them for everybody, with how its vote does and whom it
  waits for in vote-view's words (`Asking`, `ui::stands`). One that everybody declined is shown to whoever
  set its place alone, for that still stands: Ask again asks for it once more, in words that say how things
  are by then, and Don't add it drops the place and stops its program. A computer whose place is asked for
  is not offered for another storage, and its name is taken (`has_storage_named`): `List` puts a storage in
  the place of the one of its name, so where another got the name of a declined one, Ask again is gone and
  it says why.
- A storage's computer goes by the name the list of the reader's computers has for it, and by its key
  where it has none there or two go by one, so the rows wait for that list.
- When validators delete a file is Never, or once a number of storages have it, up to those listed. It is
  the voters' to change, and any other reader reads how it is. Never asks first, with what this node fetches
  and the room it has.

Each press of the block opens a page in its place or closes one, so what was pressed is drawn no more
and the keys follow (`keys_follow`): to the Back of a storage's page, to the first field of the form,
to Cancel of a question, and back to what opened it. A question is said as its page opens. Its amounts
move with every block, so what is drawn of them is never live. A field that keeps the form from being
sent takes the keys, and why is said under it.

Add storage asks any program that offers itself to `blobs` (`Offers`) for its form (`storage_words`), so a
kind someone publishes later shows here with no change to this view. It opens on the first of the reader's
nodes that can run it, and on the first of all where none can, with why. One press brings the reader's yes
to what the program asks for on the picked node of theirs, which the form says over it, runs it there where
it does not run yet, sets its place, waits until the node wrote, read and deleted a file there, and only
then votes `List`, and `Copies` where the rule changes. For a reader with no vote it has the voters asked
instead (valset's `Ask`): the form says whom before the press, the ask says what it brings and who runs it
(`words::asks_to_add`), and `Copies` is not among it, so nothing leaves a validator by it. An app whose code
asks for more than the network has let it is updated in Software first, since only a vote lets it. A place
that fails, or a `List` or an ask that is refused, says why in the form; leaving the form then drops every
place it had set and stops what it had started. Once `List` is cast or asked for the form is over: the place
stays while the votes gather or where no answer tells what became of it, places tried on another node or
kind before it are taken back, and a `Copies` that fails shows as what the vote did. A place the chain
keeps, as the network lists it, is never stopped. A secret field is sealed to that node's key and never read
back: left empty, it stays as it was. A node has one place of each kind.

A row opens its storage: what it has and lacks, its settings, Change settings and Try again for the
account that set it, and Take out for a voter. Taking one out says how much only it may have (what
this node let go of and no other listed storage was said to have), and lowers the rule where fewer
storages are left, after `Unlist`, so no file is deleted on the word of the one that leaves.

## This node

A `host.route` of `here` opens this pane, as soon as the node's status has landed. Until then a phone
shows this node's own page (`Screen::Here`), which says why where the status is refused. `node/<a key in hex>`
opens the page of the computer that key is of, its node's key or its halo's, as a press on its row does
(vote-view's `ui::unasked` links there): the reader's own with its switches, a member's, any other's, or, where
halo lists no such key and valset seats none, that no computer here has it. `add` opens Add a computer, once an account
reads; Account links there.

`this-computer` opens the page of the computer the app runs on, where its programs are switched and what
its owner allows there, as soon as that computer is read as one of the reader's or as one that asks to
be. Until then the list stands with their computers and Add a computer. `MENUS` puts this page in the
app's own Settings, beside the switch of this computer's halo, and `PLACES` names it for search and for older
apps. `PLACES` names `here` and `add` too, so a link to either reads as `This node` or `Add a computer`.

A route waits for what it opens (`Led`) until something else is opened. One that names nothing here shows the
list and is said over it (`Visits::follow_links`).

The page opened is one visit of the window's history (`Nodes::name_the_page`), a route that waits
included: on a phone Back from a page a link opened leaves for where the link was pressed, and the list is
the button beside its title. A question over the page, or a page of the storages, is the view's own to
leave (`Nodes::pops`). Beside the list a pick only renames the visit that stands.

Disk, Blob store, Program state and Growth, then the votes on it, Network, what the computer runs unless it is
the reader's, and Storage, each once the ones above it are answered. Storage is last because the node may take
long to count for it, and nothing that stands moves as that count lands. Storage reads
`tells::Storage`: the filesystem's total, free and available bytes and the workspace's allocated
bytes (physical), the blob store's live, dead and large-blob bytes, and program state's logical keys
and bytes per namespace, paged. The node has to count two of these, the namespaces and, file by
file, the workspace's bytes, so the view asks for both only as this pane opens, on Count again and on
paging, and again at the next head where a count was refused for now or its node changed. It says when and
at which block they were counted. Until a count has landed Storage is its title and the shapes of the rest. A
refused count says why there, with a press that asks again, under the blob store, which needs none. Every other
head, and the meter in the list, asks for the disk's and the blob store's figures alone. Growth is the change between this session's first
and newest observations of the same node; a rate an hour and the forecast at that rate are said once
the two are an hour apart, since a few seconds of writes say nothing of a day. One
observation shows no growth and none is invented. Network reads `tells::Traffic` as the view
opens and at each new head while this pane is open: Peers and Lanes each page on their
own cursor, with the node's blob transfer and HTTP outcome counts under Lanes. Out and In beside a
peer are its payload across every lane, as its own page has them. It asks for no service rows: halos send
egress, so a node has none to count. Counts are cumulative since the node started. A peer's
connection path is shown apart from its newest signed height, so signature lag is not read as lost
connectivity. A host or node without either method shows it as unreported, not zero.

Under its key and address stand its newest block with that block's hash, the state root it computed at it,
the version of the contract it speaks and the day the network was founded, all from the node's status,
so two people can compare what their nodes hold. A press copies a hash whole. The app's node menu says
only whether the node answers and leads here for these.

## Another member

What the connected node hears of it: the newest block it signed and how far behind the newest, the
path to it, and the payload out and in across its lanes, with a note that
a node reports its disk and history only to a client connected to it. It ends with what the
computer runs (Other computers, above), unless it is the reader's, whose own page says it.

A reader whose key votes for a validator (valset `Voices`) has Promote, or Demote and Remove, on each
member's page, this node's too. The only validator has neither, since valset refuses to leave a network with
none, and says so in their place. A press joins the vote already open for the same thing (valset `Waiting`)
and names the block it was read at (vote-view `Waits`), so where others passed it meanwhile the page says so
and nothing opens anew. One that brings the last vote it needs asks first, and so does one that leaves
two to five validators: it says in vote-view's words (`stops_with`) when a network of so few stops. The
outcome shows on the page it was pressed on. No press is offered before the votes are read and it is known
whether anybody is asked for this computer's, since what is said of that stands above the presses. Where
valset refuses to read the votes the page says why. A vote whose answer never came is in doubt until the last
block that could carry it has passed, and is then told as that block leaves it
(`Host::ended`). A role vote, as a storage's are, shows the operation's own result, a refusal included even
when the vote passed. Remove is one too: halo's `TakeOut`, which takes the computer out of the network whole,
off halo's list with what ran on it as well as out of valset's members. One that valset keeps for the next
epoch, since validators changed a moment before, says that the change follows by itself.

### A computer that needs no vote

A computer that follows the network keeps a full copy of it, and that is all it has to do: a second or third
validator makes the network stop more often, not less. So Promote is not the next step on its page while
valset's `Candidates` counts fewer computers than are enough. The page says that nothing more is needed of the
computer, how many could validate together and how many it takes. Promote anyway is there for whoever wants
it, and asks first what a vote that leaves two to five validators always asks; where no vote for the computer
can pass now, the reason stands in its place. Once somebody has voted for the computer the page is as below.
The view counts nothing itself, and where valset is from before `Candidates` it offers every resident as it
always did.

Once there are enough, the network's own pane says so to a reader who votes (`ui/together.rs`): why, and that
all that are to be validators have to be on before the first vote. valset counts every computer that caught up
once, those that have been off for months too, so beside its count the pane says how many of them the connected
node reaches now, and nothing where that node can't tell of each. Where the network can have no more validators
yet, since no memory limit is voted, that stands in place of both, with the way to Network settings.

### A computer voted in

valset gives no computer a seat on votes alone: that computer's own node has to say, after the votes, that it
is on and has caught up (the [valset guide](../../system/valset/README.md)). So before the vote its page says
what valset tells of it (`Seating`, read for the member shown): the block at which it last said so, whether
it answered the vote that is open, or why no vote for it can pass now, and then Promote is not offered. A
valset from before `Seating` says nothing and takes the vote as it always did.

Once the votes are in, Promote gives way to a line that the computer is waited for, for as long as that takes,
with the network running on as before. Take back my approval (`Unvote`) is there for whoever cast one of the
votes, and ends the wait.

### Whose votes nobody is asked for

valset asks for a vote at the person who manages the account a validator's key is on. A computer that joined
by invite has its key on none, so nobody is asked, and a vote that needs it stands still. Its page says so
to everyone and gives a reader with an account the steps to take its votes on (`taking.rs`), whoever they
are: what proves that the computer is theirs is what its own key signs there.

1. Approve for it from now on makes a program account the reader manages, named after the computer (identity
   `CreateAgent`), which identity tells as a computer's once the key is on it. One they made for it
   before is taken up again, so a page left halfway goes on.
2. The page shows the command to run on that computer (`ducktape wallet consent --node-key --account N`)
   and a field for what it prints: the node's consent to come onto that account. Text around it and broken
   lines are read past. What another computer signed, or for another account, is told on the field and
   sent nowhere.
3. The second press puts the key on the account (identity `AddKey`), then has valset ask for the votes that
   are open already (`TellAsked`), as an op of its own: a valset from before a voter could send it refuses
   it, the votes are taken on all the same, and the page says that they are asked from the next vote on.

For a resident a reader who votes is told beside Promote that nobody will be asked for its votes until
someone takes them on, unless it needs no vote. A computer whose key is on an account already has no such
steps, whoever that account is.

`tells::Traffic` cannot be asked for one peer, so `peers.rs` reads its peers to the last page at every
head, for the paths the list shows, and its lanes to the last page as the view opens and while any
member's pane is open, for the sums. Neither depends on the page the table shows.

## What draws again

Each thing read of the node is an entity that asks for itself and is heard by the parts that read it,
so an answer draws those parts and one that moves nothing they show draws none:

| Read | Entity | Drawn by |
| --- | --- | --- |
| Status and the members' votes, each head | `Tip` | the list, the network's figures, a member's pane |
| The newest blocks, each head | `Blocks`, `Nodes::newest` | the figures, the strip, the charts while they show them |
| An older window of blocks, once | `Blocks`, one each window | the charts while they show it |
| Which window is shown, what is picked in it | `History` | the charts |
| Every member's path and payload, each head | `Peers` | the list, a member's pane, the table's Out and In |
| The table's page, each head while its pane is open | `Traffic` | the table |
| Disk and state, each head | `Storage` | this node's pane, a storage's page by the room left, and this node's row by the whole percent or that it is refused |
| What this node let go of, each head while the network lists a storage | `Stowed` | the Storage block and its pages |
| Members, names, the votes open, the other computers and the one shown, and the storages, when their programs write | the root | every part |

In the list a row is drawn again only when its own words move. An older window of blocks reads nothing
at a head, and the charts that show it rest. The page's header, which says
the block, is drawn with every frame.
