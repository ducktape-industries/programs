# Roles, accounts and updates

The kernel knows the programs it calls by the role each fills, never by
their ids. Each founding program names the roles it fills, and the programs
role keeps the table from then on; every call the kernel makes goes to the
program that fills the role, speaking the role's interface: what the kernel itself asks and reads is
ducktape's `abi::kernel`, what a node asks through `$carrier` is `abi::carrier`,
and each program's own ops, queries and rows are its contract crate here
(`crates/system/<name>/contract`, `crates/app/<name>/contract`,
`crates/halo-extension-<name>/contract`: the program's whole `Op`, `Query` and
`Reply`, which the program re-exports), or, for blobs,
ducktape's `blob::contract`. The kernel's own asks (identity's
`RegisterProgram` and `RenameProgram`, awaits' `Park` and `Close`,
scheduler's `Ran`, ownership's `Guard`, access's `Check`) reach a program's
`Program::kernel` and are no variant of its `Op`: no signed frame or program
sends one, and their tags stay reserved in that `Op`. A host using the earlier envelope sends
that role’s inner ask as `Execute` with the system origin and sender and a direct cause. The SDK
decodes it by the receiving role and sends it to the same handler as `Kernel`. The programs in
`crates/system/` are one implementation of each. The scheduler role
(`crates/roles/scheduler`) is optional to the kernel: on a network that fills
none, nothing scheduled runs, and what a program tells in later blocks is
refused, so nobody takes a program off a computer (halo's `Unplace`). The
egress role is optional and the kernel
never calls it: programs ask it by the trait `crates/traits/egress`, a node reads it, and
`crates/app/egress` fills it.
The ownership role (`crates/roles/ownership`) is optional: on a network that
fills none, no write is guarded. The crosspond role (`crates/roles/crosspond`)
is optional and the kernel never calls it: the host lets only the program
that fills it send a message as a user of a linked network, and
`crates/system/crosspond` fills it.

## The roles

| Role | Filled here by | What the kernel does with it |
|---|---|---|
| `programs` | `programs` | at founding, writes its params (`abi::kernel::programs::Genesis`: every founding program and view, the founding hooks and the role table the founding programs declare, `roles`); at each block, before any frame, asks `At(height)` and admits, swaps or drops programs to match the answer, then asks `Hooks(height)` for the programs it tells of each frame the block carries ("Hooks", below). Before it admits, it asks `Renames(height)` and renames in place each `(from, to)` while `from` runs, `to` does not, and `At` lists `to` and not `from` ("Renaming a program", below). From `abi::version::Version::AsOne` on, where the answer brings code that does not run, it asks `AsOne(height)` for the sets of programs whose changes land as one, and takes in each set whole or not at all; an answer that names a program twice, or one `At` does not list, leaves the roster unread as a refusal does, and of height 0 the role answers no set, by which a build that knows the question is told from an older one. Whenever the roster changes it asks `Roles` and keeps the answer as the network's role table, which every `Env.roles` carries; it refuses an answer that leaves a required role unfilled or names a program that is not running, and keeps the table it had. At a height a scheduled change lands (`Lands(height)` names that height), from `Version::Told` on, it ends by telling the role `Landed { refused, roles, waits }`: each program whose change it refused, by the names that hold after the renames, and each role it refused to the program that was to take it, both with the reason, and each program whose change it takes in at a later block, a role given to it with it; or `Refused` when it could not read `At`, `Roles` or `Renames`. The role keeps the old code of what was refused, goes on naming what waits, and is told again at every block that began with something waiting for room, and, from `abi::version::Version::Prepared` on, at each block that changes what waits for the validators to prepare it. Its refusal of this ask undoes its own writes and nothing else. A program that takes this role takes the name `programs` with it: a view learns who fills the roles from the program of that name (`crates/sdk/view/src/seats.rs`), though the kernel, a node and the app go by the role |
| `validators` | `valset` | at founding, writes its params (`abi::kernel::validators::Genesis`: the founding validators and the member cap, the most members it admits until a vote moves it, 1 to `MAX_MEMBERS`, then the founding record, and from `abi::version::Version::Limits` on the settings the network founds with, by name); at founding and on the last block of each epoch, asks `Validators` and `Members`: it seats the Validators for the next epoch and tracks the Members (a Resident follows the chain but never votes or proposes). The cap is the program's alone to enforce; an answer of more members than `MAX_MEMBERS` seats no one new. From `Version::Limits` on it also asks `Settings` on that block: a table of names and bytes, what the next epoch runs on as founded or as the vote moved it, of which it puts in force the names it knows (`LIMITS`, what a frame, a run and a block may spend, or none; from `Version::Growth` on `BLOCK_TIME_MS`, the milliseconds between blocks; from `Version::Prepared` on `PREPARATION_MEMORY`, the bytes one preparation of new code may hold) and skips the rest; a name the table leaves out, or a program that refuses the question, changes nothing. `Genesis.queries` is whom the network answers (`QueryPolicy::Signed`, any key that signs; `Open`, unsigned queries too, run as the empty key, `abi::Origin::unsigned()`; `Closed`, from `abi::version::Version::Closed` on, its members and the keys identity reads as an account's (`ReadsAs`) alone); each node asks `QueryPolicy` before it answers one. A node of a closed network still answers anyone what the code of a program declares for it (`Program::anyone`, the [programs guide](../crates/system/programs/README.md)). A network founded before the policy holds no row and answers `Signed`. The node (`ducktape run --join`, `invite`, `vote`, `halo`, `leave`) signs the role's `Op` with its identity key. A founding validator can start without a direct address (empty `Member.halo` at genesis). Every supplied registration is a host:port other members can dial: genesis, `Enroll` and `SetHalo` refuse unspecified and loopback hosts. `HaloCleared` (tag 7) lists keys without a direct address for node and egress seating, including a founder with no registration and any member that signed `ClearHalo`. Pinning core or setting this program clears no member |
| `identity` | `identity` | as it admits a program (at founding, and later off the programs role), executes `RegisterProgram { program }` with the `System` origin, and as it renames a program in place ("Renaming a program") first executes `RenameProgram { from, to }`, which moves the program's account to the new id: a refusal leaves the program under its old id for that block; for each signed frame asks `Account(key)`; for each message and reply asks `OfProgram(sender)`, and for a message a program sends as another account asks `Runs { program, account }` |
| `awaits` | `awaits` | when a frame parks waiting on calls, sends `Park { frame, program, calls }` with the `System` origin, and `Close { frame }` when the frame finishes or the programs role changes its code; the role opens a ticket per call, and a `Resolve { ticket, answer }` from the called program makes it hand the frame its answer through the host's `Resume`; a ticket has no deadline. A refusal of `Park` fails the frame. An open ticket's caller and target follow a rename ("Renaming a program") |
| `scheduler` | `scheduler` | at the end of each block, after its frames and hooks and before the epoch step, asks `Due { height }` page by page (the kernel is answered every entry due by that height that has not run, oldest first, then those whose time the block has reached, and with no limit the role cuts its own page; on a network with limits it asks for one entry at a time while the block has room, and is answered the oldest of each account in turn; anyone else is answered that one height's entries) and, for each entry still due (`Entry { id }` asked again first, so a run that cancels a later entry of the same block holds), runs `payload` on `target` as the program that scheduled the entry would send a message: `Origin::Program(scheduler)`, that program's account, `Cause::Scheduled { entry }`, the network's per-frame limits; a refused run undoes only its own writes. It then sends `Ran { entry, receipt }` with the `System` origin, and the role keeps the receipt on the entry of a refused run and drops the entry of an applied one; the block does not carry it. A receipt the role refuses is sent again with its outcome alone, from `Version::Told` on. A program sends `Book { when, target, payload, told }` (`scheduler_role`): `When::Height(height)` (`ctx.schedule`); `Time(time)` (`ctx.schedule_at`), a moment of the block clock in ms, for the first block at or past it whatever a block takes there; `ThisBlock`, the end of the block it asks in; or `InTurn` (`again_in_turn`), for an op of its own that nobody waits for, which stands in the network's one line of such runs, one of them a block, the programs taking turns. Where `told` is given (`ctx.schedule_told`) and the run was refused, the role sends it `told` followed by `RunRefused { entry, refusal }`, in a run of its own. It is answered with the entry id, or null for a run in turn, which has none. The ops `Book` took the place of (`Schedule`, `ScheduleAt`, `ScheduleTold`, `ScheduleInTurn`) are still taken from code built before it. The role takes the scheduler from the origin, so a program schedules only as itself, and refuses a height not after the current one, so a run lands in its own block only where its program asked for `ThisBlock`: after what the same account has due before it, or in the next block where this one has no room left. Only the scheduling program sends `Cancel { entry }`, before the run. A due entry's scheduler and target follow a rename ("Renaming a program"); a refused entry keeps the ids it ran with |
| `egress` | `egress` | nothing. Its placed code, on each node halo places it on, follows the requests elected to that node, calls each one's service by the endpoint its owner set, and signs `Answer { id, answer }` (for a request that asks `Delivery::Events` or `Delivery::Batches`, a `text/event-stream` response's events instead, as `Event { id, seq, data }` in frames sent as the events arrive, without waiting for a block to carry the frame before, then `EndStream { id, events, end }`). Which nodes run it is halo's fact, read at each election, and no node says what it serves. A program asks `ServingPage { service, page }` for the nodes that would be elected (those halo runs egress on with every grant the service's endpoint needs, that its `Servers` or `Assign` admits, and whose slot's halo terms take some account), and calls the role with `Request { request, delivery, wait }`, which a node answers whose terms take the account it is sent as. An `Events` requester hears each event as its own op, `deliver` followed by the encoded `Event`; a `Batches` requester hears `deliver` followed by an encoded `Vec<Event>` for each nonempty contiguous request group made ready in the delivered frame (including retained events whose gap fills), without waiting for another frame, and its call answers the stream's end: `Complete` as the encoded `http::Response` with the stream's status and headers and an empty body (what a whole `Http` reply answers too, so the call decodes one type either way), a cut as a refusal; each event moves the expiry of a request that named a `wait` that many blocks past it. `seq` counts from 0 per call the node makes, and the requester hears each `seq` once and in order whatever order the frames land in: egress keeps an event that lands before the one due until the gap fills, drops a repeated `seq`, and takes a `seq` back at 0 as the node calling the service again after a restart, which drops what waited and voids what came before. It holds an `EndStream` until the requester has heard every event the end counts. An event the requester refuses is passed over, and the next one is heard. A relay is answered whole, and asking one with `Delivery::Events` is refused. A request that names no `wait` has no expiry: it stays open until its node answers it, its caller withdraws it, or its node loses egress's placement, however many blocks that takes. For one that names a `wait`, the egress program schedules its own `Expire { id }` through the scheduler role that many blocks on and cancels it when the answer comes; no node signs an expiry |
| `crosspond` | `crosspond` | nothing: it calls no op of the role. A user of a linked network is an account identity issues for the link (`Kind::Foreign`), and identity's `Runs` lets only the program bound to this role act as one. `crates/system/crosspond` keeps the links to other networks, commits the packets its accounts send at `crosspond_contract::commitment_key`, which the nodes' relay carries over halo's `ducktape/crosspond` lane, and runs each packet another network delivers, once its light client proves the packet, on the program bound to the packet's port role (its [README](../crates/system/crosspond/README.md)) |
| `blobs` | `blobs` | when a program reads a blob (`blob_get`) that no program holds, asks `Held { blob }`: the blob is served only once a bundle naming it is held, which it is from the receipt that brings two thirds of the current validators, or from its own `Put` where held bundles name each of its blobs already: nobody receipts that one, and an earlier bundle may be let go right after it with no moment in which the blob is not served. The node watches the role's writes: it gathers every bundle put, and a validator's node receipts a bundle once it holds every blob. Once the vote listed a storage it reads the list and how many copies are asked too (`Storages`), and each validator's node says what was held before, page by page, which a quorum of them stows (`Stow`; ducktape's README, "Stowed blobs") |
| `access` | `access` | while a program fills the role, before every op it executes (`ProgramCall::Execute`; not a reply to a program's message and not a run by the chain itself), asks the target program `ProgramCall::Access(payload)`, which answers what the op needs: `Vec<Need>`, each `Need { key, action }` with `Action::Write` or `Action::Delete`. With any need, it asks the role `access::Ask::Check { program, actor, needs }` as the chain, in the same unit as the op: the check may send no message, and its refusal refuses the op. `actor` is the sender's account and, for a message from a program, that program too (`Party::Account(n)`, `Party::Program(id)`). "Who may write a key", below, has the rules |
| `ownership` | `ownership` | once a run (an op, a resumed op, a reply) that wrote keys returns, and before anything it emitted runs, asks `ownership::Ask::Guard(Guard { program, origin, sender, writes })` with the `System` origin: the frame's origin and sender, and each key the run created with a claim or changed while the ownership program held a record for it (`Write { key, claimed, existed, kept }`, once each, in key order). A key is shared unless the write that creates it claims it (`HostOp::SetOwned { key, value, kind }`, the SDK's `set_with` and `Map<K, Owned<T>>`); the host knows a key is recorded by reading the ownership program's state at `abi::kernel::ownership::record_key(program, key)`. A run that claimed no new key and changed no recorded key makes no call; the kernel's own runs, the validators' messages and the ownership program's own runs are never guarded. The guard may send no message, and its refusal undoes the run. `crates/system/ownership` records each claimed key's owner (the account the frame acts as, or the program when it acts as none) and the policy its owner's defaults choose (kind, then program, then everything, then the owner's "Only me", which admits only them; `Query::OnlyMe` names it once made, and the open policy is only what an adopted row that anyone wrote keeps; neither is ever edited, switched or retired), and admits a change or delete only where that policy admits the actor. A program moves a record between two of its own keys with `Op::Moved { from_key, to_key }`, sent in its own message as its own account (files, when a guarded path moves). `Offer { to }` and `Withdraw { to }` from a giver and `Take { from, keys }` from a taker, each sent in its own message as its own account, move records from one program's keys onto another's, owner and policy kept (chat's history to conversations). A program that implements the trait `resource` is told of each `Transfer` of a key of its by the trait's `ChangedHands { key }` (forge, which lists repositories by owner), and one built before that by the bytes its `Watch { deliver }` named. A renamed program's records stay where they stand: the kernel and the program read them through `abi::kernel::ownership::follows_key`, and its policies, defaults, offers and watches follow it too ("Renaming a program") |
| `halo` | `halo` | at founding, writes its params (`halo_role::Genesis`: the founding lanes, given ids in order from 0, each `Founded { name, cap, pinned }`); at boot and after any block that writes the role's state, the node asks `Lanes` and serves halo's lanes by that table: a lane's name to its wire id, the class its streams are served at most, whether it is served, and whether it is pinned. Only the validators' vote (`Motion::Role { role: "halo", op }`) changes it: `Open` lists a name at the next id, unpinned, `Set` changes its cap or pauses it, `Close` unlists it, and no id is handed out twice. A pinned lane is never paused or closed (`invalid_input`, refused as the vote enacts it): this repo's founding pins `ducktape/blobs`, over which a node fetches the blobs it needs to apply a block, so no vote can cut a node off from the block that would undo it |
| `forge` | `ducktape-industries/forge` | nothing: the node and the kernel call no op of the role. `ducktape vote` asks it `Compare` before it signs a programs vote that Sets or Publishes a program, to hold the new code to the lineage of the live one, harness asks the same by the `forge` trait before an agent schedules or votes for one, and `git duck create <name>` creates the repository there. Optional: with none bound, whoever may Set decides the lineage and `git duck create` takes a repository's whole link |

