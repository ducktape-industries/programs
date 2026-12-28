# valset

the other boot programs, the same shape: types always built, the wasm exports behind
`program`. valset holds the members and runs their rules: enroll (by invite or an open
door, with the halo address other members dial), a member moving its halo address,
leave, and the validators' vote on members, the door, and an op of the program that
fills a role (`Motion::Role`: programs changes, which include publishing a program with
the roles it fills, and halo's lanes).

A member that leaves by `Leave` gives up its membership alone, and its computer may go on lending itself on
halo's list. A computer leaves the network whole by halo's `TakeOut`, sent by that key, by the account that
owns the computer on halo's list or by the validators' vote: halo then sends `TakenOut { key }` in the same
frame, once for each key the computer has, which valset takes from the program that fills the halo role
alone. It runs as that key's `Leave` where the key is a member's, with its refusals, which refuse the whole.
A vote to take that key out that still waits goes with it, and so do the requests for that vote: the
computer is gone already.

A vote stands until its motion passes, its voter takes it back (`Unvote`) or its validator loses
its seat. An op that unseats a validator (`Leave`, `TakenOut`, a passed `Demote` or `Remove`) drops that
validator's votes and counts every open motion again among those left: a motion with no vote is
gone, and one that now has enough is enacted in the same op. That count walks the open motions,
which only a validator can add.

Two who vote for one motion at once may each hold the vote that passes it. The later names the last
block whose state they knew (`VoteSince { motion, since }`): where the motion passed in a later block,
nothing is voted and the answer is `Enacted`, and where it passed by then the vote opens it anew, since
its sender knew. A list of open motions sends the height its page was read at (`Waiting`), and an
approval request the block before the one it was asked in. A `Vote` names no block: it opens the motion
anew whenever it passed, which is what a proposer means by it. `Unvote` of a motion that passed is
refused, naming the block; where the motion is open without a vote of the signer's, or was opened again
since it passed and every vote was taken back (`dropped/`), it changes nothing.

Every motion that passes leaves its decision (`Decision { motion }`, one row per motion, the last time
it passed): one valset carries out itself as applied. A `Role` motion's op is sent to the program that
fills the role, and what it answers is kept in that row and told to the program that
fills the `approvals` role as `approvals_contract::Op::Decided`. A refused op does not undo the vote,
and nobody who is told of one can: approvals, and whoever hears what valset announces, are told in the
next block in a run and with fuel of its own (`scheduler_contract::run_apart`). A reader asks
`Decision`; nothing reads it off the order of the receipts under the vote, so valset may send more
messages.

`HaloCleared` names members with no direct halo address in key order for node and
egress seating. A founding validator and a member that enrolls may have no address, as a
computer behind a router has none: an empty `halo` in genesis or in `Enroll` says so, and
the member is listed there. Every supplied address is validated. A member's own signed
`ClearHalo` clears its direct address later, preserving any previous registration and its
membership. `SetHalo`, re-enrollment with an address, leaving and removal erase the mark. A core pin or program Set opts no member in.

A member's own signed `Declare { speaks }` records the node-wire extensions its node
reads, replacing what it declared before; an empty list clears it, and leaving or
removal drops it. A name is 1 to `MAX_EXTENSION` (halo's lane-name bound, 64) bytes of
`a-z`, `0-9` and `-`, and one declaration names at most `MAX_SPOKEN` (halo's page bound,
100), so `Speaking` stays bounded by the member cap times one declaration (`spoken`).
Nodes sign it through `$carrier`, read every member's declaration
with the carrier read `Speaking`, and use an extension (such as `stated`, stated
fetch) only with a peer that declares it. `Speaks { key }` answers one member's list.
What a node speaks is that node's fact: no vote or switch height decides it.

A member's node key may hold no account, so what a computer or a validator signs for itself (`Enroll`,
`Leave`, `Vote`, `VoteSince`, `Unvote`, the first page of `TellAsked`, `SetHalo`, `ClearHalo`,
`Declare`, `WithdrawInvite`) takes one that holds none. Every other op refuses such a key.

An invite ends when it is redeemed, when the validator that signed it takes it back
(`WithdrawInvite { nonce }`), or at the date its issuer signed into it.

A member's node also tells what it runs through `$carrier` (`Runs`): the commit it was built
from (none where the build names none), the voted core it became (none for a binary a person
put there) and the highest protocol it executes. valset keeps it as the node wrote it (`Open`), so
a node built later may say more, and an older valset still hands back all of it. It refuses more
than `Runs::BYTES`, core's limit beside the shape, so no member decides how much a page reads.
It writes whenever that differs from the row, and the row leaves with the member. `Running`
pages through every member's, so whether a voted core reached them all is one read.

## Letting a computer in

A computer joins with an invite, which a validator's own key signs, so the computer that validates makes
it by command and no op does. With `ducktape` on both (https://ducktape.industries/start.md, step 1):

1. On the validator's computer, `ducktape --workspace <the node's folder> invite` prints an invite that
   lets one computer in, good for 72 hours. `ducktape --workspace <its owner's wallet folder> --node <the
   node's address> access` prints the text the other computer reaches this network by; it begins with 🦆.
2. Both texts go to the other person in private: whoever holds them gets in, and what is posted on the
   network everyone reads.
3. On the new computer, `ducktape --workspace <a new folder> run --join '<the 🦆 text>' --invite <the
   invite>`. It needs no address of its own and no open port.

It joins as a resident, which follows the network and does not vote. A vote (`Motion::Promote`) makes it a
validator: two or three of those still stop when one is away, four go on.

A validator's person is asked for its vote through the account that manages the account its key is on
("Asking for a vote"), and a computer that joined by invite is on none: nobody is asked for its votes, and
only `ducktape vote` on that computer casts one. So its person takes them on. The Nodes page does it once
the computer is a validator (crates/app/node-view, "Whose votes nobody is asked for"); by hand, before the
promotion too:

1. identity `CreateAgent` makes an account they manage, one for each computer.
2. On that computer, `ducktape --workspace <the node's folder> wallet consent --node-key --account <that
   account>` prints the node's own consent to come onto it.
3. identity `AddKey` with that consent, from the person's account.
4. Where votes are open already, valset `TellAsked` with no `after`, which asks them for each.

A computer claimed in halo first has its key on an account that halo manages and nobody signs as. No step
here moves it, so nobody is asked for its votes either, and `ducktape vote` on that computer casts them.

Without an invite, a vote opens the door (`Motion::Door`), the new computer runs the same command
without `--invite`, and a second vote closes it. While it is open any computer that reaches the network
joins, so no vote opens it on a network that answers its own accounts and computers alone. Ask for each vote with `Ask`. An account for the other person is another matter: identity's
`## Invites`.

## How a vote ends

A vote counted leaves the motion open, so the call that cast it ends when the motion does: enacted,
left with no vote, its member gone, or no longer able to pass, which valset looks at after each
protocol decision and at the block a motion's own activation closes (`Lapse`, booked by valset alone).

A passed `Role` motion's op goes out in a run of valset's own (`Carry`, valset alone), by a call, so
the last vote answers `Enacted` at once and takes no part in what the op does. `Decision` answers
`Sent`, then `Applied` or `Refused`. The program in the approvals role is told so that whoever asked
for the vote hears it: `Decided` where the op's answer is its end, `Voted { came: GoesOn(call) }`
where its work goes on, so that request ends with the work, and `Voted { came: Dropped }` where the
motion can no longer pass.

A `VoteSince` that finds its motion passed took no vote, and its call hears the same end: at once where
the op's work is over, and with that work where it goes on. `Decision` keeps the block of the vote that
passed the motion, however many blocks later the op it sent is answered.

## What became of a vote

A vote can pass and still not do all it was for: a part of a `Together` no longer fits by then, a role's
program refuses its op, or the programs role schedules some of the changes it was sent and leaves the
others out. The people who voted see their request answered and the vote gone from what is open, so valset
says what became of it (`src/passed.rs`):

- it keeps each motion that passed (`passed/`), with who had people asked for it, when it passed, the block
  of the last answer to an op it sent and the programs the programs role answered it left out.
  `Passed { vote }` answers that beside the decision, by the id in the vote's link, and `AllPassed` every one
  of them, the last one first. Why a program was left out is that role's to say (programs `Unlanded`), and a
  reader asks it: a row is of this vote where programs had the vote's very change between the block it passed
  in and that last answer;
- how much of it was done has one answer, `valset_contract::Passed::done`: all, part or nothing, by the
  decision and the programs left out together, since an op counts as applied where the programs role left out
  every change in it. The notice, the vote's link, the end of the vote's work, what approvals is told and the
  page all ask it. A page that learns of a change that never landed adds it to `left_out` first;
- once every program its ops went to has answered, and something was left out, it tells who had people asked
  and everyone who manages a validator, whoever of them voted: one notice, of an object of its own
  (`result/<the hex of the motion's sha256>`), since the notice that asks for a vote goes back as the vote
  passes. It says what was not done and why, and opens the vote. It is told in a run of its own
  (`TellPassed`, valset alone), so nothing that refuses there costs the vote or the parts that were taken.
  The same motion passing again takes that notice back, and tells anew where something is left out again;
- a vote of which nothing was left out tells nobody.

A change that programs scheduled and the kernel refuses at its height is not known here: it is in programs'
`Unlanded`. A vote that passed before valset kept its motion answers null, and is in no list.

## Asking for a vote

A vote is a person's own act, and the person is rarely looking at the network when something needs one. So
any account may have valset ask (`Ask { motion, note }`, `src/asked.rs`): each account that manages a
validator still to vote gets one request at the approvals role, saying who asks, what the motion brings
(`note`), what a vote does and what cannot be undone. valset asks, and not whoever wants the vote, because
valset alone knows who votes, who has, and when the motion is over: a request asked by anyone else outlives
its vote.

- A request is a choice of valset's own (`approvals_contract::Target::Choice`), its key `request_key`. Its
  approve is the signer's `VoteSince { motion, since }`, `since` the block before it was asked, so an approval
  that comes after the motion passed opens nothing. Its decline is `Decline(motion)`, which is no vote
  against, since there is none. The signer sends either as themselves: valset casts no vote for anyone.
- A vote or a decline settles the signer's own request in its frame. A refusal by approvals there leaves the
  vote standing, and a vote by a validator's node key sends approvals nothing, so no program that fills that
  role can hold votes back. Every request the motion no longer needs is taken back in a run of its own, as
  the motion passes, as another vote for the same validator lands, and as the motion can pass no more.
- Who declined, or took their vote back, is asked again only by a new `Ask`, which takes back what still
  waits for the motion and asks everyone left under its own words. A validator seated meanwhile is asked with
  the rest: an op that moves a vote or a seat books a walk over what is asked for (`TellAsked`), which reads
  the accounts anew. Any account may ask, so the walk goes a page a run, and no vote's own frame walks it.
  identity tells valset nothing as a validator's key comes onto an account, so whoever took its votes on
  sends `TellAsked` with no `after`, and is asked for what is open too. Every other page is valset's own.
- One version of a thing is asked for at a time: an `Ask` takes back each earlier one that changes nothing
  it does not change too ("Several at once"), so nobody approves a version a newer one replaced, and a
  motion that passes takes them back the same way. Every ask stands under each thing it changes
  (`asked-under/`), so what is replaced is found by the motion's own things, however many asks for a part of
  them came in between. Anyone may add to those, so the frame that asks or passes looks at one page, and
  `ReplaceAsked`, valset's own, at each further one in a run of its own; it leaves alone what was asked for
  or voted for since, which is the later word. What was asked for under an earlier build is put there as
  this one lands (`upgrade`), a page in that block and each further one a block later.
- A `CoreUpdate` is void once something else is decided. Where that was newer rules (`Upgrade` or `Begin`),
  each core people are asked for, alone or among other parts, goes on under the new number of decisions: the
  walk that follows the vote puts it there (`go_on`), and its people are asked anew at the block that
  decision is active. An `Ask` sent while a decision is still ahead waits for that
  block the same way.
- Newer rules begin only where enough validators execute them ("Protocol decisions"), and an update that
  brings the core and programs that need its rules finds none that do. So an `Ask` for a `Begin` is kept and
  asks nobody until a quorum's nodes say they execute that version: a node that says another version than
  before books the walk. Should too many fall back meanwhile, the requests are taken back and it waits again.
  An `Upgrade` names the block it begins at, which nobody can know ahead, so it is refused until then.
- Whoever asks hears how it ended, as whoever votes does: `Ask` ends later (awaits), under the motion's own
  name, as the motion passes and its op has run. It ends as failed once the motion can pass no more, another
  takes its place, or those who declined are too many for it to pass without them. That last one leaves the
  motion open, and a new `Ask` waits anew.
- A request can wait for days, and whoever brought a core's files, the web app's or a program's code may let
  go of them the day after. So valset holds what a motion puts in force on lines of its own (`hold`)
  for as long as the motion is asked for, and lets go once it is over or in force, which holds the files for
  good. The code an op of a `Role` brings is in force only once its program took the op, in a run after the
  vote's frame, so it is held until every op of the motion was answered (`carried`). It finds a program's code in an op for the programs role by that role's contract.
- A request names the vote it is for by its link (`from`, `vote/<the hex of the motion's sha256>`), so
  whoever shows the request can ask valset how many agreed ("Links to a vote"). The link names the network
  by its name and the genesis valset keeps of its founding (`START`), since an op's env carries the name alone.
- What the vote is for is one phrase (`notices::proposed`) that stands after "asks for your vote for", after
  "proposes" and alone as the link's label, so it names a thing or a doing and never begins with "that".
- A motion asked for sends no notice of its own ("Who is told that a vote waits"): its request is the notice.

`Asked` lists what is asked for, whom each waits on and who declined, each row `Open`, as `Waiting`'s are, so
a reader built before a kind of motion reads past it. `RulesAsked` answers the one that is for newer rules,
which whoever would ask for some reads first. `Ask` is refused where nothing fills the approvals
role, for a motion `Vote` would refuse that waits for no block and no node as above, and where nobody is
left to ask: a validator whose node key sits on no managed account, or on one whose manager nobody signs
for, votes with that key (`ducktape vote`). A motion that vouches for the voter's own node
(`UpgradeVouched`) is a poor thing to ask for, since whoever answers has not looked at that node.

## Several at once

An update of a network is rarely one thing: a new core, the web app and a dozen programs, some with a
grant on the nodes. As a vote each, a person would approve twenty requests and could leave the network
between two versions. `Together(parts)` is one motion for all of it: one vote, one count, one request. A
`Part` is a `CoreUpdate`, a `WebUpdate` or an op for a role's program, the kinds another vote can take back.
A seat, a setting or newer rules are none of them, so what cannot be undone is never one of ten things
somebody approves at once, and no part holds parts.

Votes take as long as they take, and in the meantime another motion may have passed for one of the parts.
So each part is judged again as the vote passes, and one that can no longer be carried out is left out with
its reason, while the rest goes on. The core and the web app are taken up in the block the vote passes in.
The role parts are sent in a run of valset's own (`CarryTogether`), one after another in the order given.
Several programs go in one part, as programs' `ScheduleTogether`, which leaves out what it cannot take and
answers whom; a part that is there for one of those, such as a lane its new code needs, names it in `with`,
and is not sent where that change was left out. `Decision` answers `Outcome::Each`, what became of each
part in its order. Two parts that change the same thing are refused before anyone votes. A `Together` whose
every part became void can pass no more, and is dropped like any other.

What a motion changes has a name (`things`, `src/together.rs`): the core, the web app, the rules, each
program an op for the programs role changes, and for any other motion itself. A part that is there for a
program's change (`with`) is no thing of its own, so an update that brings that program with other grants
still changes all the earlier one did. One motion takes the place of
another where it changes all the other does:

- a validator stands by its latest word, so its vote takes back its own votes for what the new motion
  covers. Two votes of one person never pass two versions of a program, whichever comes last;
- as a motion passes, every other open one it covers is over, whoever voted for it;
- an `Ask` takes back the asks it covers, and so does a motion that passes.

One that changes more is left alone: a vote for one program's fix does not withdraw the update that waits
with nine others, and as that update passes, the program it no longer fits is the part left out.

## Protocol decisions

The same validators and managers vote with `Vote` for the execution protocol.
A founding carrying `(Genesis, Founding)` fixes the initial version at height zero.
A ledger founded with plain `Genesis` can instead enact `ImportProtocol` once.
That record binds the ledger, genesis digest, epoch length and the pre-version
history to the decision height. Its first version starts at the later of the
requested block and the block after the next epoch opening. Nodes check the
founding facts against the ledger, not a table of network names.

Once that version is active, `Upgrade` extends the latest (version, first block)
with a higher version and an exact start after the opening that settles the vote.
The vote changes no program code. Below `Version::Running` it is refused, and `UpgradeVouched` takes its
place (Whose turn it is to move).
Anyone can read `ProtocolStart` and page through `Upgrades` in activation order.
`ProtocolAt { height }` answers the version in force at one block, as enacted so far.
The start is immutable; each new adoption occupies its own first-block key.
`Waiting` pages through every pending vote, each motion in its own bytes with its
voters, so a reader built before a new kind of motion passes over that row alone and
reads the rest. A competing decision or a closed activation window takes a protocol
motion off it. Pages advance over examined votes, so a page can be empty with a cursor.
`Ballots` and `Motions` answer the same votes typed, so one row of a kind their reader
does not know would cost it the page: they are kept for readers built before `Waiting`,
`Motions` for the first six kinds and `Ballots` for the first ten. The kinds they tell
are a type of their own, `Ballot`, so a kind added to `Motion` is told by `Waiting` alone.

`CoreUpdate` is how a network takes a new core, in one vote. It names each platform's node and halo
binary, as `Core` does, for whatever version the network runs. Enacting it keeps them as `Core` does, so
every node and halo becomes that core, and the version stays: a core executes every older one. The newest
version it executes is what its own nodes say (`Runs`), and it begins by a vote of its own, an `Upgrade`,
so a network can see its computers run the new core before anything it cannot take back. The version
then goes on with the core the nodes run, held for it with no vote more, where that core executes it. It
waits for no app: a version never needs an app's update (core `abi::version`), and an app that needs a
version waits for it instead. Nodes tell what they run from `Version::Running` on.

A vote for a core is about the network as it stood when it opened, and the core it names may be unable
to run what the network decided since. So a `CoreUpdate` names the decision it was made on, as an
`Upgrade` does: `previous` is what `Decisions` answered, the count of every `Upgrade`,
`UpgradeVouched`, `Core` and `CoreUpdate` that passed. Once the count moves on, the vote is refused, whoever still sends it, and
`Waiting` stops listing it. What it holds travels as `Open<CoreUpdate>`, since pages and nodes built at
other times read it: a field added later is one an earlier reader passes over.

`Core` names, for the latest adopted protocol version only, each platform's node and halo
binaries: a blob held on this network, by its sha256 id and length. A motion naming another
version, no platform, a platform twice, or a binary not held at its length is refused before
anyone votes, and so is any while a `CoreUpdate` is the latest decision, since only another `CoreUpdate`
replaces it. Enacting it holds every binary (line `core/<version>/`) and keeps the record at
`protocol/core/<version>`, replacing an earlier one for that version; `Core { version }`
answers it. Nodes and the app take a version's binaries from this record, never from a file
outside the chain. A followed network's core release arrives through release
(`crates/app/release`), which fetches its binaries and then has valset ask the validators' people for
the `CoreUpdate` ("Asking for a vote"). Once a vote chose binaries, valset announces them at the
subscriptions role (`valset/core`, the contract's `Adopted`), and release ends the arrival they
came in. `Motions` lists neither, as it lists no protocol vote, and `Ballots`,
older than `CoreUpdate`, lists `Core` alone; `Waiting` lists every kind.

Newer rules are announced as they begin, at `valset/rules` (`Adopted::Rules`): the vote that adopts them
books an op of valset's own (`Begun`) for that block. A program that needs newer rules than the network has
waits for them, so whoever holds such an update (release, which has valset ask for the rules it needs)
hears that it can go on.

## Whose turn it is to move

A network stops when more than a third of its validators are away at once, so they become a new core in
turn. The row `Turns` (`protocol/turns`, core's `abi::protocol::Turns`) says how far they are, and a
node reads it as each block applies (core `noded`, `leaving.rs`). A `Core` or `CoreUpdate` that passes
starts it with that decision's number. A validator that is about to go tells `Runs` with `leaves` set to
the number, which puts it last in `away`; once it signs again it tells `Runs` with none, which takes it
out. The first to tell the core it now runs sets `signed`. Until then only one may be away, so of two
that say it in one block the first goes and the other's word changes nothing, and a core that does not
work costs one validator. `failed` keeps why that one went back, and nobody else goes until another vote:
another core, or the same one again. A validator that never comes back keeps its place in `away`, so the
others go on by voting the core again, or by voting that validator out, which takes it off the list. Only a
seated validator is counted, so no other member takes the first place. An `Upgrade` carries the row on
with the core, and removes it where the core does not go on.

A version begins only where a quorum of the validators says it executes it: a node that does not stops at
its first block, and with too many of those the network stops with it, until each installs a newer build.
The vote is judged so when it is cast and again when it would pass, and the refusal names the validators
that do not execute it. While an adopted version has not begun, no seat changes so that fewer than a
quorum there would execute it, and the core it has is replaced only once it began, whether that core went
on into it or a `Core` vote named it: the quorum was counted on what the nodes run now, and nothing says
whether a core voted in between executes the version. All of this rests on what nodes say. A network
below `Version::Running`, whose nodes have no word for it, keeps no row and every node moves at once.
There valset cannot tell who executes a version, and each validator can tell of its own node, so an
`Upgrade` is refused and `UpgradeVouched`, the same change, is voted instead: who votes it says that
their own node executes the version. What a node executes is a fact about that one node, while an
account's vote counts for every validator it manages, so an `UpgradeVouched` that would count for more
than one is refused: each votes with its own node's key (`ducktape vote protocol upgrade` on each). It
passes with a quorum of such votes, so its first jump asks what every later one does. From
`Version::Running` on it is refused, since there the nodes answer for themselves.

On any network a `CoreUpdate` whose `source` says it executes less than the version in force is refused.
That number is the word of whoever opened the vote, so a vote without a source, or a `Core`, is not held
to it.

`CoreUpdate` also carries `source`: the repository, the commit and the build inputs its files come from
and the newest version they execute, so that whoever votes can build them again (`ducktape core check`).
A vote without it, from an app older than the field, passes all the same.

## The web app

`Web { archive }` puts up the page a person opens in a browser, which every node of the network
serves under `/app`. The archive is a blob of kind `web` (`web::KIND`) held on this network: a zstd
tar of the page's files. A motion naming an archive not held here, a blob of another kind, or the
archive the network serves already is refused before anyone votes. Enacting it keeps the record at
`web`, the archive and the one before it, and holds both, each on a line of its own
(`web/<archive>`), letting go of any older one. A vote for the one before goes back to it with no
bytes to send. `Web` answers the record, and valset announces it at the subscriptions role
(`valset/web`, the contract's `Adopted`) once the vote passed, so whoever waits for it need not ask.
`LinkEnds { paths, page }` answers `Comes` for `web`, `core` and `rules`, the addresses it announces at, and null
for any other path (the link_ends contract, `store::ends`).
`WebUpdate { previous, archive }` is `Web` for a vote that may wait: it names the web app it takes the place
of, so a vote opened before another web app was put up is void from then on, as a `CoreUpdate` is by its
`previous`, and one passed late never brings an old page back. `Web` names none, and is how a person goes
back on purpose.
Nodes read it as the block that wrote it applies, take the archive from the network's blobs and
serve it in place of the page they had.

The page runs with the authority of whoever opens it, their keys included, so only this vote puts
one up. A followed network's web app arrives through release (`crates/app/release`), which fetches
the archive, and release's ring account asks the validators for the vote; a network that runs no
release asks for its node's pack's on the Software page (`crates/app/software-view`). `web::FILE`
names the archive in a pack, whose founding procedure casts this vote on a new network. `Motions`
omits it, as it omits protocol votes; `Ballots` lists it.

## Who is told that a vote waits

A vote waits until enough validators answer it, so each one it waits for has to hear of it. This program
owns that fact, and tells it through the notifications role (`src/notices.rs`): each motion that can still
pass is one object, `vote/<the hex of its bytes' sha256>`, related to every account that manages a
validator still to vote. An op that moves a vote or a seat books the telling for the next block, as an op
of this program's own (`Tell`), and that run reads the accounts anew. So a notice goes back as its
recipient votes, as the motion passes or is taken back, and a new validator hears what waits already. A
motion that can pass no more, since the block it names has come, is worded no longer from that block on
(`Words` answers none, as `Waiting` leaves it out), and its notice goes back as `Lapse` ends it. The
notice names who voted first as the one who proposes it. A validator whose node key sits on no managed
agent has nobody to tell. A motion people were asked to vote for ("Asking for a vote") has no notice here
beside its request. The words are read from here when a notice is shown (`Words`), and its link
opens the vote in this program's own view. The network votes the same where nothing fills the
notifications role, where what fills it refuses a report, and where the identity program refuses to say
who manages whom: the telling is a run of its own, so a notice never costs a vote.

### Links to a vote

`vote/<the hex of its bytes' sha256>` is the link of a vote, whoever it is asked of. `LinkPreviews` answers
what the motion changes, and `LinkStandings` how it stands: how many agreed of how many it takes, then
whether it passed, passed in part or did nothing, with the time of the last block that moved it (`moved/`).
A person asked for a vote reads there that two of three agreed already, on a page of another program that
knows nothing of votes.

`valset_contract::voters` is the one place that says which accounts cast these votes, read from
`Validators` and identity: the manager of a validator's active computer account, and a user who holds the node key
themselves. approvals asks it who may sign a request for a vote.

`Door` answers whether any computer may enroll.

`QueryPolicy` answers whom the network answers, which `Motion::Queries` moves: `Signed`, any key that signs
its query; `Open`, unsigned queries too; or `Closed`, its own accounts and computers alone. A stranger
who may let itself in reads everything, so closing takes both doors: the same op shuts this program's, a
vote to open it is refused while the policy stands, and identity makes no account without an invite.
Neither opens again by itself. `Closed` is refused before `abi::version::Version::Closed` is in force,
since a node from before it goes on answering anyone. `Motions` and `Ballots` leave a vote for it out,
because a reader from before it decodes neither page with it in; `Waiting` carries it. It hides nothing
from whoever is in: what only some of them may read is sealed.

## Settings

A number the network runs on is this program's to hold and the validators' to move:
`Motion::Setting` votes one, and each has a query of its own that answers what is in force. A
network founded on `abi::version::Version::Limits` or later ends this program's params with the
settings it founds with, by name, so the answer holds before any vote too. A vote is refused where
the epoch it would end runs below the version whose nodes read the setting, so a network never
holds one nothing enforces.

- `Limits`, from `Version::Limits`: the fuel a frame may spend, the memory a run may hold and the
  fuel a block may spend, voted together so no block runs on half a vote, or none at all: a network
  runs with limits or without. `Limits { now, next }` answers them. A vote under `Limits::LEAST` is
  refused: the vote that raises them again has to run on them.
- `BlockTime`, from `Version::Growth`: the milliseconds between blocks. `BlockTime { now, next }`
  answers it. A network founded before that version has no row, so `now` is null and its nodes keep
  the founding block time until a vote moves it.
- `PreparationMemory`, from `Version::Prepared`: the bytes a validator's node may use to prepare one
  new program code before it signs that it did (programs' README, "New code is prepared first").
  `PreparationMemory { now, next }` answers it, and before any vote it is abi's
  `PREPARATION_BYTES`. It is the network's and not each node's own: were it larger on some, they
  could be a quorum for code the others cannot prepare. No bound stops a vote that raises it again,
  since a vote runs no new code.
- `MemberCap`, from `Version::Growth`: the most members `Enroll` admits, 1 to `MAX_MEMBERS`. This
  program alone enforces it, at once; the kernel seats whoever `Members` answers. A cap below the
  membership removes no one and refuses the next to join. `MAX_MEMBERS` is no network's choice: it
  is how many signatures fit the message a finalized block travels in.

All but `MemberCap` are in force from the first block of the next epoch. As an epoch closes the
kernel asks `Settings` and is told what the next one runs on, as a table of names and bytes: a new
setting is a new name an older kernel skips, and a name the table leaves out changes nothing.
`Waiting` alone lists these motions.
