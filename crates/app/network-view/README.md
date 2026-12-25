# network-view

Network settings: everything a network has one value of, and that touches everyone on it when it
changes. The view rides valset. Apps (crates/app/apps-view) changes one app, Nodes (crates/app/node-view)
one computer, and this page the network itself.

It is carried by valset on purpose. The page shows the validators what they are asked to vote on, so only
the validators' vote may change the page. An app's name can be held by an account, and an account that
could change this page could hide a change of its own from those who can take it back.

Everyone may read it. A reader whose key votes for no validator (valset `Voices`) sees who decides in
place of a button. The app opens it from its own Settings, at the network.

## What is on it

`setting.rs` holds the settings, each with its group and the words under it, `values.rs` what each is now
and what a vote would make it:

| Group | Setting | What says it now | What changes it |
| --- | --- | --- | --- |
| Software | Software version | valset `Core`, `Running`, `Turns` | `CoreUpdate`, `Upgrade` |
| | Updates from | release `Follows`, `Followable` | release's own ops, below |
| Who joins and reads | New computers | valset `Door` | `Door` |
| | Computer limit | valset `MemberCap` | `MemberCap` |
| | Reading | valset `QueryPolicy` | `Queries` |
| How it runs | Block time | valset `BlockTime`, else the node's status | `BlockTime` |
| | Work limits | valset `Limits` | `Limits` |
| | Preparing updates | valset `PreparationMemory` | `PreparationMemory` |
| | Web access | egress `Servers`, `ServingPage` | egress `Servers`, halo `Optional` |
| How it looks | Logo | profile `Entries` | profile's own ops (crates/sdk/logo-view) |

Updates from, Web access and Logo stand only where the network runs release, egress and profile. A
valset too old to answer `Door` gives both presses, open and shut. A setting whose rules have not begun
(`MemberCap` and `BlockTime` with `Version::Growth`, `Limits` with `Version::Limits`,
`PreparationMemory` with `Version::Prepared`) shows what holds now and that it waits for the new rules in Software version. Each program is read by itself, so one that
refuses or is slow costs its own row alone.

What a reader started goes on while the app tells no account for a moment, and ends as another account or
network comes (`view::Whose`). A vote whose answer never came is told as the last block that could carry it
leaves it (`Host::ended`).

The list is one Tab stop: an arrow shows the next setting beside it, and where the two do not fit, on a
phone or in large letters, Enter opens it on a page of its own and Back returns to its row. A row is read
by its name, its value and its note. What a press sent is told as it lands (`design::Results`), and an
entry that is no value says why and gives its field the keys.

## Votes and coming changes

A setting with a vote open leaves its group and stands once, at the top, under Waiting for votes, with
what it would become and how many votes are in. A vote for something that is no setting (a role program's
op, a validator promoted, the web app) stands there as itself, in the words the program filling the role
gives its op (`program.describe` over the code it runs), never in words this view was built with. A vote
of a kind the page cannot read says so and offers no press. Valset has no vote against: leaving one alone
keeps the network as it is, and the page says that in place of a button.

A vote for a motion that waits names the block the page read the list at (vote-view `Waits`), so where
others passed it meanwhile the press finds it done, and nothing opens anew. One the page opens itself
names none.

The buttons are Propose where other validators have to agree, Agree on a vote someone opened, Take back
for one's own (`Unvote`), and Change where the reader is the only validator. The words before the press say when the
reader's vote is enough, so nothing asks twice. "Propose something else" stands beside an open vote for a
number, else anyone's odd proposal would keep the others from making one.