The template fills more roles than these, and a program added later may bring one of its own. The
kernel calls none of them: each is an interface other programs, views and nodes ask by its name
(`notifications`, `subscriptions`, `approvals`, `rooms`, `sessions`, `transcripts`), or finds code by (`sidebar`,
`languages`), or that says which key a person is sealed to (`mls`) and keeps the keys of what programs encrypt
(`encryption`), or opens the pages of (`software`, where what the network runs is shown and updated; asked nothing, it is a
name and the path of a page, `crates/traits/software`), or takes into a call (`voice-agents`, the program an agent speaks
by there; asked nothing either, it is what the two screens say to each other, `crates/traits/voice-agents`), or knows a kind
of thing by (`pages`, which keeps the documents people write; asked nothing, it tells a list that a link leads to one,
`crates/traits/pages`), or names as the one that takes the turns of a coding agent (`acp`, the program that speaks the
Agent Client Protocol; asked nothing by that name, each adapter answers who fills it, `crates/traits/acp`), or the port a linked network's packets
arrive at (`crosspond/messaging`, `crosspond/profile`). What programs and views ask of such a role is
its trait ("Traits", below), and what an installed app asks is the role's own crate ("What a role is
asked").

A program states the roles it fills in its own code, beside what it needs (`ducktape.requires`), so
whoever holds the code knows them: a founding, an update from another network, a person adding it. A
protocol role (`crosspond/<name>`) is stated once, by the versions the program speaks there
(`Program::CROSSPOND`), a trait's by the program implementing it (`Program::IMPLEMENTS`, below), and any other in `Program::FILLS`, which does not compile naming a protocol
role. A protocol role starts closed to every linked network and is opened network by network (crosspond's
`Accept`), unless the program's code states in the same section that it takes the role from every link
(crosspond README, "Protocol roles and carrying blobs"). Each `[[programs]]` entry of the founding file
a network starts from names the roles its program fills in `roles`, which `pack found` writes there from the code
(`crates/sdk/founding/founding.toml`, the template, names none, and a pack with two founded programs
that fill one role is refused); a program that fills none has no key:

```toml
[[programs]]
id = "valset"
code = "valset.wasm"
roles = ["validators"]

[[programs]]
id = "activity"
code = "activity.wasm"
```

## Traits: what programs of one network ask each other

A program that needs something done (a file committed, a notice sent, a model asked) asks a **trait**
for it, never the program that does it today. Each trait is a crate under `crates/traits`
(`files-trait`): its `Op`, `Query` and `Reply`, a Rust trait a program implements to take them, and
every version of the three as a committed record. A trait has the name of the role whose program is
asked (`files`). One whose `Within::IS_ROLE` is false is asked instead of whichever program an address
names, as `resource` is of the program that keeps the page or the room.

- **To implement one**, a program links the crate, writes its Rust trait and names it in
  `Program::IMPLEMENTS` (`program::implements!`). A role's trait is a role it fills from then on, so
  `FILLS` need not repeat it. A program that answers a role's trait only where it is asked by its own name, as
  acp and every adapter are by the provider an agent's settings name, leaves `roles` in its `Implements` empty, or a network that has nothing in the
  role yet would give it that one. The program's own `Op` and `Query` stay what its view
  speaks: a call by a trait is told from them by its first bytes and never reaches them. A trait whose
  work takes more than a block hands its `Ctx` over to be awaited with, and only an `Awaiting` program
  may wait there. A call by a trait does not pass the first line of the program's `execute`, so the
  SDK refuses one signed by a key on no account for every program (`implements::take`).
- **To ask one**, a program links the crate, says so once (`const ASKS = program::asks!()`, without
  which `calls!()` does not compile) and calls the crate's functions. It links no `-contract` of the
  program that answers. One that can do nothing with a program that speaks an early version alone
  says from which it asks, `asks!(files: 2)`, and `programs` then holds it back until the role's
  program speaks that one. One that does as well where the role's program is from before the trait asks it
  with `within::ask_where_known`, which answers none there, and names it in `Program::ASKS_WHERE_KNOWN`:
  then neither's update waits for the other's. That is for a program that has to go in early, as identity
  goes with `programs`; anywhere else, waiting gets a network the better answer.
- **A view asks as a program does**: it links the crate and asks the trait's question of its host
  (`host.query(files_trait::ask::Stat { .. })`, `crates/sdk/view/README.md`), and the view SDK asks
  `programs` which program fills the role, again whenever that changes. What a view asks by a trait it
  never asks beside a look of its own at who answers: a role nobody fills is an answer to draw.
- **A trait only grows**, at its end, as a protocol does. What a program was built before it answers
  with `UNSUPPORTED`, and so does one that has no such thing to offer: whoever asks handles that.
- **Who hears what a role's program announces** subscribes at the role
  (`subscriptions_trait::Place::Role`), not at the address of the program that fills it today, so it
  goes on hearing whichever program the vote gives the role to. An address names one thing of one
  program, and stays that program's.
