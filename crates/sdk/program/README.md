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
bound to the validators role), `export!`, `Awaiting` and `export_awaiting!` (an `async
fn execute(ctx: Ctx, op)` whose `ctx.call(target, &op).await` waits, parked between
blocks when it must, for the target's answer; `Call::ticket` starts that same call and
returns its ticket so its caller can release a ticket-scoped reply line;
`ctx.carry_raw_as(account, target, payload)` carries an op of an account the program runs,
whose target sees that account as its sender and no program as its origin), `ctx.schedule(height, target, &op)` and
`ctx.cancel(entry)` (a run of `target` at a later height, through the scheduler role,
and its cancel), `defer` and `resolve` (how a called program answers later), `Error` and
its constructors and `decoded` and `MockHost`, the native host the same contexts run
over in a test, and `MockChain`, which seats several programs over their own `MockHost`s
and runs a submission as one frame, its messages and replies as the kernel runs them,
and the scheduler role's due entries at the end of each block `at` moves past.
`src/kernel.rs` is the one place the kernel's names (`Refusal`, `ProgramId`, `ItemRef`,
`Scan`, …) become the SDK's (`Error`, `ProgramId`, `MessageId`, `Range`, …), byte for
byte; `kernel::error_from`/`refusal_from` convert an error. `examples/counter.rs` is a
program written with it alone

`reads_for(account, query)` puts a query in an envelope that names the account it is read for.
`program::query` opens it before the program's own `Query` decodes, and `ctx.reads_for()` answers
that account: a claim, which `identity_contract`'s `ctx.reading()` judges by asking identity
whether the sending program runs the account. A signed key's envelope and one inside another are
refused. A program's `schema` declares it, so an asker reads there whether to use one
(`docs/roles.md`, A query for an account). `asked_within` opens one for a test's stand-in program.

The host sends kernel asks either as `Kernel` or, before that envelope is active, as a direct system `Execute` holding the role's inner ask. Both reach `Program::kernel`. An ordinary `Op` always goes to `execute`, even from the system. For reserved requests the SDK uses the host-provided origin, sender, cause and role binding. A signed submission or message still decodes as the program’s own `Op`, not a kernel ask.

`MockChain` keeps preparation tickets separately from ordinary reads. `preparations`,
`answer_preparation`, `ready_preparation` and `refuse_preparation` let a test drive the
pure byte preparation lifecycle explicitly; ordinary `answer_reads` is unchanged.

`ExecCtx::blob_hold_on(id, line)` attaches an already-readable blob to a program-owned
line without reading, copying or hashing its payload. It returns the host refusal
when the id is not logically readable. Reusing a line replaces its old hold; repeating
the same id on that line is idempotent. Prefix release removes only this program's
lines. Attachment does not transfer or retire an upload bundle's independent custody.

`crosspond` is a program's door to other networks. `Program::CROSSPOND` (none by
default) names the protocol roles (`crosspond/<name>`, `is_protocol_role`) the
program speaks with their versions, and the entry a delivery runs: a frame the
program bound to the crosspond role sends as an account of another network
(`Env::delivery`, the `FOREIGN` bit) runs `Entry::run` and is judged by
`Entry::needs` in place of the program's `Op`; every other frame, and every frame
of a program with no entry, decodes as its `Op` as before. `spoken::<P>()` is
what founding packs as the `ducktape.protocols` section (`SECTION`), and
`records::<P>()` (the entry's `records`: each role with the record of each
version) what it packs as the `ducktape.records` section (`RECORDS_SECTION`).
The `protocol` crate writes the entry.

