# program

the program SDK, enough alone: the one `Program` trait (a program's `NAME`, the borsh
`Op`, `Query` and `Reply` it speaks, what it does with each, and what each op needs of
the access program and who owns a key, `access` and `resource`), `Interface` (what a
caller speaks to a program: its `NAME`, `Op`, `Query` and `Reply`, which a program's
contract crate implements on its `Contract` and every `Program` has; a view names the
program by it, `Query<chat_contract::Contract>`), `Ask`
(one question to a program as its own type), the `ExecCtx` and
`QueryCtx` contexts its entry points receive (env, raw state, blobs, events,
`set_return_data`, `verify`, and `emit` (a write another program runs in this frame) and
`query` (a read of one)), `ExecCtx::sender` (the `Principal` the host resolved: an
account, a program's too, or `Root`), `Env::actor` (the parties the access program
judges: the sender's account and, for a message, the sending program),
`ctx.resource(program, key)` (another program's owner of a key), `Env.roles` (the
program that fills each role, as the programs role answers), the `Env` origin checks
(`signer`, `sending_program`, `sent_by`) and `authority` (a message from the program
bound to the validators role), `Env::ask_to_sign` (the sentence that ends a refusal for want of
someone else's signature: whom to ask, and the program that fills the approvals role;
`Env::ask_to_sign_instead` where that one has to send other ops than the refused one, and
`Env::ask_to_vote_instead` where the validators have to vote for another; `WHOEVER_ASKED`
where the refusing program does not know them; whoever sent the refused op reads it back with
`Env::asked_in`, which takes the ask a refusal ends with and no other, since a name quoted before it
may read like one: write nothing after it, and of several asks the one to send last; a view takes a
refusal apart at that ask with `Ending::of`, since a person has no use for how an op is asked), `export!`, `Awaiting` and `export_awaiting!` (an `async
fn execute(ctx: Ctx, op)` whose `ctx.call(target, &op).await` waits, parked between
blocks when it must, for the target's answer, and which sets its own answer after its last
wait, since what it set before one is lost; `Call::ticket` starts that same call and
returns its ticket so its caller can release a ticket-scoped reply line;
a run is written down whole, with all its memory, each time it waits, so an op waits with little in hand:
`Ctx::unopened` (by a trait, `within::unopened`) asks a query outside the block and answers an `Unopened`, which
only names the answer's blob, and an op that asks several opens them once `all` are in. Opened as they come, the
first is written down again for each later one, and the network's blocks stand still by the square of the length;
what a run cut off or refused still held, `awaiting::upgraded` lets go of as the program's new code takes over;
`ctx.carry_raw_as(account, target, payload)` carries an op of an account the program runs,
whose target sees that account as its sender and no program as its origin), `defer` and `resolve` (how a called program answers later), `Error` and
its constructors and `decoded` and `MockHost`, the native host the same contexts run
over in a test, and `MockChain`, which seats several programs over their own `MockHost`s
and runs a submission as one frame, its messages and replies as the kernel runs them, a `$bulk` too,
and the scheduler role's due entries at the end of each block `at` moves past. `MockChain::stand` asks a
question and answers what it stands on beside its answer, and `moved` names the rows read for it that are
other than they were: a node answers a question that stands again for any one of them, so a test holds
that an act which leaves an answer alone leaves those rows alone (`crates/app/harness/src/tests/standing.rs`).
`src/kernel.rs` is the one place the kernel's names (`Refusal`, `ProgramId`, `ItemRef`,
`Scan`, …) become the SDK's (`Error`, `ProgramId`, `MessageId`, `Range`, …), byte for
byte; `kernel::error_from`/`refusal_from` convert an error. `examples/counter.rs` is a
program written with it alone

`reads_for(account, query)` puts a query in an envelope that names the account it is read for.
`program::query` opens it before the program's own `Query` decodes, and `ctx.reads_for()` answers
that account: a claim, which `identity_role`'s `ctx.reading()` judges by asking identity
whether the sending program runs the account. A signed key's envelope and one inside another are
refused. A program's `schema` declares it, so an asker reads there whether to use one
(`docs/roles.md`, A query for an account). `asked_within` opens one for a test's stand-in program.