- **`programs` holds the two together** as a change is scheduled. An asker is taken where the program
  that fills the role speaks one of the versions it knows, whatever later one it was built with, so
  nothing is refused over an op it may never send. An empty role refuses nobody, and is then filled
  only by a program those already running can ask. The program that fills a role goes back to code
  without the trait while nobody asks it by that, and no longer once somebody does.
- **Code says it where updates are judged**, so a network installs an asker only once the program it
  asks answers by that trait, in whatever order updates reach it and with nobody minding it. A
  program's interface names the traits it implements under one more op, `ByTrait`, whose tag is the
  byte a call by a trait opens with, and `calls!()` names the role of each trait the program asks,
  with an interface of that op alone. A view's code names each question and op it asks by a trait
  (`files/query/Stat`), since a view can't draw what it needs without the answer. To whoever compares the two (release, the Software page,
  `deploy_check`), a trait that is not implemented is an op nobody reads. A role the asker cannot do
  without stands in its `REQUIRES` too, or a network where nothing fills it installs the asker.

## What a role is asked

A call by a trait goes in an envelope that says so. The kernel, a node, an installed app and a command
ask without one: they send a role's program an op or a query as it stands, and they stay as they are when that
program is replaced. What they and everybody else may count on there stands in a crate of the role's under
`crates/roles` (`identity-role`), apart from the program that fills the role today: a part of its
ops, queries and replies, each at the tag it has had from the start. Two kinds of askers go by it.

**Every program and view** asks a system role so: `access`, `awaits`, `blobs`, `crosspond`, `halo`,
`identity`, `ownership`, `programs`, `scheduler` and `validators`. It links the role's crate, never the
contract of the program that fills the role, and asks whoever that is:

```rust
let known = ctx.ask_role(identity_role::ask::Who { are: vec![Reference::Account(author)] })?;
```

Two more are asked the same way. `encryption` (`encryption-role`) is asked by a program that keeps something
encrypted, on the chain and by its code on a device, and `mls` (`mls-role`) by the program at the role
`encryption`, which seals to the key of an account.

What such a program does beyond its role stands in its contract alone: what only its own screens send,
which others open by a link, and what older code still sends. A question is added to the role
when any program that fills it ought to answer it.

**An app or a command** stays on a computer as it was built, and asks the same questions of every network
it is opened on, for years. The few ops and queries it sends to four more roles, and the replies it
reads, have a crate for that:

| Role | Crate | What the app asks there |
|---|---|---|
| `notifications` | `notifications-role` | one notice finished (`Told`), the newest change (`Head`), what stands at a glance (`Panels`), and through which change the account's devices showed its notices (`Received`, asked and sent); it sends how far the account has read (`Read`) |
| `push` | `push-role` | how a device is woken (`Routed`, `Outbound`), its own enrollment (`Registered`, `Enroll`, `Unregister`), the cards on its lock screen (`Cards`, `RaiseCard`, `LowerCard`), and what its person saw (`SeenTo`, `Seen`); what a device and the network's sender seal to each other is there too |
| `sessions` | `sessions-role` | which computer leads a room (`Session`), and why none does (`Failure`) |
| `mls` | `mls-role` | the copies of an account's key left for its recovery words (`Words`), and how one opens |

The program that fills a role has what its crate holds among its own ops, queries and replies, at the same
tags and in the same shapes, and `conformance::answers::<push_role::Contract, Push>()` in its tests holds it to
them; so does any other program that is to take the role over. Tags up to 127 are the role's, and a
program that comes to a role with ops of its own starts them at 128, so that nothing the role is asked
later meets one of them. An op or a query is added to a role at a tag no program that fills it has, and
none that stands there is changed or taken away. One that the program there answers already is taken up at
the tag it has there, so that every network answers it as it runs (`OpensByLink` of `halo`). That tag may lie
below the role's last, which `INTERFACES_WRITE` takes for a tag used twice: write the record with
`INTERFACES_WRITE=breaking`, after the program's own record shows that tag with that name and shape.

What a network can do without, a role holds as features. `Contract::OPTIONAL` names each with its ops and
queries and with what nobody can do where it is left out, in a sentence for the person who asks. What
stands in none is what every program in the role answers. A program has a feature whole, or says in its
`Program::LEAVES_OUT` that it leaves it out:

```rust
const LEAVES_OUT: &'static [LeftOut] = &[LeftOut::of::<push_role::Contract>("seen")];
```

A question that has a plain answer where the feature is missing belongs to no feature, and every program in
the role answers it: `Renames` is an empty list where nothing is ever renamed, `Generation` is 0 where no key
leaves an account, and `Holder` is the vote where nobody holds the links. An installed app asks these on its
way to something else and stops where they are refused. `crates/sdk/conformance/tests/installed.rs` names each
question it stops without, and what it no longer does there.

Whoever asks for that feature there is refused, with `UNSUPPORTED` and the sentence the role gives it, and
all else goes on. The SDK refuses it; the program has no op or query for it. Both statements stand in the
interfaces the code carries, the role's with each program that asks it and the program's in its own, so no
other program's update waits for a feature that is left out. A feature that is missing and not stated is
one the program is still too old for: updates that ask for it wait until it is there.

The `ducktape` command, a node and a halo stay as they were built too, and ask by name: they write an op
or a query as JSON by the interface the program's code carries. The list in core’s `crates/program-client/src/asks.rs`
names each of these with what it reads of the answer: of `identity`, `programs`, `halo`, `validators`, `blobs`
and `forge`, and of the program `files`. `crates/sdk/founding/tests/asked.rs` holds every program here to
the asks of it, and the second program of each of those system roles (`crates/lib/other-<role>`) to the
ones that fail where they are not taken.

A role that nobody fills is an answer too: an app on a network without `push` offers no phone notices.

The roles are a table, not a fixed set of fields: `abi::Roles` maps a role's
name to its program, and the names core knows are constants in `abi::role`. A new
role is a new row. The programs role keeps the table (its `ROLES` map) and answers it with
`Query::Filled`, and the offices in it alone with `Query::Roles` ("Offices and seats", below). The roles in
`abi::role::REQUIRED` (programs, validators, identity, blobs, awaits and
halo) are filled for the network's life: the kernel calls programs,
validators, identity, blobs and awaits, and every node reads halo's lane
table. Any other role is optional: the kernel checks ops with access, and guards writes with
ownership, only while a program fills that role. Removing a program unbinds
every role it fills in the same block. Founding
refuses a role two programs name and a founding that leaves a required role
unfilled, naming it; a node refuses a network that records no roles. Only
the validators' vote changes the table, by publishing a program with the
roles it fills (`Change::Publish`, "Updating a program", below). Every
frame's `Env` carries the table (`env.roles`), so a program asks a role by
its name, `ctx.env().role(abi::role::IDENTITY)?`, never by a program id it
assumes; chat's roster does this (`crates/app/chat/src/origin.rs`).
`Env::role` refuses a role the network does not fill as `unsupported`;
`env.roles.get(name)` answers `None` for one.

### Offices and seats

A role is one of two things, and what a person is asked depends on which.

An **office** is a role whose program people trust with more than its own rows: who acts as whom
(identity), what code runs (programs), what leaves the network (egress). The app normally asks before signing
an op sent there by a page of a program in no office. It skips that question for a page of a program in an office.

A **seat** is a role that is there so that programs can ask whoever fills it: `messaging`, `rooms`, `files`,
`calendar`, `harness-provider`. It says nothing of trust.

