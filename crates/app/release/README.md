# release

A network publishes prebuilt program, view, core and web app releases in named channels, and the
networks that follow a channel take each release and install it, at a person's press or by
themselves. Only metadata travels as release's ops; the bytes a release names cross a link once,
when the following network asks for them, by crosspond's `Offer` and `Request`. release fills the
protocol role `crosspond/release` by implementing the `release-protocol` crate's trait `Release`
(crosspond README, "Protocol roles and carrying blobs").

## Publishing

`Publish { channel, what, note, source, tag }` makes a release the channel's newest of its
subject: `program:<name>`, `view:<name>`, `core` or `web`. A program or view release names code this
network holds as a `program` blob, and is written with the length it is held at, whatever length the
op gave; `params` says whether the publisher's own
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

The same release published again, by whoever, is published once: `Publish` answers the number it has.
One that carries the newest release's code with another note, params, source or tag is refused, naming who
published that code and when, since nothing tells a follower of a note alone.

A release is told to every following link, in the newest version of the protocol both ends speak or,
for a kind of release that version has no word for, in the oldest that has. A network that speaks no
version so new refuses it, and `Answers` keeps that reason; it is told the channel's newest of each
subject again when it follows again.

## Following

A plain `Send` from any account of another network reaches a protocol port too, so release takes
`Follow`, `Unfollow`, `Released` and `Origins` only through `crosspond/release` on the other end: crosspond
answers whether the program filling that role there sent a packet
(`Peer::speaks_for_its_network`). `Follow { link, channel, auto, ring }` sends `Follow { channel }` from release's
own account, whatever is known of what that network speaks: one with no program in the role refuses
it, and `Follows` says `Refused` with its reason. A release that arrives before the follow's answer
is taken: the channel's row is kept from the moment it is asked. Nothing asks another network which channels it publishes, so the one everybody
is meant to follow is `STABLE`, and `Followable` lists the links to networks known to take a follow:
open, carrying `crosspond/release`, and heard to speak a version of the protocol release speaks. It is
a list to choose from, and `Follow` itself goes over any open link. When the link closes,
`Follows` says `LinkClosed`, a fetch over it ends `Failed`, a subject takes its releases from the
next channel that sends one, even the release it had from the closed one, and `Unfollow` removes the
row without asking anyone.

Two people may follow, stop following and answer at once, and a press may arrive twice. `Follow` of a
channel followed already asks again and rings its newest account, and never turns off what was turned
on: `Settings` alone does. `Unfollow` of a channel no longer followed, `Go` of an arrival that has its
go and is under way or landed, and `Withdraw` of one withdrawn are done already and write nothing.

`auto` says who installs. A follow starts with it off: whoever could publish there could otherwise
put code on every network that follows it with nobody here looking.

- With `auto` off, a program or view release is fetched as it arrives and then waits for a person,
  who Sets the held code with their own right (or puts it to the vote they hold), not release's.
  Whatever page they use may Set all that wait at one press, as Update all in apps-view does.
  release holds no right over any name while
  no channel is `auto`, and never uses the one it has for an `auto` channel on what came by another.
- With `auto` on release Sets each itself, by the right the validators' vote gives its account
  (programs `LetUpdate`): to put new code under what runs already, at least `NOTICE` blocks ahead,
  and nothing else. release asks programs for it as its first channel is turned `auto`, and gives it
  back, and asks no more, as the last is turned off or no longer followed. The vote gives it only
  while release asks, so it goes after `Settings` in the same bulk, and one that passes after the
  channel was turned off or unfollowed gives nothing. Without it nothing goes in, so whoever turns a
  channel on hears of it: the refusal of who may not turn one on asks for the vote that does and says
  that a second follows, and as a vote turns one on while release is not yet let, release has valset ask
  whoever votes for the second (valset `Ask`, which valset takes back where that vote comes along). The
  two are never one request of approvals: each voter answers a vote of their own, while a request of
  several ops is closed by the first who answers it.
  The vote lets release in for the channels it turned on, so only the vote turns one on (`Follow` or `Settings`), also where an account holds
  release's name: that account could follow a network of its own by the right given for another. It
  may turn one off, change `ring` and unfollow. For the same reason programs leaves release's own code
  to the vote while release has the right. A channel set `auto` before the vote had to turn it on
  reads as off until it does. A release that waited when `auto` was turned on waits on: `auto` is about
  the ones that arrive after it.