The host sends kernel asks either as `Kernel` or, before that envelope is active, as a direct system `Execute` holding the role's inner ask. Both reach `Program::kernel`. An ordinary `Op` always goes to `execute`, even from the system. For reserved requests the SDK uses the host-provided origin, sender, cause and role binding. A signed submission or message still decodes as the program’s own `Op`, not a kernel ask.

`MockChain` keeps preparation tickets separately from ordinary reads. `preparations`,
`answer_preparation`, `ready_preparation` and `refuse_preparation` let a test drive the
pure byte preparation lifecycle explicitly; ordinary `answer_reads` is unchanged.

`ExecCtx::blob_hold_on(id, line)` attaches an already-readable blob to a program-owned
line without reading, copying or hashing its payload. An id that is not
logically readable is refused with `Env::unheld(what, id)`: put it with the program that fills
the blobs role, wait until a quorum of validators holds it, send again. A program that looks for
a blob itself refuses with the same words. Reusing a line replaces its old hold; repeating
the same id on that line is idempotent. Prefix release removes only this program's
lines. Attachment does not transfer or retire an upload bundle's independent custody. In a test
`MockChain::end_custody_as_its_putter_does` ends that custody of a blob `put_blob` put, and
`keeps_blob` says whether anything still keeps it. A blob programs put goes from every program of a
`MockChain` once the last of them released it, as it goes from a network.
`blob_unread(kind)` says for good that no block of the program reads the bodies of that kind it
holds. A network with a storage then keeps them there, and its validators need not: a query, or
`Ctx::query_outside` from a block, reads one as before, and an op that reads one is refused.
A program whose op still reads one is why a network can list no storage at all, so an op never
does, storages or not: `QueryCtx::in_op` tells it from a query, and `MockChain::list_a_storage`
has a test's blocks refused as such a network's are. `blob_stowed(id)` answers what the network
keeps of such a blob.

A placed program asks a server outside with `Ctx::http`, or reads its answer piece by piece with
`http_open`, `http_next` and `http_rest`. Such a server may send without end, so an answer read
whole is refused `capacity` once it is more than a block carries (`abi::BLOCK_BYTES`), and
`EventSplitter`, which splits an event stream into its events, refuses one event past that. The halo's
own one-call `http` reads until the server stops, so it is only for one the node's owner chose and
whose answers may be longer than a block, as storage-bucket's are.

`http_open_while` opens a request for a row of the chain, one that says the work is still wanted here: once
that row is gone the halo lets the request go, and it, or the stream's next piece, is refused. A program
whose calls wait in halo-queue opens them with its `placed_http_open`, whose row stands while a call is open
at its node, and where a request fails and `placed_still_mine` says false there is nobody to answer. So what
the network ended doesn't go on at the other server either. A halo from before this sends the request to its
end.