Neither dispenses with what the receiving program says the person must read before signing. Its warning
(`describe::WARNING_SECTION`) can be for something they give away, such as a key to read as them, as well as
something they lose. The app combines that warning, what the roles ask and the need for a guard on one card
(the app's `crates/host/src/runtime/kernel/node/asking.rs`).

`programs` tells the two apart by facts others state (`programs_role::is_office`). The running code of
the program that fills a role names the traits it answers (`ducktape.protocols`). Core has a name for
each role that blocks and nodes act by (`abi::role`), and the apps in use find three programs more by their
role: `sidebar`, `profile` and `languages`. A role whose program answers the trait of the role's name is a
seat, unless it is one of those names. Every other role is an office, a protocol's
(`crosspond/<name>`) and one whose program's code can't be read among them. So a new trait asks
nobody anything, and a program whose op a person should confirm says so in that op's warning. A seat that is
asked nothing, because others only need to know who sits there, has a trait all the same, without which it
would be an office: `program::seat!("<name>")` in a crate of its own is the whole of it (`crates/traits/pages`).

`Query::Roles` answers the offices alone, since every app in use takes a role it finds there for one, and
looks up there the ones it knows by name.
`Query::Filled` answers each role with its program and which of the two it is: a page that shows roles,
gives them, or looks up whom a role's op goes to asks that one. What the kernel reads, and so `Env.roles`,
is the whole table. An update another network sent brings a seat its code takes on in the vote release has
people asked for, and an office too where the code comes along with an update that split it off
(`Program::SPLIT_OFF`), since the program that did the work before was trusted with it. Of any other office, and
of every role linked networks come by, it tells the account the channel rings, and a person chooses it on the
Software page.
`crates/sdk/founding/offices.toml` lists the offices of the programs here, each
with why, and `crates/sdk/founding/tests/offices.rs` holds the code to it.

## Who may know a program by name

A `<program>-contract` is what a program's own view and its own part on a computer speak, and all that code
built before roles and traits had crates still sends, so it only grows too. Another crate links it
only where no other program would do: one thing in two parts, as forge and forge-ci are, or a thing
that is still on its way to where it belongs. `crates/sdk/founding/tests/named.rs` lists each such pair
with its reason, or with what ends it. It reads the manifest of every program, of what a program runs on a
computer and of every view, and of all they are built from, and fails on any other pair and on one that is
there no longer. What the code says that it calls doesn't tell the two apart: an op written by a role's crate and
one written by the contract are the same bytes.

What sets a network up is among the pairs for good. `founding-procedure` and `starting-team` fill in the
very programs a founding file lists, and speak to them by their contracts, at the tags from the
start: a founding procedure is built from the newest source and runs over the programs of a channel,
which may be older. An op that only the newest of them takes would stop the founding.

The list in app’s `tools/known-programs.txt` is what app’s `tools/programs-gate.py`
reads the same way: the roles it asks with what for, and by itself each contract it links beside them.

## Who a frame acts as

The host resolves the sender once per frame, through the identity role, and
hands it to the program as `Env.sender`:

- a signed frame acts as the account its key holds (`Account(key)`); a key
  that holds none still runs, as no one (`sender: None`), which is how
  identity's own `Create` works, and the first line of every program's
  `execute` refuses it but for the few ops such a key sends by nature (the
  programs guide, §5); a key whose account does not act (a
  suspended program account) is refused, and the host rejects the frame;
- a message or a reply from another program acts as that program's account
  (`OfProgram(program)`);
- a message a program sends as another account (`ctx.emit_as(account, ..)`,
  `Message.acting`) acts as that account when identity answers
  `Runs { program, account }` with it: a program account whose script calls
  that program, or the account of a resource that program keeps, while the
  account is active. Any other answer, or a refusal,
  rejects the message, so no key is held anywhere for an account a program
  runs. For a person identity answers it to nobody but itself, and sends such
  a message only for whoever that person entrusted with that op, or where the
  program at the approvals role says who asked it of a person who agreed ahead
  to what that one asks (`ActAs`, `by`); the program it goes to sees the person as the sender
  and can ask identity who had it sent (`identity_role::had_it_sent`);
- a user of a linked network acts as the account identity issued them
  (`Kind::Foreign`), through the same `acting` path: identity answers
  `Runs` for a foreign account only to the program bound to the crosspond
  role;
- founding and the kernel's own calls act as the chain (`Root`).

A program reads it as `ctx.sender()`, which is `Principal::Account(number)`,
or `Principal::Root` and refuses a frame that
acts as no one, so no row a program writes names a bare key. `Env::signer`, `sending_program` and
`sent_by` check the raw origin instead, where a program needs the key or the
program itself (blobs takes a receipt from a validator's key; chat's `:`
namespace belongs to the program its prefix names).

## Accounts

Everything that acts is an account in `identity`:
`Account { number, card, control }`. The `Card` is what it shows (name,
avatar, bio); the `Control` is who acts as it:

- `User { keys }`: a person and the keys they hold. A user always keeps
  its last key, so a user with none is a revoked one: nothing acts as it
  again and no key joins it, and its number, name and history stay. A
  suspended user keeps its keys, and identity refuses every frame they
  sign until it is resumed (`Standings` says which).
- `Program { manager, category, life, script }`: a program account. Its
  manager, the account that created it (a user, another program account or
  a system account) until `SetManager` moves it to another account or to the
  account itself, gives it keys, sets
  its `script`, and decides its `Life`: `Active { keys }`,
  `Suspended { keys }` (keys kept, frames refused) or `Revoked` (keys
  dropped, final). A `Script { calls, config }` names the program that runs
  the account's actions and hands it `config`, text only that program gives
  a meaning: harness reads it as the path of the agent's configuration file
  in `files`. While the account is active, the program at the `notifications`
  role announces every change about it, for that account alone to read, and
  the program `calls` names hears it by a subscription
  (`crates/traits/notifications`, `hears_at`); a change about any other
  account is announced to no one. Its `category` says what it is for: `Agent`, `Computer` for the
  account a computer of this network alone acts as, with its own key, or
  `Resource` for the account of a resource a program keeps
  (`ResourceAccount`), such as a collective. Identity itself tells a computer's
  from an agent's, by the keys on it (`crates/system/identity/README.md`,
  "Accounts of computers"). The manager of a resource's account is the own account of the
  program that keeps the resource, for good: it takes no key, no script and no
  other manager, so nothing but that program ever acts as it.
- `System { program }`: a program's own account, registered by the kernel
  as it admits the program. It holds no keys; the program alone acts as it.

Who may do what (the acting account is `ctx.sender()`). A key that holds no account sends `Create`,
`CreateInvited`, `AddKey`, `AddKeyInvited`, `AskToJoin` and `StopAsking` alone:

