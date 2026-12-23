# release

A network publishes prebuilt program, view, core and web app releases in named channels, and the networks
that follow a channel take each release and apply it themselves. Only metadata travels as
release's ops; the bytes a release names cross a link once, when the following network asks for
them, by crosspond's `Offer` and `Request`. release fills the protocol role `crosspond/release`
and speaks the `release-protocol` crate's protocol there (crosspond README, "Protocol roles and
carrying blobs").

## Publishing

`Publish { channel, what, note, source, tag }` makes a release the channel's newest of its
subject: `program:<name>`, `view:<name>`, `core` or `web`. A program or view release names code this
network holds as a `program` blob at the length given; `params` says whether the publisher's own
Set of it changed the program's params. A core release names each platform's node and halo
binaries, and a web release the archive of the web app a network's nodes serve, a blob of kind
`web`: one of another kind is refused here, since no network's vote would take it. release holds each blob it publishes until a newer release of the same subject replaces
it, and offers it to each following link for as long as it holds it.

Each release is told to every following link a page (`crosspond_contract::MAX_PAGE` links) a block:
`Send { channel, n }` offers the bytes and sends `Released` for release's own account, then books
the next page through the scheduler. A link that begins to follow gets the channel's newest
release of each subject the same way (`CatchUp`), and so does one that asks again. A page asks
crosspond of each link whether it is open: one that closed loses its own subscription there and
the others are told as ever.

What a follower made of a release comes back as the answer to its packet (`Taken`, crosspond's
alone), and `Answers { channel }` keeps each follower's last answer of each subject: taken in
hand, already running, taken from another channel, not run there, or why it was refused.

A link that speaks only a version of the protocol from before a kind of release existed is passed
over for a release of that kind, with that as its answer in `Answers`, and told it when it follows
again speaking a newer one.

## Following

A plain `Send` from any account of another network reaches a protocol port too, so release takes
`Follow`, `Unfollow` and `Released` only through `crosspond/release` on the other end: crosspond
names the role a packet came through (`Delivered.via`), and only the program filling that role
there sends through it. `Follow { link, channel, auto, ring }` sends `Follow { channel }` from
release's own account; it is refused `not_yet` while crosspond has heard no version of the
protocol on that link. A release that arrives before the follow's answer is taken: the channel's
row is kept from the moment it is asked. When the link closes, `Follows` says `LinkClosed`, a fetch
over it ends `Failed`, a subject takes its releases from the next channel that sends one, and
`Unfollow` removes the row without asking anyone.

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
    Scheduled --> Landed: programs says it landed
    Scheduled --> NotLanded: programs says why it did not
    NotLanded --> Held: Go
    SetRefused --> Held: Go
    ReadyToSet --> Held: Go, once release may set the name
    Held --> SetRefused: programs refused it
    Held --> ReadyToSet: auto off and no go, params changed, or core or web
    Held --> Review: it breaks the live code's interface or meets a callee's otherwise
    Review --> Scheduled: Go
    Review --> Superseded
    Announced --> Superseded: a newer release of its subject
    Requesting --> Superseded