Below stand the changes programs has scheduled (`Scheduled`), who made each and when it lands, each with a
press that votes its cancel. A change still listed after its block waits for a quorum of validators to
prepare its code (programs' README, "New code is prepared first"), and reads Getting ready. An account that changes a program it holds asks nobody, so this is where the
validators see it in time.

A link `vote/<id>` opens one vote, `id` being the sha256 of the motion's bytes in hex. valset puts that
link in the notice it sends a validator's people (its README, "Who is told that a vote waits"). A vote that
is over says so. The route `here`, which older apps send to the view of valset for the connected
computer, shows a button that opens it in Nodes, since the app opens a link by a person's press only.

## Web access

- On where a node serves `http` now (egress `ServingPage`); one button votes its `Servers` to `Nobody`.
- Needs a node where `Servers` names someone and halo offers egress `http`, but no node serves it,
  an owner's own node that takes no one else's requests among them.
- Off otherwise, an old `Assign` list whose nodes no longer run egress among it. The button votes what
  egress's running code states and halo's row lacks (`hosting_view::row`), then `Servers` `Anyone` where
  it names no one, which replaces such a list. Where the running code does not state `http` either there
  is no button: egress is updated first. Nor is there one where that code asks halo for a grant this page
  cannot name, since a press votes for nothing it does not say.

It says beside that which three ways to the web it does not switch: a service someone registered, a
computer an agent works on, and the server tools in an agent's own setup.

## Software version

The core every node and halo of the network runs. The connected node says what its release channel offers (`chain.core`), and offers nothing
older than itself, since a core that cannot execute the network's protocol would stop it. The page
sets that beside the binaries the validators voted (valset `Core`) and what each member's node says it
runs (valset `Running`), and says how many computers run the newest in place of codes nobody reads. An
update waits where the voted binaries are others, or none were voted and some validator runs another
build.

Its vote is `Vote(CoreUpdate)`, which names the binaries and the source the release says they were built
from (`chain.core_source`, passed over by an app or node that does not answer it, and where its commit is
not the offer's), and no protocol version: the version stays. The vote carries the decision it was made
on (valset `Decisions`, read with the rest), so one left open does nothing once the network decided
otherwise, and the next press opens another. A press joins the open vote for the same binaries, whatever
source that one names, since two votes for one core would split the validators. Where it names none, or
another than this page was given, a reader who has not voted yet sees that before the press, with both
sources and the name of another validator who voted for it, to ask: the source is the
word of whoever opened the vote, and `ducktape core check` holds the binaries against it.

Validators restart into a voted core one at a time (valset `Turns`), the first of them on trial, and the
pane follows that: who tries it first, who restarts now, whose turn is still to come with how many
computers that do not validate, and how many computers run it. `turning.rs` reads it and picks the one
press it can need:

- *Try this version again*, after the first went back to the version before. It votes the same core once
  more. The pane says first that the network goes on as it was, and the button is a quiet one, since the same
  files most likely fail again and a newer version shows up here by itself.
- *Let another go first*, while the first is away and seven or more validators can spare a second. With
  fewer the pane says what is left: its owner, by name, starts its computer again, or the validators vote it
  out (four to six).
- *Begin the new rules*, once a quorum of the validators executes a newer version than the network runs and
  none is on trial. It is an `Upgrade` vote to the version that quorum shares, so one validator that is off
  holds nobody back. It cannot be undone, so Update never sends it, and the pane says so beside the
  button.

A network whose valset keeps no `Turns` shows neither of the first two, and the pane says how far it is as
it did. *Begin the new rules* shows there too, since it rests on what the validators run alone.

An update of the core takes no app with it and waits for none. No version a core brings needs an app's
update (core `abi::version`), so a network whose apps are its own or older takes a core like any other.
The one app that can have to go first is valset, where the network's own does not know this vote: the
page then says to update Validators in Apps.

Update brings each platform's binaries onto the network one put at a time, each what the connected node
offers (`BlobBody::Offered`, kind `core`), and votes after the last. A binary the network holds is answered at once, so a press that stopped half way, or another
validator's, goes on from the binary it was at.

A core a followed network sent (release `Latest`) stands in place of the node's offer: offered once
release holds its bytes, or fetched first by a press (release `Go`). Its release says the protocol it
runs, so one older than the network's is no update. release hears from valset that the vote took it up,
so the page tells it nothing, and that core still stands there: the node offers none older than its own
build, which can be older than the core the network just voted. Where no followed network sent one, or
the network follows nobody, the node's offer stands, as on a network without release.

Its pane says before the press that computers restart by themselves and that the network may pause for a
moment meanwhile, so the press sends the vote without asking again.

A network whose protocol is older than `Version::Running` does not hear what its nodes run, and nodes
built before it take no voted core by themselves, so its first jump is an `UpgradeVouched` vote to the
version the connected node executes, or an `Upgrade` where valset keeps no `Turns` yet. The page offers
the press only where that node is the reader's one validator and runs the newer version already: a vote
that passes then means more than two thirds of the validators can execute it. A press by someone who
holds several would count for each of them, and the page has seen only one, so the pane gives the command
to run on each instead, with the numbers of the open vote where there is one, since votes with other
numbers do not count together. An open vote of this kind that the page has not checked against the
reader's node, on a phone for one, stands under Also waiting for votes with its own command and no Agree
(`votes.rs` `vouches`): a press there would say something of a node nobody looked at. A computer left on
an older version stops following the network from there, and the pane says so before the press.

## Updates from

Where a program fills release's role and can follow another network, or follows one, this row says who
is followed and which of them installs by itself (`following.rs`). That program is asked and told by the
name it runs under (crates/sdk/releaser), called release here. Its pane has a line for each network release could
follow (release `Followable`) or follows:

- **Follow** takes the channel everybody is meant to follow (release `STABLE`), with automatic off. Its
  updates then wait for a press.
- **Automatic** is a switch for each network followed. On, a new release from it installs by itself.
  It reads as on only where release also has the right to do that (programs `MayUpdate`), so a channel
  release calls auto without it reads as off, and turning it on votes for the right, after having
  release ask for it where it does not.
- **Unfollow** stands in every state: while a vote waits, while the network's programs is too old for
  the switch, after the link closed.

These are for whoever holds release's name (schedule-view `holds_name`), or else for the validators'
vote. Anyone else reads the same lines with a word in place of the switch.

Turning it on is the vote's alone, whoever holds release's name, since what the network sends is then
installed with nobody here looking. It is two votes in one frame: release's `Settings`, by which
release asks programs for the right, then the one that gives it (`LetUpdate`), which programs refuses
while release does not ask. So a vote that passes after the channel was turned off again gives
nothing. Once release has the right, a second network takes the first of the two alone. Turning it off
is `Settings` alone, and release gives the right back as the last automatic channel goes. So a holder
with no voice may turn a network off and unfollow it, and reads By hand where it is off.

Votes count together only where they are the same bytes, and `Follow` and `Settings` name the
account release tells of what waits. So the page joins an open vote that differs from the reader's
in that account alone. A line says how many votes are in, and one's own vote rests only the act it
was cast for.

Where the network's programs or release is older than installing by itself, the switch rests, and says
that updating that app in Apps brings it.
