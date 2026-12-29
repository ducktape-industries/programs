# protocol

What crosses a link to a protocol role (`crosspond/<name>`), for the programs that implement one.
No raw op crosses a link to a protocol role: only an `Envelope { version, op }` written in one
version of the role's protocol.

## A protocol
A protocol is one crate under `crates/protocols`, and three things in it:

- **the trait a program implements**, named for the protocol (`Messaging`, `Release`), with one
  method for each message. Its methods are the whole list of what a network must be able to do to
  take part, whatever program does it and however that program is built.
- **the wire**: `Op`, one variant for each of those messages, and `Answer`.
- **`take`**, which runs an op by its method, and `send`, which writes one to a link.

`impl Protocol for Op` names the role (`ROLE`), the answer (`Answer`) and each version the two were
written in, oldest first (`VERSIONS`), with the record of each (`records()`). A record is the
baseline JSON of the borsh schema of `(Op, Answer)` (`record`, `baseline`, the same text founding
writes an interface's baseline in), and a version is the sha256 of its record (`version_of`), so a
version is found by its hash and names exactly the bytes it carries. A protocol crate commits each
record and generates `VERSIONS` and `records()` from them in its build script (`versions::write`); a
new version is a new record, added at the end. Files and forge draw a record, by its `.schema` name,
through the SDK's `schema-view`. A program's code carries the records of every version it speaks in
its `ducktape.records` section (the entry's `records`, packed by founding), so a linked network that
asks crosspond with `Learn` gets each record, one version at a time, checked by its sha256.

Versions only grow. Another network may keep writing any version both ends speak, so the
current `(Op, Answer)` must read every recorded version's bytes: a protocol crate's test walks
each record against the current one with `pack::protocol` and accepts only `Appended` (a
variant added at an enum's end). programs refuses a change that would leave a role speaking
versions that do not begin with those it speaks now.

## Implementing it
First implement it, then take its role:

1. `impl Messaging for MyProgram`, every method of the trait.
2. `const CROSSPOND: Option<Entry> = Some(protocol::entry!(MyProgram: messaging_protocol));` in
   `impl Program`, one entry naming the crate of every protocol the program implements. It does not
   compile without each one's trait, and packing writes its versions in the code's
   `ducktape.protocols` section. It is also the one place its code states that it fills their roles
   (`Stated::fills`): `Program::FILLS` names none of them.
3. A change (programs' `Publish`) gives the program the role. programs refuses one that gives a
   protocol role to a program whose code names no version of it.
4. The network opens the role to each network it takes it from (crosspond's `Decide`), because a message may
   ask something of it. A protocol whose messages ask nothing of the network they reach needs no such
   act, and the program that implements it is what knows so: its entry names the role in `every_link`,
   and crosspond takes it from every linked network, those linked later too:

   ```rust
   const CROSSPOND: Option<Entry> = Some(Entry {
       every_link: &[EveryLink { role: PORT, told: told_of_links }],
       ..protocol::entry!(Profile: profile_protocol)
   });
   ```

   `told` writes the program's own op up to its last field, an `Option<LinkId>`. crosspond sends it with
   none as the role comes to be open so and with a link once its other end is known, so the program tells
   the other networks then what it has to tell, with nobody sending anything by hand.

A delivery runs only when crosspond runs it for an account of another network (the program SDK's
`Env::delivery`), and an op that is no op of a protocol the program implements is refused
(`invalid_input`): another network reaches a program by nothing else. The entry finds the protocol by
the envelope's version (`unsupported` for one it does not speak, naming those it does), checks the op against that
version's record before the method runs and the answer after it (`invalid_input` for bytes outside
it), and hands the method the `Peer`: the link, their account there, the account identity issued them
here and the version.

Any account of another network can `Send` to the port, beside the program filling the role there,
which sends with `SendFor`. The entry refuses an op that program did not send (`unauthorized`) before
its method runs, so no method has to ask. The ops an account may say by itself, since they are its own
word and not its network's, are the ones the protocol names in `Protocol::is_an_accounts_word`, which
names none unless a protocol says otherwise: messaging names a post, a notice, an edit, a delete and a
reaction. Who sent an op crosspond answers from the packet it proved (its `Delegated`), never the bytes
handed over: a packet to another port the same program fills may hold any bytes, a
`Delivered { via, op }` among them.

## Sending
Nobody asks first whether the other end implements a protocol: an op is sent, and the network it
reaches takes it or refuses it with its reason, which comes back to `told`. crosspond there refuses
one for a role no program fills or a port not open to the link, and the program's entry one in a
version it does not speak.

`send(ctx, Sending { link, op, account, told, about })` writes the op and sends it with crosspond's
`SendAbout`, which also carries the card of each account of this network `about` names (the accounts
the op mentions). What crosspond proved of the versions the other end speaks (crosspond README,
"Protocol roles and carrying blobs") says only how the op is written: in the newest version both ends
speak (`common`), or, where none is known or that one has no word for the op, in the oldest that has.
Versions only grow, so the oldest that has the op is the one the most networks read. A program that
holds something back until the other end says a word asks `can_say` first: an end whose version has no
such word never will. So does one whose newer op says more than an older one: an end that knows only
the older refuses the newer and hears nothing, so it is told the older, as release tells a release to
a network that reads no checksum. An op over a link
that is closed or not confirmed yet is crosspond's to refuse, in the sender's own frame, so a program
whose state must end whatever became of the link asks crosspond's `Link` first.
