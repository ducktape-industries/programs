# network-view

Press the network's name to open **About this workspace**. Here a member can read its introduction, copy its
link, invite somebody, add a device and see what the network agrees on. **Operations**, the other screen of
this view, shows the votes still open. Members, Computers and Software have their own screens.

The people who approve changes here rely on this page to tell them what they would approve. That is why
valset carries it: only the validators' vote may change the page. An app's name can be held by an account, and an account that
could change this page could hide a vote from those who would refuse it.

Nobody votes here. Anyone with an account starts a vote (the validators' role's `Propose`), and each validator's person
answers a request in Approvals, wherever they are. A press on this page asks, and says so.

## The two screens

The view's own door opens Operations. Its header opens the network page, whose Operations row leads back.
`MENUS` offers the page under `Menu::Network` at `settings`; `PLACES` names it for search and older apps.
The app follows the menu row when the reader presses the current network. A phone shows the name beside the
logo and brings the name into the header as the page scrolls. A wide window puts the rows beside the introduction.
The window that shows it is named after the network; on Operations it goes by the view's own name.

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
| `settings` | About this workspace |
| `settings/<setting>` | that setting, by its key (`Setting::key`) |
| `here` | About this workspace, with a button that opens this computer in Computers: older apps send it, and the app opens a link by a person's press only |

Each setting opens on its own page, as does a vote under a finger or where both panes do not fit. That is a
visit in window history: Back leaves a link for where it was pressed; the button beside the title opens the
list instead. Switching between Operations and the network page replaces the root visit. A wide Operations
window shows a vote beside the list, so moving between votes there only renames the visit.

Each list is one Tab stop. Arrows point, Enter opens and Back returns to the row. Beside a list an arrow also
opens what it points at. The heading names the setting once. A vote can take more than a heading holds, so its
page says what it does in full. A row is read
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

*Approvals by server* counts one row per server (a validator in the role), not one per person. A person
may approve for several servers. Each row says who agreed, who was asked, who declined or who was not
asked. A server whose key is on no account has no person to ask: the
pane says so in a line of its own and leads to that computer's page in Computers, where whoever runs it takes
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

## About this workspace

`src/about.rs` reads each fact independently and only while this screen is open. A refused read never counts
as none. Members uses the totals of identity's `Find` for people and agents, one result requested of each;
Computers counts the member computers from valset; Operations counts the open votes and marks any waiting for the
reader. The links go to the programs filling the roles, not to programs named by the view.

The picture and introduction are profile's `Entries` for `logo` and `bio`. Without a profile the page still
shows the network's name and full address. Where there is a profile, Logo and introduction opens `settings/logo` for every reader.
The profile's own screen decides whether to offer edits. A setting that has lost its program says so
instead of showing another setting.

With an account, Invite someone opens identity's `invites` over the page (`LinkPlace::Card`), or in its
place on an older app. Add a device asks the app for `Place::AddDevice` when it supports that place.
This device's own connection settings open by `HostShow` only when the app lists `networks` in `WatchHostPages`.

### Settings

`setting.rs` holds the settings, each with its group and the words under it, `values.rs` what each is now
and what a vote would make it:

| Group | Setting | What says it now | What changes it |
| --- | --- | --- | --- |
| Who joins and reads | New computers | valset `Door` | `Door` |
| | Computer limit | valset `MemberCap` | `MemberCap` |
| | Reading | valset `QueryPolicy` | `Queries` |
| | Reached from anywhere | what the reader's app says leads here (`Session::lead`) | on the screen of the program that fills `halo`, a press away |
| How it runs | Save interval | valset `BlockTime`, else the node's status | `BlockTime` |
| | Work limits | valset `Limits` | `Limits` |
| | Preparing updates | valset `PreparationMemory` | `PreparationMemory` |
| | Web access | the screen of the program filling `egress` | there |
| New versions | Updates from | the screen of the program filling `release` | there |
| How it looks | Logo and introduction | the profile's own screen | there |

A block a setting changes in is said as the time it comes, which each head corrects once it is a minute off
(`BlockClock::heard`). No row moves as that block passes, so the page asks valset anew once it hears of a
block that an answer it holds calls yet to come (`Network::blocks_to_come`), whatever the tip was when it
read.

Rows kept by another program stand only while a program fills that role. A valset too old to answer `Door` gives both presses, open and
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

The app says what will reach this network (`Session::lead`): a link its server knows, else a web address,
else neither. The page shows that answer with the QR code and Copy, and says separately who can join.
A phone that lists `host.share_text` gets Share beside Copy. A press hands the same link or address to the
phone’s chooser. The view never learns where it went. With neither link nor web address the page explains
how invitations and devices still work. An older app that gives no answer gets no claim about a link.
Reached from anywhere (`settings/short-link`) explains the choice and opens `halo/meet`
to change it. The vote in Operations is in halo's words, including what a server keeps and who can look it up.

For Web access, Updates from and Logo and introduction, `src/ui/kept.rs` frames the screen of the program filling the role.
It alone knows what changes the setting and who may change it. A program that asks for a vote shows the
open vote there ([setting-view](../../sdk/setting-view/README.md)); Operations tells it in that program's words.
