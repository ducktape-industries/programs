# release

A network publishes prebuilt program, view and core releases in named channels, and the networks
that follow a channel take each release and apply it themselves. Only metadata travels as
release's ops; the bytes a release names cross a link once, when the following network asks for
them, by crosspond's `Offer` and `Request`. release fills the protocol role `crosspond/release`
and speaks the `release-protocol` crate's protocol there (crosspond README, "Protocol roles and
carrying blobs").

## Publishing

`Publish { channel, what, note, source, tag }` makes a release the channel's newest of its
subject: `program:<name>`, `view:<name>` or `core`. A program or view release names code this
network holds as a `program` blob at the length given; `params` says whether the publisher's own
Set of it changed the program's params. A core release names each platform's node and halo
binaries. release holds each blob it publishes until a newer release of the same subject replaces
it, and offers it to each following link for as long as it holds it.

Each release is told to every following link a page (`crosspond_contract::MAX_PAGE` links) a block:
`Send { channel, n }` offers the bytes and sends `Released` for release's own account, then books
the next page through the scheduler. A link that begins to follow gets the channel's newest
release of each subject the same way (`CatchUp`).

## Following

A plain `Send` from any account of another network reaches a protocol port too, so release takes
`Follow`, `Unfollow` and `Released` only through `crosspond/release` on the other end: crosspond
names the role a packet came through (`Delivered.via`), and only the program filling that role
there sends through it. `Follow { link, channel, auto, ring }` sends `Follow { channel }` from
release's own account; it is refused `not_yet` while crosspond has heard no version of the
protocol on that link. A release that arrives before the follow's answer is taken: the channel's
row is kept from the moment it is asked.

Each arrived release is walked through one state machine:

```mermaid
stateDiagram-v2
    [*] --> Announced: auto off
    [*] --> Requesting: auto on
    Announced --> Requesting: Go
    Requesting --> Held: every blob received
    Requesting --> Failed: a fetch failed
    Requesting --> Withdrawn: Withdraw
    Failed --> Requesting: Go
    Withdrawn --> Requesting: Go
    Held --> Scheduled: programs took the Set
    Held --> SetRefused: programs refused it
    Held --> ReadyToSet: auto off, params changed, or core
    Announced --> Superseded: a newer release of its subject
    Requesting --> Superseded
```

- A release of a program or view this network does not run is answered `NotRunning` and kept
  nowhere: release never installs a program.
- A subject takes its releases from one followed channel, the first that sends one; another
  channel's release of it is answered `NotSource` until `Source` names that channel or the source
  channel is unfollowed.
- Code that already runs, or a release whose code is already being fetched or applied, is
  answered `AlreadyHave`.
- With `auto` on, a program release whose publisher kept params is Set over the live code with
  the live params kept byte for byte (`ScheduleOverIn`, `NOTICE` blocks ahead, expecting the live
  code), and a view release is `SetView`, each only for a name whose holder lists release's own
  account (programs `Owner`: one of its `Accounts`, or a member of its `Group`), since programs
  takes a Set only from a name's holder. An arrival whose Set is in flight (`Held`) is not
  superseded: programs' answer ends it. A release whose publisher changed params, a name whose
  holder does not list release, every core
  release, and every release with `auto` off end `ReadyToSet` for the ring account to apply: a
  Set, or for core the validators' vote on valset's `Motion::Core` naming the arrival's
  platforms and protocol version (valset README, Protocol decisions).
- release retries nothing. Each state the ring account must act on rings it through the
  notifications role, as object `arrival/<n>`: `Announced`, `Failed` and `SetRefused` ring,
  `ReadyToSet` alerts, and `Scheduled` is present.

## Who may call each op

- `Publish`: the validators' vote, or for a program or view the account holding its name
  (programs `Owner`); for core, the account holding release's own name.
- `Follow`, `Unfollow`, `Settings`, `Source`: the validators' vote or the holder of release's name.
- `Go { arrival }`, `Withdraw { arrival }`: the account its channel rings, or the vote or the
  holder of release's name.
- `Send`, `CatchUp`: anyone; release books each page itself, and a page past the last does nothing.
- `Answered`, `Carried`: crosspond alone, when a sent op is acked or a requested blob's fetch ends.

## Queries

`Published` and `Release` read what this network published, `Subscribers` the links following a
channel, `Follows` the channels followed here, `Sources` where each subject takes its releases
from, `Arrival` and `Arrivals` what arrived, and `Notes { codes }` the note of the release that
carried each code, published here or arrived and held. Every list is a page.