`since` is the protocol version a program's code runs since. The SDK makes every
host call through `ask!`, which marks the code with the version `abi::began`
gives its op, and the linker drops the mark with the call. `pack` refuses code
that kept no mark, and writes the newest as the `ducktape.since` section
(`SECTION`, a borsh `u64`), left out where every version runs the code. The
programs program refuses to schedule the code on a network whose voted version
is older at the block it lands. Nobody writes the version by hand, unlike what
`requires` states. `HostOp` and `CryptoOp` tags are marked. `Scheme` and the
`$carrier` acts are not, since a signer or a node sends them and no code names
them. A later tag of any other kind (a `HashKind`, a `$reads` act) fails the
build of `since` until it is marked or ruled one of those.

`schema` is a program's interface as one borsh schema, what founding packs as the
`ducktape.schema` section (`SECTION`): `interface::<P>()` writes it and `roots` finds its op,
query and reply. A program says every table it keeps in `Program::TABLES`, or `&[]`: `interface`
refuses one that says nothing, and a `MockChain` a run that writes a key no table names. A library
that keeps rows in the programs linking it exports its own list, and each of them joins it to its
own with `joined` (halo-queue, mls-groups).
`Program::calls`, which a program answers with `program::calls!()`, is `Calls`, each program its
`Cargo.toml` links the contract of, with the interface it was built
against (its own contract is held to say what it answers, and to link no contract the program
leaves out), packed as the `ducktape.calls` section (`CALLS_SECTION`): a `Callee::Role` where the program
fills a role (a network may fill it with another program that honours the contract), else a
`Callee::Program` by name. What of that a code cannot run without is its `Program::REQUIRES`, packed
as the `ducktape.requires` section of every program, an empty one where it needs nothing:
`schema::judge` lets code go live beside an absent callee it does not need (`stops`). `schema::diff` compares two
interfaces. `differences`, `decoded` and `sent` say
where a new interface reads old bytes otherwise (pack's `schema-diff` prints them), `called`
what a caller built against one meets in the other (`sent`'s Breaking and `decoded`'s unread), and
`agrees` says whether the variants a client sends (`Direction::Sends`) or reads
(`Direction::Reads`) of its own enum agree, at the same tag and name and with the same shape,
with an enum another program's section declares. A variant only one side has is never a
difference when reading, and is one when sending only if the client can send it.

`section::read` reads the first named custom section from a code blob.
`section::list` finds custom-section names and payload ranges with header-sized
reads and section names, not whole payloads. Both reject boundaries
beyond the blob body. These offsets address the body, not the framed blob.

`MockHost` keeps host-operation counts in `work`: `sets` includes owned sets,
`deletes` counts delete calls, and `emissions` includes foreign emissions. These
count calls, including same-value sets, not distinct committed state changes.

`MockHost` answers a scan as the kernel does: it takes an entry before it checks the limit, so a
scan limited to zero rows still answers the first entry its range admits. A program that wants
no rows sends no scan.

## Binding an answer to a query

A free-form `Program::query` chooses a reply variant, and `Program::answer` can even return raw bytes.
A query's `#[ask]` alone describes the reply to its callers but does not constrain either handler.
To make that association binding, derive `Ask` with `#[answers]` on the query enum and give every variant an `#[ask]`.
Use `program::answers!(Query);` instead of implementing `query` by hand.
The contract crate generates `Query::answers::<Provider>()` without linking a provider.
In the provider crate import the contract's `ask` module and implement `answers::Respond<ask::Variant>` on the local program for each query, or write those implementations together with `program::respond!` as in `tests/answers.rs`.
The handler returns only its payload (a tuple in declaration order for named reply fields) or an error.
The derive wraps the payload and generates one `QueryVariant ReplyVariant` line per arm, separated by a space and terminated by a newline, in the same `Answers` value.

The SDK uses that dispatcher for wire queries even if a raw `answer` exists.
Both `export!` and `export_awaiting!` emit its lines as the `ducktape.answers` wasm custom section for the exported program only.
The deploy checker can then tell which answers only a newer caller can receive.
Only generated dispatch carries this evidence: never supply an independent route list.
A program without typed dispatch keeps its previous wire behavior and supplies no routes.