A placed program says what it does with `log!(ctx, "the provider answered", call = row.id, status = 429u16)`, a
line in the log its computer keeps of it (core's `docs/reference.md`, "The log of a placed program"). It
needs no grant and waits for nothing, and a halo from before logs lets it pass. Who may read one is the halo
program's to say, and what an agent reads of it stands on the chain. So a line takes literals, numbers and
truth values as they are, and anything else only as `Text(..)` (`src/log.rs`), by which its author says that
no person's words, address or secret can be in it. Say what a run waits for before it waits, and what came
after: what the halo itself writes there, such as why a run ended refused, needs no line. A test reads what
was said with `MockHost::take_logged`, and `run_placed` neither shows nor answers it.

`crosspond` is a program's door to other networks. `Program::CROSSPOND` (none by
default) names the protocol roles (`crosspond/<name>`, `is_protocol_role`) the
program speaks with their versions, and the entry a delivery runs: a frame the
program bound to the crosspond role sends as an account of another network
(`Env::delivery`, the `FOREIGN` bit) runs `Entry::run` in place of the program's
`Op`, and what it needs is the entry's to judge as it runs; every other frame, and
every frame of a program with no entry, decodes as its `Op` as before. `spoken::<P>()` is
what founding packs as the `ducktape.protocols` section (`SECTION`), and
`records::<P>()` (the entry's `records`: each role with the record of each
version) what it packs as the `ducktape.records` section (`RECORDS_SECTION`).
`delivered::<P>()` is what it packs as the `ducktape.delivered` section
(`DELIVERED_SECTION`): the shape of `Delivered`, recorded by the code that hands
one (`Program::DELIVERS`, crosspond's) and by each that takes one. `Delivered`
gains a field only at its end, as a `Later`, and `Delivered::read` passes over
one it does not know; `schema::diff::delivered` says whether two builds read it.
The `protocol` crate writes the entry.

`since` is the protocol version a program's code runs since. The SDK makes every
host call through `ask!`, which marks the code with the version `abi::began`
gives its op, and the linker drops the mark with the call. An `upgraded` that
cannot wait, or that lands only together with what it needs, is marked the same way, by `Upgrade::ctx`
and `Upgrade::lands_as_one`. `pack` refuses code
that kept no mark, and writes the newest as the `ducktape.since` section
(`SECTION`, a borsh `u64`), left out where every version runs the code. The
programs program refuses to schedule the code on a network whose voted version
is older at the block it lands. Nobody writes the version by hand, unlike what
`requires` states. `HostOp` and `CryptoOp` tags are marked. `Scheme`, the
`$carrier` acts and a halo's `Capability` words are not, since a signer or a node
sends them and no code names them. A later tag of any other kind (a `HashKind`, a `$reads` act) fails the
build of `since` until it is marked or ruled one of those.

`schema` is a program's interface as one borsh schema, what founding packs as the
`ducktape.schema` section (`SECTION`): `interface::<P>()` writes it and `roots` finds its op,
query and reply. A program says every table it keeps in `Program::TABLES`, or `&[]`: `interface`
refuses one that says nothing, and a `MockChain` a run that writes a key no table names. A library
that keeps rows in the programs linking it exports its own list, and each of them joins it to its
own with `joined` (halo-queue, mls-groups). A program whose upgrades walk older rows names each walk in
`Program::WALKS` (`moves::names`): `interface` writes them beside the tables, and `walks` reads them. Code
that keeps no `WALKED` table, where the place each walk reached stands, makes none. Of code that keeps one
and names no walk, as it was built before walks were named, `walks` answers that it can't say. Neither can
it of an interface with no tables, unless `reads_for` marks it: every code built with that mark had to say
its tables, so it keeps none, and an older one may have left out tables it kept. A program that asks another
by what its code says reads that interface with `ctx.schema_of(program)`, never out of the code: the programs
role keeps it, and a read of the code holds up its block for as long as the disk takes.
The ops a program names in `Program::FLUSHES` (`flushes`, the `ducktape.flushes` section) are those whose
writes a view reads as soon as its node predicts them; the writes of any other op show once a block carried it.
`Program::calls`, which a program answers with `program::calls!()`, is `Calls`, each program its
`Cargo.toml` links the contract of and each role whose crate it links, with the interface it was built
against (its own contract is held to say what it answers, and to link no contract the program
leaves out), packed as the `ducktape.calls` section (`CALLS_SECTION`): a `Callee::Role` where the program
fills a role (a network may fill it with another program that honours the contract), else a
`Callee::Program` by name. Each role whose trait it links and does not implement itself is there too, with an
interface that holds nothing but the trait ([docs/roles.md](../../../docs/roles.md), "Traits"), unless
`Program::ASKS_WHERE_KNOWN` names it.
A role's own crate (`crates/roles`, `Interface::BY_ROLE`) is a callee as a program's contract is, and none of
the program that answers that role itself, which its contract's `Interface::ROLE` or its `Program::FILLS` names
(`conformance::answers` holds it to that). `schema::contract` is the interface such a caller knows, with the
features the role names (`Interface::OPTIONAL`); `Program::LEAVES_OUT` stands in the interface of the program
that has one not, and `features::less` takes it from what the caller asks before `schema::judge::meets`
holds the two together.
Whom the view packed into the code asks stands apart, in its `ducktape.asks`
section (`asks::SECTION`), the same `Calls`, of those the program does not call by their contract. Each way a view has to
ask a program leaves a mark in its code (`asks`) that the linker drops with the code that asks, so what is
left is what that view can send: pack reads it, and nobody lists it. Each is named with the part of its
interface that is asked (`schema::part`): the queries, the replies that answer them, and of the ops all where
the view sends any of its own program's or holds a role's as its `Op`, else those it sends by their type
(`act`), but none of the traits it implements. So a view is held to a newer program by what it asks of it and by nothing else that
program grew. A program only a view asks may run nowhere: a view draws without it. What of its calls a code
cannot run without is its `Program::REQUIRES`, packed as the `ducktape.requires` section of every program, an empty one where it needs nothing: by role
what it reaches through a role, whichever program fills it, and by id only a program it calls by
that id. The same section states the roles the program itself fills (`Stated::fills`): those of
`Program::FILLS`, then each protocol role `Program::CROSSPOND` speaks and each role whose trait
`Program::IMPLEMENTS` names, the traits it asks others by with the versions it knows (`Stated::asks`, from
`Program::ASKS` but for those in `Program::ASKS_WHERE_KNOWN`; [docs/roles.md](../../../docs/roles.md), "Traits"), and those protocol roles it takes from
every linked network (`Stated::every_link`, from the entry's `every_link`), which crosspond opens with
no port. A protocol role is stated there alone, and a `FILLS` that names one does not compile. Last come the programs
an update to this one goes in after: those of `Program::SPLIT_OFF`, which do since this code what the program did
itself and come along where they do not run, and those of `Program::LANDS_AFTER`, whose newer code this one expects though
no interface shows it. `Stated::new_since` answers which of them the replaced code did not name yet, and those alone count. A reader built before a kind of statement
passes over it. `schema::judge` lets code go live beside an absent callee it does not need
(`Call::stops`), and says of one that does not meet it whether that callee has to come first (`Unmet`: it runs nowhere, or runs an
interface the one built against `grew` from) or is the newer of the two. Each finding is a `Reason`:
`says`, what a person has to know, by the name the reader gives the callee, and `shows`, what the two
interfaces differ in. Of two codes of one app `no_way_back` says why the older one could not run again
over what the newer one wrote: another set of tables, or a walk it does not name. `runs_again` asks only whether the
older one would run over those rows at all, for whoever mends a program that broke: it reads each table both keep as
the older code does (`diff::newer_rows`), so a kind or a field that code passes over (`abi::open`) stops nothing, and
where a new walk, a table the newer one let go of or an interface that says neither leaves it open, it says so.
`schema::diff` compares two interfaces. `differences`, `decoded` and `sent` say
where a new interface reads old bytes otherwise (pack's `schema-diff` prints them), and
`differences` also which op or query is gone, `met`
what each request of a caller built against one meets in the other (what it sends and the other
can't read, and what it may be answered and can't read itself; an op that now says what it returns is
met by no caller built before it did, which reads no return), and
`agrees` says whether the variants a client sends (`Direction::Sends`) or reads
(`Direction::Reads`) of its own enum agree, at the same tag and name and with the same shape,
with an enum another program's section declares. A variant only one side has is never a
difference when reading, and is one when sending only if the client can send it.

`section::read` reads the first named custom section from a code blob, and `section::read_each`
several of them in one walk of it.
`section::list` finds custom-section names and payload ranges with header-sized
reads and section names, not whole payloads. Both reject boundaries
beyond the blob body. These offsets address the body, not the framed blob.

`MockHost` keeps host-operation counts in `work`: `sets` includes owned sets,
`deletes` counts delete calls, and `emissions` includes foreign emissions. These
count calls, including same-value sets, not distinct committed state changes. `blob_pieces`
counts the pieces of blobs those reads decode, 1 MiB at most each, and `blob_piece_bytes` the bytes
in them, as core prices them: the piece decoded last is read again for nothing.

`MockHost` answers a scan as the kernel does: it takes an entry before it checks the limit, so a
scan limited to zero rows still answers the first entry its range admits. A program that wants
no rows sends no scan.

`MockHost` serves a blob of `in_custody` as a node does one no program put: while the program that
fills the blobs role answers `Held` for it. A test of that program seats it as its own sibling.

`MockHost` asks programs on one stack, as the kernel does: a program that is answering a query is
asked nothing more until it answered, neither a query nor a key's owner (`Program::resource`), and
the asker reads the kernel's refusal (`PROTOCOL`). An op's program is not on it: each query an op
makes starts a stack of its own.

## When a program's code is upgraded

`Program::upgraded(upgrade)` runs once on the new code in the block a `Set` lands it, called by the
kernel before any frame of that block, so nobody meets new code over rows it cannot read. Code
that landed before its network voted the protocol version that calls it (`Version::Upgraded`) is
called as that version begins. By default it
does nothing. A program overrides it to make again the registrations its `init` makes (a `Set`
runs no `init`) and to start what its older rows need, a page a run, with
[`moves`](../moves/README.md). `init` and `upgraded` see the roles as they stood before the block, and
by older rules a program landing in the same round may still run its older code. So what either asks of
another program goes through `moves::land`, which waits there until those programs have landed. Refusing in
the landing block keeps the old code and everything it kept: refuse
only where the new code cannot run at all.

`Upgrade` hands out the context in three ways, and `Upgrade::from` is the code that ran before:

- `ctx` marks the code as needing `Version::Upgraded`, so a network that runs an older version refuses
  to schedule it and says why. A program takes it where its new code is wrong until `upgraded` has
  run: it registers itself there, or it cannot find what its older rows hold until they are moved.
  Below that version nobody calls it, and that would last until someone who knows sent the ops.
- `lands_as_one` marks the code as needing `Version::AsOne`. A program takes it where new code that lands
  beside it asks it something new as it lands, while it needs new code of theirs itself. Below that
  version such changes land one after another in the order of their names, so the first of them meets
  older code, is refused, and every change that needs it is refused with it. scheduler takes it, since
  nearly every program books with it as it lands. release has the validators' people asked for that
  version, and what needs the scheduler waits with it until it begins.
- `may_wait` leaves no mark. A program takes it where its new code answers right over the older rows,
  or refuses, saying so, the one thing it cannot do yet. A network on an older version may take that
  code, and its walks start as the version begins.

## Saying what answers a query

Every variant of a `Query` that derives `Ask` says what answers it, and the SDK holds the program to it.

- `#[ask(Reply::List(PageResponse<Row>))]` names the reply and what it carries.
  A query that may be answered by another reply too names it after the first: `#[ask(Reply::Roots(PageResponse<Row>), Reply::Thread)]`.
  A caller that asks through `ask::Roots` gets the first.
- `#[ask(bytes)]` is answered in bytes that are no `Reply`, which `Program::answer` writes.
- `#[ask(as query)]` is answered as another query of the same program is, the one whose borsh bytes its field `query` holds.

A program takes them up with `const ANSWERS: Option<Answers<Query, Reply>> = Some(Query::ANSWERS);`.
`program::query` then refuses any other reply of a handler with the code `unexpected_reply`, so the contract cannot say one thing and the program do another.
`export!` and `export_awaiting!` write the same relation into the wasm as the custom section `ducktape.answers`: a line per query, its name and then the names of the replies that answer it, separated by spaces.
The names end the line where the answer is no `Reply` of its own.
What a program keeps for owners of their own stands in the same way as `ducktape.owns`, from its `Program::OWNS` (`program::owns`; the README of [programs](../../system/programs/README.md) says what reads it).

The deploy check (pack's `runs-together`), the Software page and release (`schema::judge::meets`) read the section to tell which requests of a program's callers meet a change of its replies.
So a program may gain a query with a reply of its own while callers built before it run on, and may not answer a query they know by a reply they do not.
A program that leaves `ANSWERS` out is answered for as before, and there every query counts as one that any reply may answer.

### Handlers by query

A program may have the SDK pick the handler as well.
Put `#[answers]` on the query enum and `program::answers!(Query);` in the program instead of a `query` of its own.
In the provider crate import the contract's `ask` module and implement `answers::Respond<ask::Variant>` for each query, or write them together with `program::respond!` as in `tests/answers.rs`.
Such a handler returns only what its reply carries (a tuple in declaration order for named reply fields) or an error, and the derive wraps it.
Every query then has exactly one reply.
