# network-view

What the validators decide for a whole network, on two screens of one view that rides valset:
**Operations**, the votes that are open now, and **Network settings**, everything the network has one
value of. Software (crates/app/software-view) is what it runs and what is new for it, and Nodes
(crates/app/node-view) its computers.

It is carried by valset on purpose. The page shows the validators what they are asked to agree to, so only
the validators' vote may change the page. An app's name can be held by an account, and an account that
could change this page could hide a vote from those who would refuse it.

Nobody votes here. Anyone with an account starts a vote (valset `Ask`), and each validator's person
answers a request in Approvals, wherever they are. A press on this page asks, and says so.

## The two screens

The view's own door opens Operations. The settings are a place inside it (route `settings`), which `MENUS`
puts on the network's page in the app's own Settings and `PLACES` names for search and for older apps. Each
screen's header leads to the other, a press inside the view, since a pane brought to the front by hand stands
where it stood and only a link carries a route.
The screen, the setting and the vote a reader opened are kept: new code of the view, or a node heard again after
a silence, leaves them there, also where the vote is over by then. A vote that only stands beside the list is
not kept.
The view tells the app which page is open (`cx.set_showing` with `Operations::address`, empty for the votes
themselves). The app keeps what a closed pane held under that page, so only a link to a vote opens on it again,
never the view's own door, and a view that starts again is handed the page as a link. No page is an item
(`AnswerItem` with nothing), so none that was opened is a row on the Desk.

| Route | Opens |
| --- | --- |
| `vote/<id>` | that vote; `id` is the sha256 of its motion's bytes in hex, as valset links it |
| `settings` | the settings |
| `settings/<setting>` | that setting, by its key (`Setting::key`) |
| `here` | the settings, with a button that opens this computer in Nodes: older apps send it, and the app opens a link by a person's press only |

A vote or a setting on a page of its own is a visit of the window's history, named by the same address: Back from
one a link opened leaves for where the link was pressed, and its list is the button beside its title. Beside
the list a picked row, and the other screen's button, only rename the visit that stands.

Each list is one Tab stop: an arrow shows the next row beside it, and where the two do not fit, on a
phone or in large letters, Enter opens it on a page of its own and Back returns to its row. The head of that
page names the setting, once. What a vote does can take more than a head holds, so the head says that it is
a vote and the page says what it does, whole. A row is read
by its name, its value and its note. A setting's name always stands whole: its value is a word or two
(`values::in_short`), goes under the name where the row has no room beside it, and is said in full in the
pane. A press turns, alone, until the page has read what came of it (`Operations::shows_what_came`), so the
vote it started stands in its place and it is never there to be pressed twice. What it sent is told then
(`design::Results`), and an entry that is no value says why and gives its field the keys. What the reader
declines on the app's card leaves the page as it stood.

What a reader started goes on while the app tells no account for a moment, and ends as another account or
network comes (`view::Whose`). One whose answer never came is told as the last block that could carry it
leaves it (`Host::ended`).

## Operations

A row for each open vote (vote-view `open::read`), those that wait for the reader first: what it does, who
asked for it and how many agreed. A vote that ended is gone from the list, and a link to it says what became
of it (`passed.rs`): when it passed, who asked for it, what it was for, and each thing that was left out with
the reason. valset says which part its program refused and which programs were left out (`Query::Passed`),
and programs why, and which change it took never landed (`Unlanded`), read from the newest back to the vote;
a program left out with no reason to read is named all the same. How much of the vote was done is valset's
`Passed::done`, asked once those that never landed are among what was left out. A vote that was taken back,
or that passed before valset kept this, reads only that it is over.

What a vote does is said in the page's own words (`words.rs`), the ones Software uses, with the value it
sets. What only the network can tell is asked of it as the page is read (`votes.rs`): a role program's op is
worded by the program that fills the role (`program.describe` over the code it runs), never by words this
view was built with. A scheduled change is said by what it does (programs' `Op::doings`, which valset's own
request is worded by too): an update where the name runs, an app added where it does not, removed or renamed,
with a line of its own for the roles the app fills from then on. A title always says how much more the vote
does ("with 2 other changes"), and the pane has a line for each, because anyone may ask with a note that
leaves something out. So the note stands under who wrote it.
A vote of a kind the page is too old to read says that, and to update Operations before approving it.

