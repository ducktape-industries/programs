# protocol

What crosses a link to a protocol role (`crosspond/<name>`), for the programs that speak one.
No raw op crosses a link to a protocol role: only an `Envelope { version, op }` written in one
version of the role's protocol.

## A protocol
`impl Protocol for P` names its role (`ROLE`), its wire op and its answer (`Op`, `Answer`), and
each version it was written in, oldest first (`VERSIONS`), with the record of each
(`records()`). A record is the baseline JSON of the borsh schema of `(Op, Answer)` (`record`,
`baseline`, the same text founding writes an interface's baseline in), and a version is the
sha256 of its record (`version_of`), so a version is found by its hash and names exactly the
bytes it carries. A protocol crate commits each record and generates `VERSIONS` and
`records()` from them in its build script (`versions::write`); a new version is a new record,
added at the end. Files and forge draw a record, by its `.schema` name, through the SDK's
`schema-view`. A program's code carries the records of every version it speaks in its
`ducktape.records` section (the entry's `records`, packed by founding), so a linked network that
asks crosspond with `Learn` gets each record, one version at a time, checked by its sha256.

Versions only grow. Another network may keep writing any version both ends speak, so the
current `(Op, Answer)` must read every recorded version's bytes: a protocol crate's test walks
each record against the current one with `founding::protocol` and accepts only `Appended` (a
variant added at an enum's end). programs refuses a change that would leave the role speaking
versions that do not begin with those it speaks now.

## Speaking it
A program fills the role and implements `Speaks<P>`: `take` runs a peer's op and answers it,
`needs` names what the op touches (none by default). Its entry is
`const CROSSPOND: Option<Entry> = Some(protocol::entry!(MyProgram: P));`, one entry for every
protocol it speaks. A delivery runs only when crosspond runs it for an account of another
network (the program SDK's `Env::delivery`). The entry finds the protocol by the envelope's
version (`unsupported` for one it does not speak), checks the op against that version's record
before `take` and the answer after it (`invalid_input` for bytes outside it), and hands `take`
the `Peer`: the link, their account there, the account identity issued them here, the
version, and `via`, the role the packet came through there: crosspond hands the entry
`Delivered { via, op }`, `via` none for a plain `Send` by any account of that network and
`Some(role)` for a `SendFor` of the program filling that role there.

## Sending it
`send::<P>(ctx, Sending { link, op, account, told, about })` writes the op in the newest version
both ends speak (`chosen`, over the versions crosspond proved the link's other end speaks,
`heard`) and sends it with crosspond's `SendAbout`, which also carries the card of each account
of this network `about` names (the accounts the op mentions). It is refused `not_yet` while the link has
proved no version this program speaks: crosspond learns them from the letters the link's relays write
each other once the role is ported there. `untold::<P>(ctx, link, op)` answers why that send would
be refused, without sending: a program whose own state must end whatever the other end speaks asks
it first. Whether the link is open is crosspond's to say.
