# conformance

Proof that a program fills a role the kernel or a node calls: `programs`,
`validators`, `identity`, `awaits`, `halo`, `scheduler`, `ownership`, `blobs`,
`crosspond`, `sessions` or `access` (`abi::role`). The suite runs your
program's native `program::Program` over `MockHost` and speaks only the role's bytes:
it encodes `abi::role` values, hands them to your program's own decoding,
and reads the answers back as the role's replies. It checks the contract,
not how you keep your state.

`labels::read::<P>(host, reader, paths, limit)` holds every program to the link_previews contract
(`store::labels`) as a view meets it: it writes the reader's query, encodes it by the program's
own schema section, asks the program and reads every page of its answer back, refusing a cursor
answered twice. `labels::read_by::<P>(paths, limit, answer)` is the same over any answerer, a
`MockChain`'s `query_bytes` for a program that awaits.

`answers::<R, P>()` holds the program `P` to a role `R` of `crates/roles`: each op and query of the
role at its own tag and read as the asker writes it, and each query answered by the reply the role
says. It needs no fixture, and every program that fills such a role calls it in its own tests, the
one that ships and the one that replaces it. What `P` has beside the role is no part of it: a
role's tags end at 127, and a program that fills one starts its own at 128. What a program
may leave out, the role names in its `Interface::OPTIONAL` as features, each whole or not at all. A
program without one says so in its `Program::LEAVES_OUT`, and has nothing at the tags of that feature.
The role's crate is held too: it is named after its role with `-role` behind it, says `BY_ROLE`, and its
features name only what the role asks, each request in one feature at most. A program in `access`, `halo`,
`identity`, `ownership`, `programs` or `validators` implements the trait `followed` as well, since what
computers keep is read through these roles.
A role's `run` passes over the rules of a feature that the program leaves out. The suite of `halo` needs
three of them for every rule, since it sets its network up by them: `joining`, `owners` and `permitting`.

```rust
#[test]
fn answers_what_the_notifications_role_is_asked() {
    conformance::answers::<notifications_role::Contract, my_notices::Notices>();
}
```

`followed::<P>(host, env, &query)` asks `P` by the trait `followed` and answers what it said with the
rows the answer was read from; it panics where nobody could follow the question.
`heard_to_change::<P>(host, env, &query, change)` proves that whoever follows a question hears of
`change`: the answer becomes another, and one of the program's own rows that `followed` had named
moved. A program calls it once for each question of its role that code on a computer follows.

## Filling a role

1. Implement `program::Program`. Your `Op`, `Query` and `Reply` hold the role's variants at the role's own
   tags with the same fields, and your own start at tag 128. A program that has nothing beside the role
   takes the role's types as they are (`type Op = identity_role::Op`). A programs or validators program's
   `init` takes the role's `Genesis`.
2. Add `conformance` as a dev-dependency and implement the role's `Fixture`, where it has one: the few
   things the role leaves to your program.
3. Call the role's `run` and `answers` in a test.

```rust
use program::MockHost;

struct Mine;

impl conformance::identity::Fixture for Mine {
    type Program = my_identity::MyIdentity;

    /// A founded host, whose verifier takes every signature.
    fn host(&self) -> MockHost {
        let host = MockHost::default();
        host.borrow_mut().verifier = Some(Box::new(|_, _, _, _, _| true));
        host
    }
}

#[test]
fn fills_the_identity_role() {
    conformance::identity::run(&Mine);
}
```

`conformance::env(program, height, origin, sender)` builds the env your
fixture's ops run in. `tests/reference.rs` runs the suites on the
reference programs (`identity`, `valset`, `programs`, `awaits`, `halo`, `scheduler`,
`ownership`, `access`, `blobs`, `sessions`, `crosspond`). `crates/testing/other/<role>` is a second program for the
role, unlike the one that ships in what it keeps and how, that the same suite holds in its own tests: `access`,
`awaits`, `blobs`, `crosspond`, `halo`, `identity`, `ownership`, `programs`, `scheduler` and `validators`, and of
the roles that only programs and screens ask, `encryption` and `mls`. The tests of `other-access` run it with
the identity and ownership ones in one network, beside a program that asks them.

## What each role is held to

Each rule is a public function of its role's program, so a failing one
names itself; `run` calls them all, each on a fresh host.