Beside that the pane says who agreed, who was asked, who declined, who was not asked and whom nobody can
be asked for, each validator by its person. A validator whose key is on no account has no person to ask: the
pane says so in a line of its own and leads to that computer's page in Nodes, where whoever runs it takes
its votes on (vote-view `ui::unasked`). It offers:

- *Open Approvals*, which opens the request that waits for the reader.
- *Ask for approval*, for a vote cast before anyone was asked, and *Ask them again*, once somebody
  declined and nobody is left to answer.
- *Take back my approval* (`Unvote`), for the reader's own.
- a command to run on each validator's own computer, for a vote that speaks for what that computer runs
  (`Motion::UpgradeVouched`), which nobody answering a request has looked at.

A computer voted in to be a validator takes its seat once its own node answers that it is on and has caught
up (the [valset guide](../../system/valset/README.md)). Until then its vote stands here as passed and waiting
for the computer, asks nobody more, and can still be taken back. A vote that leaves two to five validators
says, in vote-view's words (`stops_with`), when a network of so few stops.

There is no press against a vote: valset has none, and leaving one alone keeps the network as it is, which
the pane says.

## Network settings

`setting.rs` holds the settings, each with its group and the words under it, `values.rs` what each is now
and what a vote would make it:

| Group | Setting | What says it now | What changes it |
| --- | --- | --- | --- |
| Who joins and reads | New computers | valset `Door` | `Door` |
| | Computer limit | valset `MemberCap` | `MemberCap` |
| | Reading | valset `QueryPolicy` | `Queries` |
| | Short link | halo `OpensByLink`, `Coordinators`, valset `Speaks` | halo `OpenByLink` |
| How it runs | Save interval | valset `BlockTime`, else the node's status | `BlockTime` |
| | Work limits | valset `Limits` | `Limits` |
| | Preparing updates | valset `PreparationMemory` | `PreparationMemory` |
| | Web access | egress `Servers`, `ServingPage` | egress `Servers`, halo `Optional` |
| New versions | Updates from | release `Follows`, `Followable`, `Wanted`, crosspond `Reaching` | release's own ops and crosspond `Seek`, below |
| How it looks | Logo | the `profile` trait's `Entries` | its `Set` and `Clear` (crates/sdk/logo-view) |

A block a setting changes in is said as the time it comes, which each head corrects once it is a minute off
(`BlockClock::heard`). No row moves as that block passes, so the page asks valset anew once it hears of a
block that an answer it holds calls yet to come (`Network::blocks_to_come`), whatever the tip was when it
read.

Updates from and Web access stand only where the network runs release and egress, Logo where a program
fills the role `profile`, and all three are, like Short link, read only while the settings are shown. A valset too old to answer `Door` gives both presses, open and
shut. A setting whose rules have not begun (`MemberCap` and `BlockTime` with `Version::Growth`, `Limits`
with `Version::Limits`, `PreparationMemory` with `Version::Prepared`, `Queries` with `Version::Closed`) shows what holds now and that it waits
for the new rules, which are asked for in Software. Each program is read by itself, so one that refuses
costs its own row alone. One that is slow costs the rows after it too, until it answers: a row stands only
once every row before it does (`Operations::listed`), so none pushes down what a reader already reads.

Reading shows two choices of valset's three: *Anyone* is `Signed` or `Open`, since a key keeps nobody
out, and *Only people here* is `Closed`. Its press moves between those two, from *Only people here* to
`Signed`, and a vote between `Signed` and `Open`, which `ducktape vote queries` starts, reads as such.
Where only people here read, New computers stands at *By invite* with no press, as valset refuses to open
that door.