Each arrived release is walked through one state machine:

```mermaid
stateDiagram-v2
    [*] --> Requesting: a program or view, or auto on
    [*] --> Announced: core or web, auto off
    Announced --> Requesting: Go
    Requesting --> Held: every blob received, and what the code it replaces is heard
    Requesting --> Failed: a fetch failed, or its bytes could not be kept
    Requesting --> Withdrawn: Withdraw
    Failed --> Requesting: Go
    Withdrawn --> Requesting: Go
    Held --> ReadyToSet: auto off and no go, a name release may not Set itself, params changed, a role to take on, or core or web
    Held --> Requesting: auto on, and nothing says yet what the code it now replaces is
    Held --> Review: it breaks the live code's interface, meets a callee's otherwise, may be older, or was undone here
    Held --> Scheduled: programs took release's Set
    Held --> SetRefused: it could not be judged, or programs refused it
    Held --> Superseded: a newer release came before it was judged
    Review --> SetRefused: it could not be judged again
    ReadyToSet --> Scheduled: a person Set it
    Requesting --> Held: Go, while only what it replaces is still to be heard
    ReadyToSet --> Held: Go, where release may Set the name itself
    Review --> Scheduled: Go
    Review --> Held: auto on or a go said, and its callee moved
    Scheduled --> Landed: its code runs
    Scheduled --> NotLanded: its Set ended without landing, as programs says why
    Scheduled --> ReadyToSet: a person took their own Set back before its block
    ReadyToSet --> Landed: the vote took the web app or the core up, as from every state not ended
    NotLanded --> Held: Go
    SetRefused --> Held: Go
    ReadyToSet --> Superseded: a newer release of its subject, as from every state not ended
```

- A release of a program or view this network does not run is answered `NotRunning` and kept
  nowhere: release never installs a program.
- A subject takes its releases from one followed channel, the first that sends one; another
  channel's release of it is answered `NotSource` until `Source` names that channel or the source
  channel is unfollowed.
- An app is one subject whatever a release calls it. The publisher and this network each rename their
  own, so release takes every name programs answers this network ran an app by (`Standing`) for the
  same app: whichever name a release came by, it is Set under the name that runs, replaces the
  arrival that came by another, and shares its source. So `Latest` holds one arrival of each app.