**identity**, by the role's own ops and queries alone, what the kernel and a node are told read beside
what whoever asks is: only the system registers a program, once for good, and a renamed one keeps its
account; a key or a program nobody knows holds nothing; a key acts as the account it is on, joins one by
the consent of a key on it, acts for nobody once it is removed, though `ActsAs` still says what it signed
before, and reads and signs nothing where it only reads; a suspended account does not act until it is
resumed, a revoked one never again; an agent is its manager's to change, runs by the program its script
calls and by no other, answers whom it was told to, and acts as whoever it is under; a block stands until
it is taken back; `Who` knows an account however it is named, `SetAccount` changes it whole or not at
all, and `Find` lists by number, a page at a time, just those of the list asked for; a linked network's
user is one account here, whatever they are called there, and a computer has the one halo gives it; what
happens to an account is announced by the kinds that others listen for. A device is let onto an account
by a code, and an invite lets one in, once. A guard is listed as one, and from the first on no other key of
the account makes another. Nobody acts as somebody who let them do nothing, and nothing is said to be done
for them; whoever somebody agreed to ahead (`AgreeAheadTo`) is told as that. What more a person may let
another do is the program's own, so `ActAs` is held by its own tests. A rule about a feature that a program
leaves out (`LEAVES_OUT`) isn't asked of it: `other-identity` leaves out seven and shows what whoever asks for
one is told. The fixture is only the founded host.

**validators**: a network is founded with its validators, each a computer at its address, and answers whom
it reads to, everybody until its founding says less, and how long a block takes; an invite lets one computer
in, once; a computer is answered as its node tells of it, and all of them a page at a time, no more than the
cap; the vote seats one that is in and unseats it, but never the last; however many seats change in one
epoch, a phone or a linked network that goes by the validators can take the ones answered after from them
(`validators_role::follows`), whether the program refuses what would break that or does it later; halo alone
says that a computer is out for good. A vote stands until it is taken back or passes, one for what passed
since opens nothing, and the person whose computer validates votes for it; what a vote sends comes from the
vote, and whoever waits for its end is told. A web app the vote puts up is served and told of. The fixture is
only the chain, with nothing founded.

**programs**: what was founded runs, its screens listed apart, and each role is answered with the program
that fills it; a code runs from its height and not before, over the code the change expects there; what is
taken off runs until its height, and its hooks go with it; one the kernel refused leaves the code that ran;
one that waits to be prepared is named to the kernel and runs for nobody, and only a validator says that it
prepared it; a change taken back never lands. A name is changed by whoever holds it or by the vote, which
takes the place of an account's change; what fills a role changes its code alone without the vote; a renamed
program is found by its old name and keeps its holder; an account that the vote lets update every name does
that and nothing else, and that it was let is told once. A change lands after what it needs and not without it, several go on without what no
longer stands, and an account hears of several once the last is over. What a code carries is read out of it,
the changes a page at a time, what became of each is told at its name, and a name kept from a reader is in no
answer to them. It has no fixture: `run::<P>()` founds the chain.

**awaits**: the kernel's `Park` and `Close` are refused `unauthorized` from
a signed frame or a program; `Park` opens one ticket per call, opened at the
parking height, and resumes nothing; only the
called program resolves its ticket (anyone else is refused `unauthorized`),
which closes it and resumes its frame with the answer, a refusal included;
a `Resolve` of a ticket no longer open is no refusal and resumes nothing;
`Close` drops that frame's tickets alone and resumes nothing; a work whose answer is not its end is waited for
until its end is said (`Hold`, `End`). The fixture is only the founded host.

**scheduler**: `Book` is refused `unauthorized` from a signed frame or the kernel, and `invalid_input` for a
height not after the current one, and a refused one keeps nothing; a program's `Book` answers a new entry id,
and the entry names that program as its scheduler; only that program cancels the entry (anyone else is
refused `unauthorized`), which removes it from `Due`, and a cancel after a refused run is refused
`wrong_state`; only the kernel sends `Ran` (anyone else is refused `unauthorized`), the entry of a refused run
keeps the receipt and leaves `Due`, and a second `Ran` is refused; a run in turn is an op of the asker's own,
answers no entry and is told of to nobody; a refusal is told to whoever asked to hear of it (`told`), in a run
of its own, and to nobody else. The kernel's own read of `Due` lists every entry due by the height that has not
run, oldest height first and then in the order made, so one whose block was missed is still due; it cuts its
own page when no limit is given, and goes on after an entry that has run since. The fixture is only the founded
host.

**halo**: a lane is opened by the vote or by the program it is named under, and nobody else; a computer is
whose it asked to be once they say so, and all are answered a page at a time; the vote alone lets a program do
more on computers (`Permit`), and takes nothing from it that it may do. A program works where a computer's owner put it,
for whom they name; more accounts are let in beside those; what a placement names is answered
before it is sent, so that whoever signs reads what it does; a power more waits for the owner of each computer
the program works on; a slot its computer gives up ends with all the owner let it do, and one its computer
cannot run is not among those that run. A person approves a command, and the computer reads it as they signed
it. A computer taken out leaves nothing, and whoever ran there hears of it. The rows a halo proves are what the
role answers, and whoever follows an answer hears it change. A computer lists itself as the halo binary does,
by the carrier's acts, so the fixture is only the founded network.

