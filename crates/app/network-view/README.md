# network-view

What the validators decide for a whole network, on two screens of one view that rides valset:
**Operations**, the votes that are open now, and **Network settings**, everything the network has one
value of. Software (crates/app/software-view) is what it runs and what is new for it, and Nodes
(crates/app/node-view) its computers.

It is carried by valset on purpose. The page shows the validators what they are asked to agree to, so only
the validators' vote may change the page. An app's name can be held by an account, and an account that
could change this page could hide a vote from those who would refuse it.

Nobody votes here. Anyone with an account starts a vote (the validators' role's `Propose`), and each validator's person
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
one a link opened leaves for where the link was pressed, and its list is the button beside its title. The two
lists are one first page, the view's root: the button from one to the other is no step, and a return shows
the one that was left. Beside the list a picked row only renames the visit that stands, and so does that
button where a vote or a setting is open.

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
and programs why, and which change it took never landed (`Changes` of `Unlanded`), read from the newest back to the vote;
a program left out with no reason to read is named all the same. How much of the vote was done is valset's
`Passed::done`, asked once those that never landed are among what was left out. A vote that was taken back,
or that passed before valset kept this, reads only that it is over.

What a vote does is said in the page's own words (`words.rs`), the ones Software uses, with the value it
sets. What only the network can tell is asked of it as the page is read (`votes.rs`): a role program's op is
worded by the program that fills the role (`program.describe` over the code it runs), never by words this
view was built with. Two are said in the words of their role's own crate, which holds for any program that fills
it: what changes under a name, and what a program may do on computers from then on (`halo_role::allows`). A scheduled change is said by what it does (programs' `Op::doings`, which valset's own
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
| | Network link | what the reader's app says leads here (`Session::lead`) | on the screen of the program that fills `halo`, a press away |
| How it runs | Save interval | valset `BlockTime`, else the node's status | `BlockTime` |
| | Work limits | valset `Limits` | `Limits` |
| | Preparing updates | valset `PreparationMemory` | `PreparationMemory` |
| | Web access | on the screen of the program that fills `egress`, framed | there |
| New versions | Updates from | on the screen of the program that fills `crosspond/release`, framed | there |
| How it looks | Logo | the `profile` trait's `Entries` | on the screen of the program that fills `profile`, framed |

A block a setting changes in is said as the time it comes, which each head corrects once it is a minute off
(`BlockClock::heard`). No row moves as that block passes, so the page asks valset anew once it hears of a
block that an answer it holds calls yet to come (`Network::blocks_to_come`), whatever the tip was when it
read.

Network link, Updates from, Web access and Logo stand only where a program fills their role, which is known before the
page draws anything, since its votes are asked by role too. Whether there is a logo is read only while the settings
are shown. A valset too old to answer `Door` gives both presses, open and
shut. A setting whose rules have not begun (`MemberCap` and `BlockTime` with `Version::Growth`, `Limits` with
`Version::Limits`, `PreparationMemory` with `Version::Prepared`, `Queries` with `Version::Closed`) shows what holds now
and that it waits for the new rules, which are asked for in Software.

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

### What another program keeps

The network's own link is what a reader hands to somebody who asks where this network is, so its row says it and its
pane shows it as a QR code and to copy, with who gets in by it (`src/ui/link.rs`). What leads here is the app's to say
(`Session::lead`), since an app asks one server which network a link names, and a link that this server doesn't keep
opens nothing: the network's link where it leads any device here, else a web address of it, else nothing, and then the
pane says what still brings people in. The app shows the same under the network's name. Under an app that doesn't say,
the row says nothing and the pane only leads on. Whether the network has a link is halo's to keep, beside the servers
the network's computers meet at: the row stands while a program fills that role, and the pane leads to that
program's screen (`halo/meet`), where a vote turns it on or off. A vote for it is told on Operations in halo's own
words, which say what a server keeps, who can look it up and for how long, so nobody agrees to it unread.

Web access, Updates from and the logo are other programs' to keep: egress's, release's and that of the role `profile`.
Each row stands while a program fills the role (`Setting::role`), and its pane frames that program's own screen
(`src/ui/kept.rs`), so a program put in the role brings its own and this page knows none of its ops. Such a screen says
what the setting stands at, starts the votes that change it and shows those that are open
([setting-view](../../sdk/setting-view/README.md)). A row therefore says neither, but for the link and for the logo,
which the `profile` trait tells whether it is there. A vote for one is told on Operations in the words of the program
that takes it.