```

- A release of a program or view this network does not run is answered `NotRunning` and kept
  nowhere: release never installs a program.
- A subject takes its releases from one followed channel, the first that sends one; another
  channel's release of it is answered `NotSource` until `Source` names that channel or the source
  channel is unfollowed.
- Code that already runs, the web app the network serves already (valset's `Web`), or a release
  whose code is already being fetched or applied, is answered `AlreadyHave`.
- Every program release, once held, is judged before anything else, with the program SDK's
  `program::schema::diff`, the comparisons the deploy schema check makes:
  - against the program's own code: release reads the `ducktape.schema` section of both, and a
    Breaking difference (`differences`: its code reads the other's old bytes otherwise) holds it;
  - against each program it calls: its code's `ducktape.calls` section names each, by the role
    it fills or else by its name, with the interface it was built against (founding writes it from
    the crate's links). release finds a role's program in this network's role table, so a network
    that fills the role with another program judges against that one, and holds the release when,
    by `diff::called`, it meets one that runs here otherwise: an op or
    query it sends that the callee reads otherwise, or a reply the callee writes that it does not
    read. A callee that runs nowhere here, or a role nothing fills, holds the release only where
    its code needs it (`judge::stops`): its `ducktape.requires` section names the programs it cannot
    run without, so harness, which calls rank and does not need it, is Set on a network without rank.
    That section names programs, not roles, so an unfilled role holds it where one of those programs
    does not run here. Code that carries no `ducktape.requires` section is held for any callee absent,
    and code that carries no `ducktape.calls` section is held too, since what it calls is
    unknown. The deploy check's rulings and its relief for replies only new requests get are a
    reviewer's to apply, so release holds what they would pass.
  Both are judged against the code that will run at the height a Set sent now lands
  (`NOTICE` blocks ahead), which programs answers with every Set already booked counted
  (`ProgramsAt`, `ViewsAt`), and the release is Set over that code. So one of two releases of a
  subject close together lands over the other, and a Set someone else booked is never undone.
  A held release, or one whose interfaces could not be read, ends `Review { why, over }` (`over`
  the code it was judged against) and rings the ring account, so naming an agent as the ring
  account has an agent review it. Its account's `Go` is the review's answer: it Sets the release as
  it is over `over`, so code that moved since ends `SetRefused` rather than land unjudged. A view,
  core or web release has no interface of its own and is not compared.
- With `auto` on, or once the ring account said `Go`, a program release whose publisher kept params is Set over the code that will run there with
  its params kept byte for byte (`ScheduleTold`, `NOTICE` blocks ahead, expecting that
  code), and a view release is `SetView`, each only for a name whose holder lists release's own
  account (programs `Owner`: one of its `Accounts`, or a member of its `Group`), since programs
  takes a Set only from a name's holder. An arrival whose Set is in flight (`Held`) is not
  superseded: programs' answer ends it. A release whose publisher changed params, a name whose
  holder does not list release, every core
  and web release, and every release with `auto` off that nobody said `Go` to end `ReadyToSet` for the ring account to apply: a
  Set, or for core the validators' vote on valset's `Motion::CoreUpdate` naming the arrival's
  platforms (valset README, Protocol decisions), and for web the vote on
  `Motion::Web` naming its archive (valset README, The web app), whatever `auto` says: the page runs
  with the keys of whoever opens it.
- programs tells release how each Set ended (`SetEnded`), in the block it ends: `Landed`, or
  `NotLanded` with why, when the kernel refused the code or the Set was cancelled or overruled, which
  leaves the code that ran. release books and asks nothing while it waits, since a Set may wait past
  the block it was scheduled for.
- `Go` of an arrival release already holds (`SetRefused`, `NotLanded`, `ReadyToSet`) judges and Sets
  the held bytes again; one it does not hold is fetched first. A `ReadyToSet` takes a `Go` only once
  the name's holder lists release. Code that programs refused because it needs a protocol version
  the validators had not voted (`ducktape.since`) is Set by a `Go` after that vote.
- release retries nothing. Each state the ring account must act on is told to it through the
  notifications role, as object `arrival/<n>`: `Announced`, `Failed`, `SetRefused`, `NotLanded`,
  `Review` and `ReadyToSet` alert, and `Scheduled` and `Landed` are present. None rings: nobody is waiting on the other end.
  `Words { change }` words each for the role by where the arrival stands now; it opens nothing, since
  release shows its arrivals nowhere itself. The report's detail is the same words, as an agent hears
  them.
- Each state is reported before release sends the message whose answer moves the arrival on (a
  `Request`, a `ScheduleTold`), since that answer runs before anything release emits after the
  message and attribution refuses a revision no later than the last it took.
- Only crosspond knows whether a request has ended, so an arrival that ends while one is
  unanswered sends `Cancel` and takes a refusal for a request that ended already.

## Who may call each op

- `Publish`: the validators' vote, or for a program or view the account holding its name
  (programs `Owner`); for core and web, the account holding release's own name.
- `Follow`, `Unfollow`, `Settings`, `Source`: the validators' vote or the holder of release's name.
- `Go { arrival }` (apply it: fetch an announced, failed or withdrawn release and Set it as `auto`
  would, or Set one held for review as it is), `Withdraw { arrival }`: the account its channel
  rings, or the vote or the holder of release's name.
- `GoLatest { after }` (update all): anyone; it says go only to the newest arrivals that wait for
  one (as `Go` takes, but never one in `Review`) and whose go the sender gives, a
  page of subjects at a time, and returns the subject to resume after.
- `Send`, `CatchUp`: anyone; release books each page itself, and a page past the last does nothing.
- `SetEnded`: programs alone, in the block a Set release scheduled ends.
- `Settle { arrival }`: release alone, from a run its code booked for a Set it scheduled before
  programs told it how one ends.
- `Answered`, `Taken`, `Carried`: crosspond alone, when a sent op is acked or a requested blob's fetch ends.

## Queries

`Published` and `Release` read what this network published, `Subscribers` the links following a
channel, `Answers` what each made of its releases, `Follows` the channels followed here, `Sources` where each subject takes its releases
from, `Arrival` and `Arrivals` what arrived, `Latest { page, asker }` each subject's newest arrival (where the update
of each program, view, core or web app stands, which the Apps view reads) with whether it waits for a go and
whether `asker` gives it: the account its channel rings, or one release's holder lists, and `Notes { codes }` the note of the release that
carried each code, published here or arrived and held. Every list is a page.