**ownership**: a `Guard` is refused from a signed frame or a program and records nothing; a claimed
create is its writer's, recorded under the key the kernel looks for (`record_key`), and then takes only
their writes and deletes; a key no one claimed takes anyone's and gets no record; a run refused for one
key records none of its creates; a deleted key has no record and is its next creator's; an item handed
over takes the new owner's writes and no longer the former's, nor those of whom they had let in; its owner
alone lets others write it (`LetWrite`), and then the guard and `Rule` say the same;
items of one owner that let the same write link to one policy, never to somebody else's; a policy is known
by its number, `Rule` says another number or revision once who may write has changed, and `Policies` lists
an owner's by number, a page at a time; an item asked for by its name alone is refused with its whole key;
a program says whose rows of its own are and who writes them, moves an item to another key, hears through
the trait `resource` of each that changed hands, whatever it makes of that, and keeps them all under
another name; the validators' vote acts as every owner; a group nobody made holds nobody. It has no
fixture: `run::<P>()` founds the chain, with nothing said, and the program beside it whose items they are.

**access**: with no name listed every reader reads everything; a listed name (the fixture's `list`) is
unread by every reader its list does not admit, a key no account holds and an unsigned read included, and
read by the one it admits, by key or by account; `account` is the one the reader acts as; each listed name
is judged alone, and `Readable` says what a node is told. Of writes: a key no list covers is everyone's;
its owner, or the program whose key it is, says who writes it, lets some in and takes some out
(`SetList`); a list covers what stands below its key, goes with a deleted key, moves with `Move`, and stays
its program's under another name. Each time the kernel's `Check`, `JudgeOwn` and `Writers` say the same.
Which list decides where several cover a key is the program's own to say, so the suite sets one alone.

**blobs**: an account's put answers its bundle's number, counted up from 0, and
is kept in the rows a node and the kernel read themselves (`blob::contract`: `bundle_key`, `index_key`, `NEXT`);
a key that acts as no account puts nothing; only a current validator's key receipts a bundle,
once, and the bundle's row names it; a quorum's receipts hold its blobs from that block and not
before, in `Held` and in the row; a bundle whose every blob a held bundle names is held from its
own put, with no receipt, and keeps them held once the earlier one is let go; only its putter's
`Taken` ends custody of a blob, and only of one that stays readable without its bundle, as the op lands
or, of a long list, in runs of the program's own after it; `Release`
ends one kind in the sender's own bundles from `from` up to `to`, a page at a time, and leaves the
rest; a put ends as its bundle is held or let go, and whoever waited for it hears which. Where the program
has the feature `storages`, bodies stay with the validators until a storage is listed, a storage stands as the
program that runs it says, and a quorum that says one page stows it and moves the pass. The suite seats the
validators, so the fixture is the founded host and, for storages, how the network comes to keep bodies in one.

**sessions**: only a program declares a room's session, which starts at tick 0 from an empty
state; one its program ended, or whose program no longer runs, reads `ended` and takes no claim;
only a member node claims, one at a time; its leader alone releases it, and past two periods
with no commit another may claim it, as nodes count on; a commit is its leader's, goes on from
the tip's tick, state and presence, by the code the program runs, with ticks inside its range and
inputs signed by keys that acted for their accounts since the commit before (identity's `ActsAs`),
or is refused and moves nothing; it moves the tip, keeps the log as a blob and derives every root
from it; a tick the kernel runs to the root its
node signed is not settled, and one it runs to another voids its commit and those after, unseats
its node and puts the tip back; a voided range is committed again first, with its same inputs;
`Sessions` and `Commits` go on after the last they answered. The suite answers for the
validators, identity and programs roles, so the fixture is only the founded host.

**crosspond**: a link no one made is `None`; a link the fixture's `link` makes answers its network and name,
open; `To` answers every link to one network and no other, and the same ones whatever the page; every link is
listed with the roles it reaches, and the trait `crosspond` answers of the same links, since one program
implements both; only the program in a role sends as that role. Of the features a program has: a packet is
pending until it is answered, whoever says that a card changed is heard, a network the founding offers is named
until it is linked, a role is opened to whoever reaches one like it, where a network meets is `None` until it
proved it, and the vote closes every link and whoever waited hears. How a link is opened, proved and carried is
between the two networks' own programs, so the fixture makes one.

## Repository overview

proof that a program fills a role the kernel or a node calls (`programs`, `validators`,
`identity`, `awaits`, `halo`, `scheduler`, `ownership`, `access`, `blobs`, `sessions`,
`crosspond`), native over `MockHost`: a program takes it
as a dev-dependency, implements the role's `Fixture` and calls its `run` in a test; see
its [README](README.md)