| Op | Who |
|---|---|
| `RegisterProgram { program }` | the system (`Root` origin) alone; a program that has an account keeps it |
| `Create { name, scheme }` | a key that holds no account; it becomes a user's first key. Refused, `unauthorized`, while the validators role's `Settings` say `QueryPolicy::Closed`: such a network answers its accounts alone, so one anyone may make would let anyone read it all, and `CreateInvited` is the way in |
| `MakeAgent { name, manager, changes }` | any account that acts; it becomes the manager of a new program account of the `Agent` category, or `manager` does where it names one, with no key and changed as `SetAccount` would. One made for somebody else acts for nobody above it until they said that they want it, as with `SetManager`. Once every key on it is a computer's and no program runs it, it is `Computer` |
| `Invite { key }` | any account that acts; the invite stands under it for 3 days and lets a person in |
| `InviteFor { key, minutes }` | as `Invite`, for as many minutes as it says: 1 to 4320, which is 3 days |
| `InviteNode { key, owner }` | any account that acts; the invite stands under it for 3 days and brings in a computer for `owner`, by default the sender, or for an agent the person above it: `SetComputer` alone uses it up. The computer is the owner's at once where a person made it for themselves by a `key` whose secret they hold, and asks them otherwise |
| `WithdrawInvite { key }` | the account that made the invite, one that ran out too |
| `CreateInvited` | as `Create`, while the invite it names stands (nobody used it, it did not run out and its maker acts) and was made for a person; it uses the invite up |
| `AddKeyInvited` | as `AddKey`, while the invite it names stands and was made for a person; it uses the invite up |
| `AskToJoin { scheme, hello }` | a key that holds no account and reads as none; it asks once at a time |
| `StopAsking { request }` | the key that asked, while that request stands |
| `AnswerAsking { request, hello, sealed }` | any account that acts, while the request stands and took fewer answers than it takes, `hello` at most the 33 bytes one side of the exchange is and `sealed` no longer than the longest sealed consent. It lets nobody in: `AddKey` judges the consent it carries |
| `AddKey` | the account itself, a user's or an active program account's: the new key signs the frame and a key already on the account consents. A program account's manager too: the manager signs and the new key consents to itself. Never a system account's, the account of a resource, a suspended program account's by its own key, or a revoked program account's. Where the account whose yes lets the key in, the person's own or the manager's, has a guard, the key that gives it is one. On a program account that manages itself or whose manager is revoked, its own consenting key as above, or else only the validators' vote, as its manager |
| `RemoveKey` | the account's own key removes itself or a junior one, never the last, on a user's or an active program account. A junior key asking to remove a senior key records its agreement; the senior key goes once two distinct other keys of the account have agreed, or one where the account holds only two keys. Where recovery words or a passkey let the asking key in, that key agrees with it while it is on the account. Words count from `PublishRecoveryKey`, even if they let the key in earlier. An agreement goes with the key that gave it or the key it targets, and `RemovalAgreements { account }` reads those still recorded, and beside them, asked by a key that one of those let in, what that one agrees to. On an account with a guard, a guard alone removes another key: one that is no guard at once, and a guard by the order the guards came in, where only what guards agree to counts. A program account's manager removes any of its keys; for one that manages itself or whose manager is revoked, the validators' vote |
| `AddGuard { scheme, label, consent, beside }`, `SetGuards { keys, guards }` | a person for their own account, by any key of it while it has no guard and by a guard once it has one; never an agent, nor a program that acts as one, since who lets a key onto an agent is its manager's to say (`AddKey`). A guard is a key that signs only once its person was checked, as the account says: from the first on, an op that counts, in this program as in each that says so of its own (`counts`), is refused unless a guard signed the frame. `AddGuard`'s new key consents to itself, and `beside` names keys the account has already that become guards in the same op, since the first guard would refuse a second one from an ordinary key; `Guards { account, page }` lists them, and a program refuses by them (`identity_role::by_guard`) |
| `AddReaderKey { account, scheme, key, label }` | the account itself (a key on it signs), or a program account's manager; never a system account's or a revoked one's, nor an empty key or one that stands for something here already: an account's, an invite's or an ephemeral key's. The key then reads as the account while the account acts (`ReadsAs { key }`; `ReaderKeys { account, page }` lists them) and signs nothing for it: `OfKey` answers null, so a frame it signs is one of a key on no account. The key is not asked, so its own signature outranks this: once it joins an account or gets one of its own, it is a reader key no more. What a device hands a server that reads the account's notices for it. It keeps the key that signed the op (`added_by`) and goes when that key leaves its account (`RemoveKey` of it, or revoking the account that held it), so a reader a device derived from its own key goes with that key, and a program account's go when `SetManager` hands it to another manager. `RemoveKey` takes it away; revoking the account drops it |
| `SetComputer { key, to }` | the program bound to the halo role, acting as itself, alone. `Acts` gives an Ed25519 key that never held an account a program account halo's own account manages (`Computer`, no script, named `machine-` and the key's first 8 hex digits, the key labelled `halo node`), and lets the account halo manages for the key act again; `Stopped` stops it acting, its key kept. `Invited { name, invite, proof }` uses up an invite made for a computer (`InviteNode`), as the computer lists itself or, where the invite asks, as its owner claims it, and gives the key what `Acts` gives it, named `name`: refused unless `proof` is the invite secret's Ed25519 signature, under `INVITE_NAMESPACE`, over `InviteUse { network, scheme: Ed25519, key }`. Asked to act, a key that is no Ed25519 key, held an account before or is on a revoked one is refused, saying why. A key on an account halo does not manage changes nothing but what that account is told as (`Computer`, where only computers' keys act as it), and the same state twice changes nothing. It answers the account halo manages for the key, or null |
| `ResourceAccount { kind, id, name }` | any program, acting as itself, for a resource of its own: the program is the one that sends the op, so none names another's. The first time it gives the resource, by the kind and id its program knows it by, a program account of the `Resource` category, with no key and no script, that the program's own account manages and the program alone acts as (`Runs`); from then on it answers the same account, renamed to `name` when it shows another. Refused once that account is revoked: a resource never gets a second one |
| `PublishDeviceEntry { kind, program, agreement_key, mls_signature_key, signature }`, `RetireDeviceEntry { program }` | the key that signs the frame, on its own device record, while the sender's account holds it; a publish must carry that key's signature over `device_entry_statement` under VIEW_SIGN. |
| `FoundDeviceGroup { program, generation, chain }`, `CommitDeviceGroup { program, commit, welcome, chain }`, `PublishDeviceKeyPackages { program, key_packages, last_resort }`, `SetAccountMlsKey { program, generation, epoch, mls_signature_key, sealed }`, `ShareSecret { program, name, generation, epoch, sealed }` | a person's own device: the key that signs the frame, with a live entry for the program on its device record. Founding the next generation from any such device, in the current group or out of it; a commit by the committer's own leaf; the account's MLS key and a shared secret from a device that holds a live leaf of the group, on its current epoch while it is not behind. A key or an entry that leaves marks the group behind, retires the account's MLS key and raises `Departed { account }` in that same op |
| `PublishRecoveryKey { scheme, sealing_key }` | the key that signs the frame, for itself, while the sender's account holds it. It goes when the key leaves the account |
| `SealToRecoveryKey { key, program, generation, epoch, sealed }` | a device that holds a live leaf of the account's device group for the program, on its current epoch while it is not behind, to a key of its own account that published a sealing key |
| `SetName { account, name }`, `SetAccount { account, changes }` | the account's owner or whom its default names, as identity decides from the account itself: a user or a system account itself; a program account's manager or the program account itself; for one that manages itself or whose manager is revoked, the validators' vote or the account itself. Not on a revoked program account. All of `changes` or none: a name, a picture, a bio, a status, a look, and of a program account alone its `Script` and whom it `Answers`, below |
| a `Script` change | a program account's, by its manager or the program account itself, not once revoked and never the account of a resource. `Some(Script { calls, config })` names in `calls` a program that has an account; that program then sends messages as the account (`Runs`) and reads `config`. `None` takes it back |
| an `Answers` change | a program account's, by its manager or the program account itself, not once revoked: whom it answers. `Whole` says it anew: `Anyone` (the default, kept as no row), `Owner` (its manager only) or `Listed(parties)` (its manager and these accounts or programs), kept settled: sorted, each once, the manager left out. `One { party, answered }` is one party more, or no longer, the rest left as it is now; an account that answers `Anyone` goes on doing so. By `NarrowedTo(party)` one that answers `Anyone` answers its manager and this party alone from now on, and one narrowed already keeps everyone it names and answers this one too |
| `ActAs { account, by, what }` | an account that a person entrusted with each of the ops in `what`, `by` being none; or the program bound to the approvals role, `by` being an account that person agreed ahead to. Ops are sent as the person, all or none. `Own` is an op the sending program does itself, for whoever `by` names, on either ground. Where neither stands it is refused `unauthorized` and nothing runs, as is an op of identity's own |
| `SetEphemeralKey { key, opens }` | with `Some(Opening { place, rights, until, proof })` any account that acts, on a network that answers more than its own accounts and computers; where it answers those alone (`queries` of the validators role's `Settings`), the validators' vote. `key` is an Ed25519 public key that stands for nothing here yet, on no account, no invite and no other ephemeral key; `proof` is its secret's signature, under `EPHEMERAL_NAMESPACE`, over `EphemeralUse { network, place, rights, until, by }`, `by` the account that sends it or none for the vote; `until` is later than now. `place.program` runs here and takes the key by the trait `shareable` (`Opening`), and refuses it with the whole op where it shows no such thing outside or `by` may not show it. Whoever holds the secret is answered that thing by its program and stays on no account (`EphemeralKeys`, and `Opens` for anyone). The key comes on no account until it is taken away. One an account opened opens nothing while that account does not act or the network answers its own alone. With `None` it is taken away, by the account that added it, an operator of the network or the validators' vote; one the vote added, by an operator or the vote |
| `SetStandIns` | the faces lent to people and agents that set no picture, in place of those lent before, by an operator of the network or the validators' vote; until then the ones the program's own code brings are lent |
| `Pause { account, paused }` | any user's or program account's, by an operator of the network (a member of the group ownership's `NameOwners` names) or the validators' vote: the network's suspension, which stops every account it manages too and which only they lift. A program account's also by its manager or the account itself (the vote for one that manages itself or whose manager is revoked): its pause, which only they lift |
| `Block { account, blocked }` | any account, for its own list |
| `RevokeMany { accounts }` | each account itself, a program account's manager, and the validators' vote for any user or program account, as identity decides from the account, all or none, so one vote revokes a list. Only the vote revokes another user's account or a program account that manages itself or whose manager is revoked. Its keys are dropped and its avatar, looks, bio and status cleared; its number, name and history stay |
| `SetManager { account, manager }` | a program account's manager, not once revoked and never the account of a resource; for one that manages itself or whose manager is revoked, only the validators' vote. Moves it at once to `manager` (an account that exists and is not revoked, or the account itself), drops its reader keys, re-settles whom it answers against the new manager and, while a program fills the access role, clears the list on its key there (identity sends access `SetList` with `Whole(None)` as itself), so the old manager and whom they listed keep nothing. The agent acts for its new manager, and for whoever is above that one, only once the manager wants it: it is a yes when they send this op naming themselves, or when somebody above them or a program handed it to them; until then `ActsAs` says no of it for all of them. A program account that manages itself still writes its key (its name, profile, script and whom it answers), and the owner of that key is the program bound to the validators role: only the validators' vote lists others there, and only it suspends, resumes, revokes or moves the account, or adds a key to it that no key of the account consents to, sending the op as a `Motion::Role { role: "identity", op }` that valset enacts as its own message |

The ops that `MakeAgent`, `SetAccount`, `Pause`, `RevokeMany`, `ActAs`, `SetComputer` and `SetEphemeralKey`
took the place of (`CreateAgent`, `SetCard`, `Suspend`, `ActFor`, `NodeAccount` and the like) are still taken
from whoever may send the new one, and run its function.

Of two devices or two people that ask the same at once neither is refused: `SetName`, `SetAccount`,
`SetManager`, `Pause` and `RevokeMany` that ask for what stands already, `RemoveKey` of a key that went before
and an account's own `AddKey` of a key it holds apply and change nothing. A manager's `AddKey` of a key its
program account holds already is refused `already_exists`.

What views and other programs ask identity stands in `crates/roles/identity`. `Who { are }` tells of
accounts, each named by its number, its whole name, a key that acts as it or the program whose own it is,
and `Find { which, page }` of all that are something: of one sort, managed by one account, run by a
program, or by the start of a name. Each is told as a `Known`: its name, picture, bio and status, whether
it acts, whom it answers, its `Nature` and its `Kind`, which is `User`,
`Program { manager, category, standing, script }` or `System(id)`. `design::badge`, `design::runner_badge` and `design::note` turn it into what a view
shows beside a name ("Agent · managed by Dev"; "Agent · external · managed by Dev" in Members
for an agent with no script, which its own machine runs, as `design::runs_itself`
says; "Resource · managed by tidepool/collectives"; "Program · chat"; "suspended"),
the one place that happens.

A program's resource has an account by the kind and id the program knows it by (`OfResource`), and `BoundTo {
account }` answers the resource an account is of. Whom a program account answers stands in its `Known` (none
for an account that is no program account), so a view that draws an agent (a DM's header, a mention hint, an
agent's card) has it with the agent's name and asks nothing more. `Refuses { pairs, why: Unanswered }` says
whether an account leaves what another sends it unanswered: its manager's never, anyone else's as its
`answers` say, and a program's own account's also as that program's (`Party::Program`). It is the one rule
every runtime that delivers messages to an agent asks, harness and agents run off the chain alike. The picture
in a `Known` is the one the account is shown with: its own, or the one the network lends a person or an agent
that set none (`StandIns { page }` answers those it lends).

## Who may write a key

Who may write an owned row is the ownership role's to say ("The roles",
above): the row's recorded owner, or whom the policy it links to admits. A
founding binds the ownership role and leaves the access role empty, so one
program judges each write. An item its owner transfers is its new owner's,
on a policy of theirs: the former owner's policy no longer lets anyone write
it, whatever they make of that policy later. A rule that is about more than
an owned row its program checks itself, in the op, whether or not a program
fills the access role: forge, that only an account creates in its own space,
and harness, who acts on an agent's conversations. No rule may live in
`Program::access` alone: on a network that fills no access role nothing would
check it.

No new network starts with `access` (`crates/system/access`) or can add it. A network that already
runs it keeps it, gets its new code from the founding pack (`only_where_it_runs` in `catalog.toml`) and
can still bind the access role by the validators' vote. The program
keeps who may write each key another program names, and the kernel asks it
before an op runs, beside the guard after it, so there a write needs both. A program keeps its owners itself:
the access program asks the program `ProgramCall::Resource(key)` (through
the host op `HostOp::Resource { program, key }`, `ctx.resource(program,
key)` in `program`), and the program answers `Resource { owner, default }`
(`owner: Option<Party>`, `default: Option<Ownership>`) from facts it
already stores. A program writes these in `Program::access`,
`Program::access_by_trait` for a call made through a trait it implements (the needs of its own op
that does the same), and `Program::resource`.

A list is an `Ownership`: `Owner` (the key's owner alone), `Listed(parties)`
(the owner and the parties listed, each a `Party::Account(number)` or a
`Party::Program(id)`) or `Anyone`. A list holds account numbers and program
ids, never names, so renaming an account changes nothing it allows.

- A write need on a key is allowed by the nearest list at or above it. The
  key and its `/`-separated ancestors are read in turn, the key itself
  first; at each, the list set on it in the access program counts, else
  the `default` its program answers for it. With neither anywhere, anyone
  writes it: a network allows every key nobody lists and whose program
  gives no default.
- A delete need is allowed to whoever the write rule allows, and to the
  owner of any ancestor. A delete drops every list at and below the key.

| Op | Who |
|---|---|
| `Check { program, actor, needs }` | the kernel alone (`Root`); judges each need and refuses the first it does not allow |
| `SetList { program, key, to }` | the key's owner, or `program` itself for its own keys. `Whole(Some(list))` sets the key's list (each listed account and program must exist in identity), `Whole(None)` clears it. `Amended { add, remove }` lets some in and takes some out of the list that decides the key now, which becomes its own |
| `Move { program, from, to }` | `program` alone: moves every list at and below `from` to the same place under `to`, when a path is renamed |

Its queries: `List { program, key }` (the list set on the key, if any),
`Resource { program, key }` (the program's answer for the key),
`Writers { program, key }` (who writes it: `Writers::Anyone`, or
`Writers::Listed { at, owner, list }`, the list that decides and where) and
`Lists { program, page }` (every list a program's keys carry). Its state is
one map, `LISTS` (prefix `l/`), from `(program, key)` to `Ownership`.
Every `program` an op or query names, and each program a list or an actor
names, is read as the id it runs under now, which the programs role answers
for that one program, so a caller still naming an id a rename moved away
from sets and reads the same lists; the ownership program reads the programs
its ops and queries name the same way.

What each program asks:

| Program | Key | Ops that need it | Owner, default |
|---|---|---|---|
| `files` | the path | `Put`, `Mkdir`, `Symlink` write the path, `Remove` deletes it, `Move` writes both ends (and, while a program fills the access role, moves the lists there with `access_role::Op::Move`) | the path's creator in the head tree, and for a namespace root's folders the owner files' params name (`files_contract::paths::Root`: a `Named` root's folder one level down, the one account named so; a `Program` root's folders down to its depth, that program); no default |
| `forge` | `forge_contract::repo_key(repo)`, `forge_contract::settings_key(repo)`, `forge_contract::change_key(repo, n)` | `Push`, `Receive`, `Merge`, `SquashMerge`, `Stage`, `DeleteBranch`, `MergeAsk`, `Dispatch`, `Retarget` and `Prune` (but forge's own continuing of the last two), and `ChangeClose` and `MergeLeave` by anyone but the change's author, write the repository's key; `Configure`, `SettingsEdit`, `Protect`, `RequireReview`, `RequireStatus`, `SetMergeDepth` and `Archive` write its settings key; `ChangeEdit`, `ChangeAmend`, `ChangeRepoint` and `ChangeRetarget` write the change's key; `Rebase` writes the change's key and the repository's; `Create` in a space writes the space's key | the repository's owner, the change's author; a repository's default `Owner` for its key and its settings key (a repository created before that default, with no `d/` row in forge: `Anyone`, its settings key following the repository's list), a change's default `Owner` |
| `identity` | `identity::account_key(n)` | `SetName`, `SetAccount`, `Pause` and `RevokeMany` write it, as do the ops they took the place of | a user or a system account itself, a program account's manager (the validators role's program for one that manages itself or whose manager is revoked); default `Owner`, for a program account `Listed` with the account itself, and the validators role's program listed too on a user's or a program account's key, since its vote revokes either. identity checks the owner and default itself on each of these ops, the vote only for `RevokeMany` and `Pause`; an operator's `Pause` asks for no write, since the network's suspension is not the account owner's to grant. A list set here narrows the others |
| `chat` | the channel id | `RenameChannel`, `SetChannelArchived`, `SetChannelMeta`, `RemoveChannelMeta`, `SetChannelMetaOver`, `SetPostPolicy`, `Link`, `DeleteMessage`, and `SetMembership` unless it seats someone in an open room, write it | the channel's owner; default `Owner` |
| `conversations` | `conversations::message_key` | `Edit` and `EditOver` write the message; `Delete` deletes it, unless its sender moderates the conversation | the message's author; default `Owner` |
| `egress` | `egress::service_key(name)`, `services/<name>` | `Assign`, `Servers`, `Endpoint` and `Unregister` write it, but for egress's own services (`http`, `relay`, `crosspond`), which the validators' vote rules | the service's owner as ownership records its row, default `Owner` |
| `harness` | `harness::agent_key(agent)`, `harness::conversation_key(agent)`, `harness::thread_key(thread)`, `harness::kept_key(thread)` | `NewThread` and `ForkThread` write the agent's conversation key, but the agent's own `NewThread` of itself needs nothing; `Close` of an open conversation, canonical or bound to a place (`OpenThread`), `Renew` and `Bind` write the thread unless the agent sends them; `Record` and `Ask` write its kept key (`threads/<n>/kept`) unless the agent sends them; once the agent's manager claims its conversations, another's `Close`, `Renew`, `Bind`, `NewThread`, `ForkThread`, `OpenExternal`, `Record` or `Ask` also answers to that row's policy (`harness.agent-conversation`), whether or not a program fills the access role. `BindFor`, which only the place's own program sends, needs nothing of its frame: harness judges the account it names by the same rules, with `access_role::judge_own` for the thread's key where a program fills the access role, and ownership's `Admits` for the claimed row. No op needs the agent's key itself; whom the agent answers is identity's (an `Answers` change, asked with `Refuses`) | the agent's manager (agent, conversation, thread, kept), a user its own; default `Owner`. harness holds these ops to the same people itself where no program fills the role |

A program that says whether an account may write one of its own keys, for an
account it vouches for or in answer to a query (harness `BindFor` and
`MayStart`, forge `Admits`), calls `access_role::judge_own`, which asks the access role
`JudgeOwn { actor, needs, kept }`: the rule `Check` goes by, null when the actor may and the
refusal when not. `kept` says whose each key is and each one above it, and the default its program
gives it, since the kernel refuses to ask a program anything, its `Resource` included, while that
program is answering a query on the same stack (each query an op makes starts an empty one).

Keys, governance and signatures stay in their own programs: identity's
keys and valset's votes.

## A query for an account

A query carries a signing key, a program or neither, never an account. A program that asks for
an account it runs (harness for an agent) wraps the query with the SDK's `program::reads_for`: the
bytes name the account, the SDK opens them before the target decodes its query, and the target's
one reader check (`ctx.reading()`, `crates/roles/identity/src/reading.rs`) has identity judge the
claim (`ReadFor`) by the rule of `Runs`, as it judges an op sent as that account. A key cannot wrap a query, and an
envelope inside an envelope is refused. A program whose schema says `reads_for` reads the envelope;
one built before it is asked bare. Every program that answers a row to some readers only checks
them through `Reading`, so a new one works with every asker without being named anywhere.

## Who may read a program

A network with no read list reads as it always has. The validators' vote
sets one on a program with the access role's `SetReaders { program, policy }`
(`policy: None` clears it): an ownership policy whose admitted accounts may
read that program. `Readable { reader }` answers, for a signing key
(`Reader::Key`) or an account (`Reader::Account`), the account it acts as and
every listed program it may not read (`unread`); with no list it answers at
once, asking nothing. `Readers { page }` lists the lists. Its state is one
map, `READERS` (prefix `r/`), from program to policy; it follows a rename.
The programs program answers by the same list: a program its reader may not
read is left out of every reply that would name it (`Shown`,
`crates/system/programs/src`), and `Names` answers one as a name nothing stands under.

Who asks it:

| Asker | What it judges |
|---|---|
| the node | a query, a change stream or a watch of a program, by the key that signed the read pass; the blocks, frames and sync routes, open to a key every list admits or to a member; blobs, to a key that acts as an account or a member |
| `programs` | a signed `At`, `ViewsAt`, `Program`, `Roster` or `Sources` leaves out the names its signer may not read; the chain's own queries see every name |
| `harness` | every read of another program a tool makes for an agent (`network_query` and a tool file's query steps, those of the tools programs bring among them, `image_view`, `blob_put`'s source, `network_account(s)`, pictures it is shown), by the agent's account, where the read is made |

## Updating a program

`programs` holds the roster and the changes scheduled to it:

1. `ducktape blob put FILE --kind program --wait` uploads the code to the
   node, which submits the blobs role's `Put` naming it. Every member gathers
   it; each validator's node receipts it once it holds it; the command
   returns once the bundle is held (by the receipts of two thirds of the
   current validators, or as it is put where a held bundle names that code
   already), and the blobs role answers `Held` for it. The programs role refuses to schedule code
   the network does not hold, on a bundle or a program's line, and a held blob of any
   kind but `"program"`. It holds the code itself from the op that schedules it, so the
   upload's own claim may end then (`Taken`).
2. `Schedule { blocks, changes: vec![Step { change: Change::Set(Entry { program, code, params }), expected, after }] }`
   lands it `blocks` after the block that carries the op, so a height can't go stale while
   the op waits: an account's `blocks` is at least `NOTICE`, refused naming it below, and the
   vote's at least 1. It lands over the code it expects: it is refused `wrong_state`,
   naming what is there, unless `expected` is what is under the name both just before
   that height and once every change already waiting for that name has landed (`None`:
   nothing is). A deploy sends its rollback code as `expected`, so two deploys of one
   program never both land. Several changes go in one op, where what can't be made is left out
   and the rest go, and one that isn't the sender's to make refuses the op.
   `ScheduleOver { scheduled: Scheduled { height, change }, expected }` is one change at a block
   somebody names.
3. At that height the kernel's `At(height)` sees the new code. On a network that has new
   code prepared first (`Version::Prepared`), it takes the code in once a quorum of the
   validators signed that they prepared it, at that height or in the block after the last
   signature; the old code runs until then, `Changes` of `Waiting` still lists the change, it can be
   cancelled, and `Preparations` names who has signed. Under an id
   already running, the code is swapped: the state, the account and the id
   stay, `init` does not run again, and the kernel calls the new code's
   `Program::upgraded` before any frame of the block. Under a new id, the program is
   admitted (its `init` gets `params`) and registered with identity.
4. `Changes` of `Landed` lists the change once it runs. A change the kernel refused (its code does not
   load, its `init` or its role's trial failed) is in that of `Unlanded` with the reason, and the old
   code goes on; so is one that was cancelled or overruled. programs announces each change at the
   subscriptions role, as it is scheduled and as it ends, landed or not, at the address of each name
   it moves (`address_of`), so a program that subscribes there hears which of the two it was.
5. Changes that need each other's new code land in one block or not at all, once whoever schedules them
   says so (a step's `after`): crates/system/programs/README.md, "Changes that land as
   one".

A change that waits for nothing lands at its height whether or not an op runs on the
programs role after it: the kernel asks `Lands(height)` for the first height, at or after
the next block, that needs its word on a scheduled change, and asks `At(height)` again
for that block, after it starts, or once a block writes anything the previous
query read. A client (the app's rail, for example) asks `Roster` for what runs now and the
height that roster represents. A node can already be answering queries for the next block
while it runs the previous block's code. In that case a change due next stays in `Scheduled`,
ahead of the height it returns, so the client reads the roster again when the block arrives.

The kernel reads the roster again after telling the programs role what landed. A change that
still awaits its first telling is still due. `Lands` names the block the kernel is reading, even
when the scheduled height has passed. Once the role has heard that the change waits, the kernel
can take it up again without `Lands` naming a block.

What new code needs of the rows the old code kept lands with it. In the block a
running program's code is swapped, before any frame and before the kernel asks the
new code a role's questions, the kernel calls `Program::upgraded` as itself, on a
chain at protocol version `Version::Upgraded` or later and only where the code
exports it. Code that is wrong until then says it needs that version
(`ducktape.since`), and programs refuses to schedule it on a chain below it. As the
version begins every program that runs is called once, so one whose code came
earlier is told too. That call goes to the code that ran the block before, ahead of
any change landing in that block, so code meant to hear it lands a block earlier. There a
program makes the registrations its `init` makes and moves the first page of its
older rows. The roles it sees are those of the block before, and those the programs that land as one
with it take on, so what it asks of a role that any other program landing beside it fills waits until
that program has landed (`moves::land`). By rules from before `Version::AsOne`, where one may land while
another it needs still runs its older code, all that it asks of others and that first page wait so. It
asks the scheduler role for each next page itself (`crates/sdk/moves`), one page a block for all the
programs that have some, so nobody sends an op after a `Set`. A refusal undoes the
swap whole: the old code goes on over the rows it kept, and the refusal is kept
with the change that was refused. A refusal as the version begins undoes only what
that program's call wrote, and its code goes on.

What each running program was built from is `Sources`: per program its code
and the `Provenance` that code carries, `Commit(Source { repo, commit })` from
its `ducktape.source` section, `Unstamped` for code with none, or `Unread`
with why (a blob not held here, a section that does not decode). A founding
stamps the section as it packs each program and each view it lists with no
program behind it (`crates/sdk/founding`), with the commit of the checkout it
ran in, and the pack fails where git sees a change there. A deploy packs one program alone
(`tools/pack.sh`) and stamps it the same way. `Unstamped` is then
code `tools/pack.sh` packed from uncommitted work or with no
`REPO`, or packed before packers stamped one. The stamp is part of the code, so it
cannot be mislabelled. One commit packs to one set of bytes in a founding, and to another for a
program packed alone, whose crates have the features it turns on and no other program's.

Where each running program's custom sections lie in its code is `Sections { page }`:
a bounded, resumable `PageResponse`, with each program's code and `SectionLayout`: `Module` with each section's name and
the offset and length of its payload in the code blob's body, `NoModule` for
code without a module header or with malformed section boundaries, or
`Unread` with why. A client that
needs only some sections (the app's views and notifiers) reads those byte
ranges and none of the rest, and a program whose code carries no view costs
it nothing.

`Change::Remove` drops a program and the roles it fills; `Cancel`
withdraws a scheduled change. A role's program updates the same way: a
`Set` swaps its code and leaves its roles alone.

`Change::Publish { entry, roles }` is scheduled like a `Set`: from its height
the program runs `entry` and fills exactly `roles`. It gives up any role it
filled that the list leaves out, and a role the list names moves to it from
the program that filled it. A role name is a name, or a namespace and a name
(`crosspond/release`), each 1 to 64 of `[a-z0-9_-]`, named once per change.
A role named `crosspond/<name>` is a protocol role: only a program whose
code names a version of that protocol (its `ducktape.protocols` section) can
be given it. No change may leave a role speaking versions that do not begin
with those it speaks now, since another network may send in any of them
(crosspond README, "Protocol roles and carrying blobs"). No scheduled change may leave a role in
`abi::role::REQUIRED` unfilled, or leave a role naming a program that no
entry runs at that height. Only the validators' vote publishes with roles,
and removes or renames a program that fills any role; its holder `Set`s
its code like any program's. A program that fills a role sending as other
accounts (`crosspond`) is the vote's alone: no account changes
it, its code included, and the vote hands it to no account.

## Renaming a program

A program id is a name, or an owner and a name (`owner/name`), each name 1
to 64 of `[a-z0-9_-]` (`program::is_id`). A new id, one with no holder and
nothing under it, is `owner/name`; an id that runs, is listed or is held
keeps its bare name. No two ids a change brings in or the roster lists
write the same with `/` as `-` (`program::slug`, how a channel id names its
program), so a `Set`, `SetView`, `Publish` or `Rename` that would is refused
`already_exists`.

`Change::Rename { from, to }` moves a program or a view-only entry to a new
id at its height. It is scheduled under `from`, by `from`'s holder or
the vote (only the vote for a program that fills a role), and `to`
must be free. The rename claims `to` for `from`'s holder as it is
scheduled, and `from` stays held and retired: no `Set`, `Publish`, `SetView`
or `Rename` lands at `from` at or after the rename's height (`already_exists`),
so no other program inherits the rows that follow the rename. From its
height `At` lists `from`'s entry under `to`, its roles and its hook follow,
and a `Set` of `to` at the same height lands its code under `to` whichever
of the two the fold applies first. The kernel keeps the program's state,
its account and its storage place (it tells identity `RenameProgram`
first), and swaps the code if `to`'s differs, with no `init`. What still
names `from` after it, a frame, a message, a scheduled run, a query or a
follow of the program's changes, reaches the program as `to` from the
network's `follows_from` height, and a call another program awaits from its
`calls_follow_from` (core's README; the `start` in the validators role's `Settings` has both). So a
caller that keeps the id, such as a runner reporting a check it was handed
under `from`, still reaches the program. Before those heights nothing answers
to `from`. From protocol version `Settled` (core's
`abi::version::Version`) the program's parked runs and the reads it asked go on
waiting and are answered as `to`; only new code or its removal ends them. Below
that version the rename ends them, and a program that keeps its code never
learns that it was cut off, so on such a network `Set` its code in the same
change or after it.

`Renames(height)` (tag 12, answered at tag 9) lists each landed rename that
still holds at `height`: its `to` listed and its `from` not. The kernel asks
it at every block, so a rename identity refused is tried again at the next
one. A programs role that refuses it renames nothing.

The programs that store program ids follow a rename in its own step. From
the network's `renamed_from` height, the kernel calls `Program::renamed(from,
to)` from the system on every running program built with this SDK, right
after identity takes the rename and before any frame of the block. A refusal
from a program that fills a role, identity among them, undoes the step, and
the rename waits for the next block. A refusal from any other program undoes
only what that program wrote: the rename lands and the node logs
`rename_unfollowed`. On a protocol version before core's `Version::Trial`
any program's refusal undoes the step.

A program that keeps other programs' ids follows a rename by two rows,
however many of its rows name the program, so no number of them puts a
rename off. `store::Renamed` is that table: a row keeps the id its program
had when the row was written, and the table answers which id that is
(`stored`) and which id the program runs under now (`now`). An id in a key
goes through `stored` when it is written and when it is read; an id in a
value is written as it is and goes through `now` when it is read. Nothing
is rewritten and nothing is indexed, so there is nothing to migrate. An id an op
or a query names is read as the one that runs now by asking the programs
role for that one program (`ctx.runs_as`, and `party_runs_as`,
`ownership_runs_as`, `same_program` and `sent_by` over it), never for every
rename. A name that was written where no such table reaches, as the program's first id stands in chat's
ids of copied messages, is told by `ctx.ids_of`, every id a program has had with the first one first:
it reads every rename of the network, so a program asks it only once it has met such a name.

scheduler, awaits, access, identity, ownership, activity, approvals, chat,
hierarchy, subscriptions, conversations and halo's queue keep such a table.
attribution leaves an object's rows where it stood and follows its own
chain of ids. halo's placement rows are read by the nodes under the id a
program runs as, so halo does move them, a page in the rename's block and a
page a block after it (`Follow { program }`), and answers for the moved and
the unmoved alike until the last page. A rename that finds a program
refusing it, for a role program, waits for the next block.

## Hooks

A hook is a program the kernel tells of every frame a block carries. The
programs role lists the hooks: the founding file's top-level `hooks = [...]`
seeds them, `Change::SetHook(id)` makes a running program one from its
height, and `Change::RemoveHook(id)` stops it there. `Change::Remove` of a
program drops its hook with it. The kernel asks
`Hooks(height)` each time it reads the roster again and keeps that list until
the next time; a programs role that refuses or answers something else names
no hooks.

After each frame runs, the kernel calls each hook with a `hook::Record`:
the block height, the frame's place in the block, its signer, the account
it acted as, its target and whether it applied. A refused frame is told
too. A hook whose code exports `hooks` (`abi::hook::BATCH_EXPORT`; the SDK's
`export!` and `export_awaiting!` write it, so every program built on this SDK
has it) is told once per block instead: after the block's frames and before
the scheduler, the kernel calls it with `ProgramCall::Hooks` and every record,
on `HOOK_FUEL` per record, and `Program::hooks` runs `hook` for each record in
turn unless the program overrides it. Its writes then land after every frame
of the block, so a frame that reads the hook's program in the same block sees
the state the block started from. A batch the hook refuses keeps none of its
writes, and the kernel tells it each record alone. The call's origin is the kernel itself (`Origin::Root`, from
`Env::kernel()` in `program`), and `program::hook` refuses any other. A hook
never changes a frame: its receipt stays as it ran, a hook that refuses,
traps, runs out of fuel or emits a message keeps none of its writes, and
the block goes on. `activity` (`crates/app/activity`) is the hook this
repo founds: it keeps the frames each account acted in, newest first, and
how many each account sent each program and each day, hour by hour. Every
frame, and every frame by signing key, is the node's to list (`/v1/blocks`,
`/v1/activity`). Its one op, `CarryOn`, is any account's: it goes on with the walks
over what earlier code kept. A renamed program's counts are read under its new id
("Renaming a program"), and each frame's record keeps the id it called.

Who may schedule or cancel (putting a blob is open to any account):

- The validators' vote, any change: `Env::authority()` in `program` admits
  only a message from the program that fills the validators role, and
  `valset` sends one only when the vote passes a `Motion::Role { role:
  "programs", op }`: the enacting vote emits `op` to the programs role in the
  same frame; a refusal there undoes the programs' writes, the vote stands,
  and the motion is gone.
- The account that holds an id: a frame that acts as an account, through
  any origin. An id (a program's, or a view's) has at most one holder
  (`holder` in `Names`): the vote holds every id genesis founds,
  and every id that ran, was listed or had a change waiting before
  holders were recorded; the first account to `Set`, `Publish` or
  `SetView` a free id holds it from the block it schedules that change,
  so no second account claims it during the notice; a removal keeps the
  holder. `Own { program, holder }` hands an id to an account, to a list
  of accounts (`Holder::Accounts`, any of which acts as the holder; never
  an empty list), to an ownership group (`Holder::Group`, any account the
  group lists acts as the holder, asked of the ownership role's `GroupWith`;
  a group ownership keeps) or to the vote, sent by an account that holds it or by
  the vote. Another
  account's change is refused `unauthorized`, naming the holder. The
  holder sets, publishes with an empty role list and removes its id; of a
  program that fills a role it only `Set`s the code, which leaves the
  roles alone (nothing of one filling `crosspond`, which
  stays the vote's), and its change lands at
  least `NOTICE` (60) blocks after the block it is made in, so the vote
  can cancel it first. It may not change an id the vote has a change
  waiting on, nor claim an id an account's waiting removal frees (a
  program under a view being removed, or the reverse) before that
  removal lands. It cancels any change an account made to an id it holds,
  never one the vote made. `Changes` answers who
  made each change (`by`, `None` for the vote): of `Waiting`, only
  the changes still to land, among them one the kernel left for a later
  block, at the height it was scheduled for, which has passed. Any other
  at or below the answering height is among those of `Landed` or `Unlanded`.
- Hooks: the account that holds a hook's id may replace its code (`Set`
  of a hooked id).
  The hook keeps its status: it still cannot emit and runs on the kernel's
  capped hook fuel. Only the vote sets, unsets or removes a hook
  (`SetHook`, `RemoveHook`, `Remove` of a hooked id).

The vote wins: its change to an id takes every change an account made to
that id with it. The vote's removal of an id that holds nothing at its height
takes those along and waits as no entry, and its cancel of a change
already gone is no error, so a motion never sits one vote short of a
done thing.

## Membership

What stands here is `valset`'s, and what of it is the role's any program that fills `validators` answers
(`crates/roles/validators`). A node's identity key signs what is about
that node (`env.signer()`); a vote is a validator's own node key's, or, through
any device of theirs, that of the person on whose own account the node's key sits
or who manages the active program account it sits on.

- `Enroll { address, halo, invite }`: `address` is where peers dial the
  node, or none for a node that only dials out; `halo` is the host:port
  other members dial it at over QUIC, refused as `invalid_input` when its
  host is unspecified (`0.0.0.0`, `::`) or loopback, or empty for a node with
  no address of its own, whose `halo` in `Computers` is then empty. A member enrolling
  again only moves its addresses. A new key joins as a Resident while the door is open, or with an
  `Invite`: a `Grant { network, nonce, expires }` that names this network,
  has not expired, and is signed under `INVITE_NAMESPACE` over
  `grant.preimage()` by a current validator. Each (issuer, nonce) admits
  once. The door starts closed, and the member cap holds.
- `WithdrawInvite { nonce }`: the validator that signed an invite takes it back, leaving
  the mark redemption leaves, so no one enrolls with it. `expires` is the issuer's own
  term, and this ends the invite before it.
- `SetHalo { halo }`: a member registers its first halo address or moves it, under the same rule. Either gives it a `halo` in `Computers` again.
- `ClearHalo`: the signing enrolled member marks no direct halo, preserving its role and any previous `Member.halo` registration. Its `halo` in `Computers` is empty until `SetHalo`, re-enrollment with an address, leaving or removal. Current core seats it without a direct dial address and uses its existing relay/punch paths. The op has no target-key argument: a member cannot clear another member.
- `Leave`: the signer leaves; the last validator cannot, and neither can one whose leaving, after other
  seats changed in this epoch, would keep phones and linked networks from following the network. That refusal
  names the block to send it again from.
- `Vote(motion)`: a validator votes for `Promote` (a resident),
  `Demote` (a validator), `Remove` (a member), `Door { open }` (the other
  state, never open while the policy is `Closed`), `Queries { policy }` (another query policy; `Closed` shuts the door in the same op), `ImportProtocol` (record history and the first protocol once), `Upgrade` (extend an active decision at a future block) or `Role { role, op }` (enacted by emitting `op` to the program
  that fills `role`, which must be filled). valset reads no role's op:
  the role's program judges it when the vote passes, and a refusal there
  undoes that program's writes while the vote stands and the motion is
  gone, so a vote never enacts it again. A motion passes at `n - (n-1)/3`
  of the current validators, and a `Promote` then waits for the computer's own node to say that it
  follows the network (`Runs`, `caught_up`), answering `Counted` with the votes in; `seating` in `Computers`
  says how a resident stands (valset's README, "Who takes a validator's seat"). A change of validators too
  soon after others is put off to the next epoch, also `Counted` with the votes in, and `Votes` answers its
  block as `from` (its "Who can follow a change of validators"). Whether a network should seat one at all
  yet is in its "When a computer should validate", and `Computers` of `Epoch` answers whose
  signatures the blocks of this epoch carry, which a vote changes only as the next epoch opens. The output is
  `Voted::Counted { votes, needed }` or
  `Voted::Enacted`. For `Role`, enactment means dispatch, not that the role's program
  accepted the operation: valset keeps what became of it, and `Votes` answers it by the vote's id
  (sent, applied, or refused with its code and why) with the block of the last vote that passed
  it. The voting views, founding and `ducktape vote` read that, never the order of the receipts
  under the vote. valset announces it at the vote's link
  (`VoteEnd`), and the program that fills the `approvals` role, hearing it, closes the
  requests that asked for that vote.
  Removing a member clears the open motions that name it,
  and the last validator is neither demoted nor removed.
- `VoteSince { motion, since }`: `Vote` for a motion as its sender knew the network once block
  `since` had run. A motion that passed in a later block takes no more votes and answers
  `Voted::Enacted`, so a vote on its way as others pass the motion opens nothing anew.
- `Unvote(motion)`: the signer takes back the votes it cast for a motion that has not passed; a
  motion with no vote left is gone. A validator that is demoted, removed or leaves takes its votes
  with it in the same op, and a motion the validators left already passed is enacted there. A vote
  has no expiry.
- `Tell`: the role program's own, refused from anyone else. valset books it for the next block after an
  op that moved a vote or a seat, where the notifications role is filled, and it tells the managers of the
  validators still to vote (valset's README, "Who is told that a vote waits").

The validators role accepts the original `Genesis` or a founding paired with
`protocol::Founding` to start at a version from height zero. A new founding
rejects imports. `Settings` has the first record as `start`, and the version in force at the
block it is asked for. `Votes` lists every pending motion in its own bytes,
so a reader passes over a kind it does not know.

## Rows read as they are stored

A program asks another through its queries, and a view follows the answers
(`crates/sdk/view/README.md`, "What changed"), so a program's tables are its own:
it may move one at any Set and no reader notices. No other crate names one, which
`crates/sdk/founding/tests/tables.rs` holds. Code on a computer hears of a
change by a question it follows (`crates/traits/followed/README.md`), whatever
rows the answer lies in, so a program that fills a role keeps what it knows in
rows of its own.

Such an answer is read through more than the program that is asked: the roster
leaves out what the access role keeps from the key that asks, which goes by
identity and ownership. So whatever fills `access`, `halo`, `identity`,
`ownership`, `programs` or `validators` implements the trait `followed`. One
that doesn't leaves every computer of its network without the answers read
through it, and what runs there breaks off as it starts. `conformance::answers`
holds each program in one of these roles to it.

What a computer has to know before any program's code runs on it can't come of a
question that code asks. So these rows are read as they are stored, and they are part of
the role, like its queries: a program that fills the role keeps them at these keys in
these shapes. It adds a field only at the end of a row, where a reader built
before it reads the row still and leaves the end unread (`store::Shrunk`).

| Role | Rows | Read by |
|---|---|---|
| `halo` | the computers listed, the slots, what each program needs and may be let have besides, what each computer's owner gave each program there, `given-by-name`, without which a computer goes by the older list of powers that its owner allows on it as a whole, `counts-by-name`, without which a computer tells every program there what all of them did and with which only those that have the grant `counts`, the commands a person approved, the one place on the computer's own network each may reach, how much of a computer the network may use, the programs whose log it keeps and the lines it is asked for, when it was last asked to start again, and the coordinators the network is found by its link through (each row `abi::role::halo` names a key for) | a computer's halo, which starts and stops programs and commands by them alone |
| `validators` | `m/` that a member is there, `protocol/start`, `protocol/change/`, `protocol/latest`, `protocol/core/` and `protocol/turns`, how the network began, each version it adopted with its block and its binaries, and how far the validators are in taking them up, `protocol/awaited/` the residents whose word a vote waits for, and `web` the page served to browsers (`validators_role::{COMPUTERS, protocol, web::WEB}`) | the kernel, a node and a halo, to run the version and the binaries the votes chose, and to let in who is a member |
| `identity` | `k/` the account each key acts as and `device/` each device's entry (`OF_KEY` and `DEVICES` of `crates/system/identity/contract`) | files' node code, which publishes its computer's key for sealed folders again when that key's own row moves; it is part of the seals that files and identity make together, and another identity comes with another such part (`crates/sdk/founding/tests/named.rs`) |
| `notifications` | `seq`, `change/`, `notice/`, `received/` and `ends/` (`crates/app/attribution/src/state.rs`) | nothing built now. push's node code from before it asked `ToCarry` by the trait reads them until it is replaced; an app built before a ringing phone stood its question at the node, which stops ringing by `ends/` |

## Filling a role with another program

A role is an interface, not a program: any program whose `Op`, `Query` and
`Reply` read the role's variants at the role's tags, byte for byte, can fill it,
named in its founding entry's `roles` or published with the role by the vote.
`crates/sdk/conformance` checks one (its
README has the steps). What the kernel does with the answers: identity's
`RegisterProgram` is idempotent and only the system sends it, and refusing
it fails a founding or undoes a later admission; a refusal of
`Account(key)` or `OfProgram(program)` rejects the frame or the message.
The programs role's `At(height)` answers every program that runs at that height; one
it leaves out is dropped. A client names the height it asks about: `At`,
`Hooks` and `ViewsAt { at_height }` answer the lists at that block (0 is
genesis, not now), and `Roster` answers what runs now. `At` and
`Hooks` are the kernel's role queries too; `Views(height)` is retired: its tag
answers no query, and `ViewsAt` lists the view-only entries. `Renames(height)` is the kernel's too, and a filler may
refuse it: that reads as no renames. A refusal of validators' `Members` stops the node.