- Code that already runs, the web app the network serves already (valset's `Web`), the core it voted
  already (`Core` of the version in force), or a release
  whose code is already being fetched or applied from a channel still followed over an open link, is
  answered `AlreadyHave`. So is one older than the last heard of that app from its source, by their
  numbers on the channel, whether or not the newer was kept: a first follow is sent the newest release
  of each name, in the order of the names, so an app its publisher renamed can come newer first. A
  release of code that already runs still ends the arrival kept before it, which would otherwise go on
  waiting to put older code on.
- Only a channel's numbers say which of two codes is the newer. When a code was made does not, since
  an old commit built today is as new as any, and code that came with the founding or by hand carries
  no number. So as a release arrives release asks the network it came from which release of each of its
  channels the code it would replace is (`Origins` over the protocol), unless a release of the same
  channel brought that code or the answer is kept (`ORIGINS`), and the arrival stays `Requesting` until
  the bytes and the answer are both here (`OriginTold`). An `auto` channel's release nobody said go to
  is Set only over an older number of its own channel. Over a later one, one of another channel, code
  that network never released, or where it does not say, the release waits as `Review` with that
  reason, since older code may not read what newer code wrote, and a `Go` is a person's word that it is
  to go in. So does one whose code a person took back here, as programs' `Before` says (`undone`). A go
  never waits for the answer, and one said while only the answer is missing puts the release in. With
  `auto` off nothing is decided by it here: the page that Sets what waits reads the `Origins` query and
  says it. A core and a web app are the vote's and are not asked about. The network asked answers from
  the codes it published by channel (`ISSUED`), and refuses while its walk over what earlier builds
  published is under way, since no answer yet is not the same as never.
- Every program release release is to Set is judged first, with the program SDK's
  `program::schema::diff`, the comparisons the deploy schema check makes:
  - against the program's own code: release reads the `ducktape.schema` section of both, and a
    Breaking difference (`differences`: its code reads the other's old bytes otherwise) holds it. An
    answer that gained a kind earlier readers can't read (`Outgrown`) does not;
  - against each program it calls: its code's `ducktape.calls` section names each, by the role
    it fills or else by its name, with the interface it was built against (founding writes it from
    the crate's links). release finds a role's program in this network's role table, so a network
    that fills the role with another program judges against that one, and holds the release when,
    by `judge::meets`, it meets one that runs here otherwise: an op or
    query it sends that the callee reads otherwise, or may answer by a reply it does not read
    (the callee's `ducktape.answers` section says which replies answer which query), so a callee
    that only gained queries, each with a reply of its own, or that now says what an op returns,
    holds nothing. A callee that runs
    nowhere here, or a role nothing fills, holds the release only where
    its code needs it (`judge::stops`): its `ducktape.requires` section names the programs and the
    roles it cannot run without, so harness, which calls rank and does not need it, is Set on a
    network without rank. Code from before that section named roles names the program that filled one,
    so an unfilled role holds it too where one of the programs it names does not run here. Code that
    carries no `ducktape.requires` section is held for any callee absent,
    and code that carries no `ducktape.calls` section is held too, since what it calls is
    unknown. The deploy check's rulings are a reviewer's to apply, so release holds what they
    would pass.
  Both are judged against the code that will run at the height a Set sent now lands
  (`NOTICE` blocks ahead), which programs answers for the names asked with every Set already booked
  counted (`Standing`), and the release is Set over that code. So one of two releases of a
  subject close together lands over the other, and a Set someone else booked is never undone.
  Where a program it calls meets it only by such a booked Set, and not by the code that runs now,
  the release is Set to land after that one (programs `ScheduleAfter`): it lands in a later block,
  and not at all if that Set does not land. One that meets all that runs is Set after none, which tells
  programs that it was judged.
  A held release, or one whose interfaces could not be read, ends `Review { why, over }` (`over`
  the code it was judged against) and rings the ring account, so naming an agent as the ring
  account has an agent review it. Its account's `Go` is the review's answer: it Sets the release as
  it is over `over`, so code that moved since ends `SetRefused` rather than land unjudged. One held
  for a program it calls, whose own release had not arrived yet, is judged again (`Judge`) as a
  change to that program is scheduled, lands or ends, whoever made it, so an
  `auto` channel's releases install whatever order they arrive in, and a person's `Go` that met such a
  reason is carried out once the reason is gone, without another. A release that waits for a person
  is not judged here: whoever Sets it judges all they are about to Set together. A view,
  core or web release has no interface of its own and is not compared.
- That the bytes are here and what becomes of them are two facts, and crosspond tells the first
  once. As the last blob arrives release keeps them, moves the arrival to `Held` and books `Judge`
  with the scheduler for the next block, in a run and with fuel of its own: whatever refuses there,
  or spends all there is, undoes neither the bytes nor the op that brought them, and the scheduler
  tells release (`JudgeRefused`), which ends the arrival `SetRefused` with that reason. Every judging
  goes this way: a go over held bytes, each of a page of them (`GoLatest`), and one held for its
  callee. One a newer release replaced before its judging ends `Superseded` there. A go said to one
  that is `Held` is kept, and its judging reads it.
- release Sets a program release whose publisher kept params over the code that will run there with
  its params kept byte for byte (`ScheduleAfter`, `NOTICE` blocks ahead, expecting that code), and a
  view release as `SetView`, each only where it may Set that name itself: the release came by an `auto`
  channel and the vote let release update what runs, or the name's holder lists release (`Owner`: one
  of its `Accounts`, or a member of its `Group`), and the program does not send as other accounts,
  which stays the vote's alone (`programs_contract::may_set`). An arrival that is
  `Held` is not superseded as a newer one comes: its judging, or programs' answer to a Set in flight,
  ends it.
- What release does not Set ends `ReadyToSet`: every release with `auto` off that nobody said `Go`
  to, one whose publisher changed params, a name release may not Set, code that fills a role
  (`Stated::fills`) no program here fills, and every core and web release. A role is a power, and
  release's Set keeps the roles as they are, so a person installs that one, its role with it, whatever
  `auto` says; one another program fills stays with it and holds nothing up.
  Core takes the validators' vote on valset's `Motion::CoreUpdate` naming the arrival's platforms
  (valset README, Protocol decisions), and web the vote on `Motion::Web` naming its
  archive (valset README, The web app), whatever `auto` says: the page runs with the keys of whoever
  opens it. With `auto` off neither is fetched before a `Go`, since their bytes are large and a vote
  follows anyway.
- As a core's bytes are here release has valset ask whoever votes for it (valset `Ask`, with the release's
  note), so an operator approves a new core and starts nothing. release casts no vote and tells the ring
  account of the arrival all the same: where valset refuses the ask, as one too old to know it does or one
  with nobody to ask, that account is who brings it to a vote. A core that executes a version older than the
  network's is not asked for, since it could not follow the network.
- Which change waits, landed or ended belongs to programs, and which web app and core the network
  took up to valset, so release asks neither at a block of its own: it subscribes to both at the
  subscriptions role and hears each move (`Announced`), its own Set's as a person's. A change that
  brings a waiting arrival's code makes it `Scheduled`; one that lands makes it `Landed`, also while
  its bytes are still fetched; one that ended without landing makes it `NotLanded` with programs'
  reason, or `ReadyToSet` again where a person took their own Set back. A web app or a core the vote
  took up makes its arrival `Landed`. An arrival replaced while its change waited still hears that
  change's end (`LANDS` keeps which arrival each waiting change brings). So whoever Sets, takes back
  or votes on what came owes release nothing.
- release begins to hear in a run of its own (`Hear`), which its next op, or the next release it
  takes, books once for each program that fills the subscriptions, programs or validators role: it
  subscribes and reads where each newest arrival stands, a page a run, since it heard nothing of them
  before. What release installs does not rest on it: a refusal there holds up no op, the scheduler
  keeps it with its reason, and the next op books the run again. On a network where nothing fills the
  first role release installs all the same and hears no Set's end.
- `Settle` and `SetEnded` are what pages and an older release used before release heard by itself.
  Both still work: `Settle` reads an arrival's place anew, and programs sends `SetEnded` for a Set
  scheduled with `ScheduleTold`.
- `Go` of an arrival release already holds (`SetRefused`, `NotLanded`, `ReadyToSet`) judges and Sets
  the held bytes again; one it does not hold is fetched first. Where release may not Set the name
  itself, as on a channel by hand where the name's holder does not list it, the fetched release waits
  as `ReadyToSet`, and a `Go` is refused, whoever says it, naming whose Set it is and handing over the
  very op, ready for them to sign, or as a vote where the vote holds the name. One whose code takes on a
  role waits so too, and its `Go` is refused naming the role and the Apps page, which asks for the
  validators' vote that gives it. Code that programs refused because it needs a protocol version
  the validators had not voted (`ducktape.since`) is Set by a `Go` after that vote.
- release retries nothing. What the ring account must act on is told to it through the
  notifications role. Whether a release is installed is release's fact and whether somebody was told
  is that role's, so each report goes in a run of its own in the next block
  (`scheduler_contract::run_apart`), and one that is refused, or that spends all its fuel, undoes
  nothing here. The program and view releases of a
  channel that wait to be installed
  (`ReadyToSet`) are one notice, object `updates/<link>-<channel>`: it alerts as the first of them
  waits, says how many wait whenever it is read, and goes with the last, or with the follow. So a
  first follow, whose releases all come at once, tells once. Everything else is told of its own
  arrival, object `arrival/<n>`, since each asks for something else: `Announced`, `Failed`,
  `SetRefused`, `NotLanded`, `Review`, and the `ReadyToSet` of a core, of a web app and of a program
  whose publisher changed its params alert; `Scheduled` and `Landed` are present where the channel is
  `auto`, since otherwise whoever pressed knows. None rings: nobody is
  waiting on the other end. `Words { change }` words each for the role by where things stand now; it
  opens nothing, since release shows its arrivals nowhere itself. The report's detail is the same
  words, as an agent hears them.
- Each state is reported before release sends the message whose answer moves the arrival on (a
  `Request`, a `ScheduleAfter`), since that answer runs before anything release emits after the
  message, reports run in the order they were booked, and attribution refuses a revision no later
  than the last it took.
- Only crosspond knows whether a request has ended, so an arrival that ends while one is
  unanswered sends `Cancel` and takes a refusal for a request that ended already.

## How a call ends

`Go` and `GoLatest` answer as the Sets are scheduled, and end once every release they moved landed,
was refused, or was taken back or replaced. One a person must still Set (`ReadyToSet`, `Review`) is
not over: the Set that lands it ends it. Said again for one under way, they end as it does; a `Go` for
one that landed is over at once. `Follow` ends as the other network answers that it is
followed, or refuses, or as the follow is taken back.

## Who may call each op

- `Publish`: the validators' vote, or for a program or view the account holding its name
  (programs `Owner`); for core and web, the account holding release's own name.
- `Follow`, `Unfollow`, `Settings`, `Source`: the validators' vote or the holder of release's name;
  the vote alone where `Follow` or `Settings` turns a channel `auto`.
- `Go { arrival }` (fetch an announced, failed or withdrawn release, then Set it where release may Set
  its name itself, or Set one held for review, or one still to hear what it replaces, as it is),
  `Withdraw { arrival }`: the account its channel rings, or the vote or the holder of release's name.
- `GoLatest { after }` (update all): anyone; it says go only to the newest arrivals that wait for
  one (as `Go` takes, but never one in `Review`) and whose go the sender gives, a
  page of subjects at a time, and returns the subject to resume after.
- `Send`, `CatchUp`: anyone; release books each page itself, and a page past the last does nothing.
- `Announced`: the subscriptions role alone, with what programs or valset announced.
- `Judge { arrival }`: release alone, as an arrival's bytes are held or a program it was held for
  moves. `JudgeRefused`: the scheduler alone, as such a run is refused.
- `Hear { after }`: release alone, as another program fills the subscriptions, programs or validators
  role.
- `SetEnded` (deprecated): programs alone, once a Set scheduled with `ScheduleTold` ended.
- `Settle { arrival }` (deprecated): anyone, at any block; it only reads.
- `Answered`, `Taken`, `OriginTold`, `Carried`: crosspond alone, when a sent op is acked or a requested
  blob's fetch ends.
- `CarryOn`: anyone: the next page of what an upgrade began (`crates/sdk/moves`), the index of the codes
  published before by channel (`ISSUED`), which answers another network's `Origins`.

## Queries

`Published` and `Release` read what this network published, `Subscribers` the links following a
channel, `Answers` what each made of its releases, `Followable` the links a follow can go over,
`Follows` the channels followed here, `Sources` where each subject takes its releases
from, `Arrival` and `Arrivals` what arrived, `Latest { page, asker }` each subject's newest arrival (where the update
of each program, view, core or web app stands, which a page that shows updates reads) with whether
it waits for a go and
whether `asker` gives it: the account its channel rings, or one release's holder lists, `Notes { codes
}` the note of the release that
carried each code, published here or arrived and held, and `Origins { link, codes }` what the network
over a link says each code is. Every list is a page.