A setting with a vote open says *Waiting for approval*, and its pane shows that vote above the entry, in the shape
Software shows one in (vote-view `ui`). The entry stays, under *Propose something else*, else anyone's odd
proposal would keep the others from making one: two values may stand in two votes, and each is asked for by
itself. An entry for exactly what is open starts nothing and says that the vote is open, since asking again
sends every request anew.

### Short link

Whether the network's own link opens it from anywhere (`link.rs`), which the network chooses for itself,
since a server then keeps something of it for whoever has the link:

- On where the vote chose coordinators and a validator's node says that one took the network from it
  (`found-by-link`, valset's `Speaks`); its press chooses none.
- Not working yet where the vote chose and no validator says so. The view can't tell why, so the pane names the
  two usual causes, a server that finds no networks by their links and validators without the newest Core and
  Halo, and for any other what `ducktape link` on a validator says. That is how a network of an early release
  learns that whoever runs the server enters it by hand.
- Off otherwise. Its press chooses every coordinator the network names.
- Needs a server where the network names none, and Invites, where that vote is started, is one press away.

What a server keeps, who can look it up, for how long, and that a public link then shows the internet address of the
computer the network runs on, stands in the pane whether it is on or off, and in the vote's own line, so nobody agrees
to it unread. Those words are design's (`agreed_to_with_a_short_link`), and no network words them its own way. A halo
from before the choice leaves the row out.

### Web access

- On where a node serves `http` now (egress `ServingPage`); its press asks for `Servers` `Nobody`.
- Needs a node where `Servers` names someone and halo offers egress `http`, but no node serves it,
  an owner's own node that takes no one else's requests among them.
- Off otherwise, an old `Assign` list whose nodes no longer run egress among it. The press asks, in one
  vote, for what egress's running code states and halo's row lacks (`hosting_view::row`) and for `Servers`
  `Anyone` where it names no one, which replaces such a list. The request says each power that gives
  egress, since approving it gives them. Where the running code does not state `http` either there is no
  press: egress is updated first. Nor is there one where that code asks halo for a grant this page cannot
  name, since nobody can agree to what is not said.

It says beside that which three ways to the web it does not switch: a service someone registered, a
computer an agent works on, and the server tools in an agent's own setup.

### Updates from

Where a program fills release's role and can follow another network, or follows one, this row says who
is followed and which of them installs by itself (`following.rs`). That program is asked and told by the
name it runs under (crates/sdk/releaser), called release here. Its pane has a line for each network release could
follow (release `Followable`), follows, or will follow once there is a link to it (`Wanted`), as a founded
network's first one:

- **Follow** takes the channel everybody is meant to follow (release `STABLE`), with automatic off. What
  it sends is then asked for in one vote as it comes (release's README, "What a channel sent together").
- **Automatic** is a switch for each network followed. On, a new version of an app that fits installs by itself.
  It reads as on only where release also has the right to do that (programs `MayUpdate`), so a channel
  release calls auto without it reads as off, and turning it on asks for the right.
- **Unfollow** stands in every state: while a vote waits, while the network's programs is too old for
  the switch, before there is a link and after it closed.
- **Try again** stands where the last try to link opened none, whose reason (crosspond `Reaching`) the line
  says. It is crosspond `Seek`, which anyone with an account sends: the vote for that link stands. Where Web access
  needs a node, that is why, so the line says where to run Egress and its page in Software is one press away.

Whoever holds release's name (schedule-view `holds_name`) does these at once. Anyone else with an account
starts a vote for the same.

Turning it on is always a vote, whoever holds release's name, since what the network sends is then
installed with nobody here looking. It is one vote of two parts in this order: release's `Settings`, by which
release asks programs for the right, then the one that gives it (`LetUpdate`), which programs refuses
while release does not ask. Once release has the right, a second network takes the first of the two alone.
Turning it off is `Settings` alone, and release gives the right back as the last automatic channel goes.

Votes count together only where they are the same bytes, and `Follow` and `Settings` name the
account release tells of what waits. So the page takes an open vote that differs from the reader's
in that account alone as the one it would start, and rests that act.

Where the network's programs or release is older than installing by itself, the switch rests, and says
that updating them in Software brings it.
