# release

release carries finished apps between networks. A network puts a release in a channel, `stable` as a rule: the code of one
app, a line on what it changes, and the address its source stands at. Every network that follows the channel is told,
fetches the code once, holds it against what runs there, and puts it in or asks its people. What goes over is code that is
built already. The source stays with whoever made it, and what an app keeps on one network never leaves it.

A network follows nobody until its people say so. One that was founded from another's programs has the switch for it on its
tutorial "Turning on automatic updates". Its Turn on links with that network, follows it and lets its versions in, by one
vote of the founder's. Its Turn off only stops following. `followed` answers how one network's channel stands, and `follows` lists them all. Once it is on, most
new versions go in by themselves and nobody has to be asked anything.

## Turning updates on

Where `follows` says `auto` false, the people who vote here are asked to approve every batch. Tell them once that updates can
go in by themselves, with the request below already asked, so that one press is all it takes. Where approvals' `history` shows
that they said no to it, leave it at that. Either way, go through updates one by one only if somebody asks you to: release holds
each against what runs here before anybody is asked, and one that needs a person says why.

What a person means by "take updates by themselves" is one vote, whatever is still missing for it: a link to the network that
publishes, its channel followed with `auto`, and release's right to install. An agent reads what stands and has the
validators' people asked for the rest, once, with valset `propose`:

```json
{"propose": {"note": "<what it brings, in the person's own language>", "motion": {"together": [
  {"role": {"role": "crosspond", "with": [], "op": {"reach": {"network": "<its id>", "origin": "https://<its public node>"}}}},
  {"role": {"role": "crosspond", "with": [], "op": {"decide": {"network": "<its id>", "decision": {"take": {"role": "crosspond/release", "welcome": null}}}}}},
  {"role": {"role": "crosspond/release", "with": [], "op": {"follow_network": {"network": "<its id>", "channel": "stable", "auto": true, "ring": 0}}}},
  {"role": {"role": "programs", "with": [], "op": {"let_update": {"account": 0, "may": true}}}}
]}}}
```

- The order is the one above: release refuses to follow while its role is shut to that network, and programs refuses the
  right while release does not ask for it, which it does as it follows.
  `ring` is the account told of a release that needs a person, most often who asked; `account` is release's own (identity
  `who`, by its program).
- Which network: the one its founding offered (crosspond `offered`), by the name it has there. `origin` is the address of a public
  node of it: `reaching` answers it, or `introduction` on a network an earlier build founded. Both are null where nobody here
  has asked for that link yet. Then the switch on the tutorial "Turning on automatic updates" has it, so give a founder that page
  instead of asking for a vote. Without that page no program here knows the address, and the people of that network have to say
  it, as they say the id too of a network that was never offered.
- Leave out what stands: the first part where crosspond `to` names an open link to it, the second where its `role_from` has
  `crosspond/release` open to that network, the third where `follows` has the channel with `auto` on, or `wanted` does, the
  fourth where programs `may_update` of release's account says true.
- Nothing more is asked. Where the link does not come up, crosspond `unlinked` says why, and `seek`, which any account sends,
  tries once more after the cause is gone. Never have a person copy keys.
- Where it says that no node runs egress, a founder kept that off their computer, which is theirs to change: halo's request for
  everybody's work on a computer, with `http` for `ducktape-industries/egress` (halo's guide, `## Put a program to work on a
  computer`). Once it ran, send `seek`. What a founding wanted stands meanwhile, so nothing else is asked.
- Where no program fills the role `crosspond/release`, a person adds Releases in Software first (updates' guide,
  `## Add an app`).

Before they say yes, a person should know what they give: from then on whoever publishes on that network changes the
apps here with nobody looking first, and what waits for their vote as they say it goes in as well. What still waits
for them is the part that can go wrong or gives somebody a power. That is the nodes' own core and the web app, a
version that would misread what the app has kept, one that changes the app's settings or fills a role nobody fills
yet, an app that is new here because a new version leaves its work to it, and one that may be older than what runs.
Code put up here by hand, or by an older founding, counts as that last kind the first time, so bring the network's
apps up to date first. Where one of these and another app each need the other's new version, both go into that vote.
So do all apps that need each other while the network's rules are older than version 22.

With `auto` false in the same request each batch is asked for in one vote as it comes, and what may be older than what runs in a
second vote, which says so. `ring` is told once of each other version that a person has to choose. Off again: `settings_edit` with `auto`
false over the link in `follows`, or `unfollow_network` to take nothing more at all, each by release's holder or the vote.

## When an update has not come

Read in this order, and stop at the first that explains it:

1. `follows`: is anybody followed, and does it say following? Not in it but in `wanted`, the link is what is missing, and
   crosspond's `unlinked` says why.
2. `latest`: did a release of this app arrive, and where does it stand? None did where the other network has not published one,
   or where the app runs here under another name.
3. `coming`: what waits for a vote, whether the publisher said that all of it is sent, and why the validators could not be asked.
   Who has still to answer is in valset's `votes` of those that are open.

| `latest` says | what it means | what to do |
|---|---|---|
| `announced` | a version of the nodes' core or the web app, with `auto` off | a `go` fetches it, and then the validators' people are asked |
| `requesting`, `held` | its code is on its way or being judged | it moves by itself, unless crosspond's `link` says in `refused` why nothing gets through: that names whose word is missing (crosspond, `## When nothing arrives`) |
| `scheduled`, `landed` | it goes in, or runs | nothing, or look at what else is wrong (programs, `## See what runs, and what changed`) |
| `ready_to_set` | it waits for the validators' people, or for newer rules or another app's new version | see `coming`. What its `asked` holds waits for whoever valset `votes` names, so remind them. The rest is asked for by itself once what it waits for is here |
| `review` | it was held back, and `why` says for what | a version of the nodes' core: nothing, it may be older than the one that runs. Else tell the person what `why` means for them. Needing newer rules, or an app that has not come yet, goes away by itself. For the rest a `go` puts it in as it is. Where only a vote may, as with `auto` off, the `go` is refused and hands you that vote, ready to be asked for |
| `failed`, `withdrawn` | its code never got here | `go` fetches it again, once the other network answers |
| `set_refused`, `not_landed` | programs or the kernel refused it, and `why` says what for | mend that, then `go` |
| `superseded` | a newer one took its place | look at that one |

`go` is for the account the channel rings, or release's holder or the vote. Where that is a person, say in plain words what the
version brings and what could go wrong, and ask them for the `go` in one request of approvals. One who has a guard (identity's
`AddGuard`) signs a `go` with it, and withdraws one with any key. No `go` puts in a version of
the nodes' core that is in review: Software offers the newest one your network's own node knows of. **Never say `go` to one in
review to be done with it:** it was held because the app here may not be able to read its own rows afterwards, and the code before it cannot
bring those back.

An app this network changed for itself gets no more versions by itself, since the publisher never released the code they would
replace. With `auto` on they wait in review, and with it off they are asked for in a vote apart from the rest. A `go` or a yes takes
the change made here out again. Bring that change into the new version instead
(programs, `## Change an app that runs here`).

## Share an app with other networks

Whoever holds an app's name shares it. A network that follows your channel gets each new version of it, as long as **it runs the app
already**, under the same name: elsewhere release adds nothing, and answers `not_running`. So the first time, hand them the file:
attach it to a message in the room you share with them, which copies it to their network, and they put it up themselves (programs,
`## Put up code you were handed`). Where nobody kept the file, a compute run writes it out from the code that runs here: name that code's
id as a `blob` among the run's `inputs` and have it copied to `$OUT`, which compute keeps in files (compute, `## Ask for a run`).

An app you split off from one they run needs no file: its first version comes to them with the new version of that one, in the same vote,
as long as that one's code names it (`SPLIT_OFF`, programs `### The next version`). Publish both, in either order.

1. **Have it run here first, and use it.** Others get no chance to try it before their people see it. Then read `subscribers`
   for who will be told. A network can follow you once you are linked and the link carries `crosspond/release`.
   Shut that role to one (crosspond, `## Say who can connect`) and it is told nothing and handed no app from then on. It still
   stands in `subscribers`, and as you open the role again it gets what your channel carries by then.
2. **Hold the new code against the one they run** with `schema-diff` (programs, `### The next version`). What only grew goes in there
   by itself. What reads old rows otherwise, changes `params` or takes on an office (programs, `Filled`) stops at every one of
   them and waits for a person. A seat it takes on goes into the vote their network asks for by itself.
3. **Publish**, with a note a stranger understands. "You can take back an order you entered by mistake" tells them whether they want it,
   and "refactored take()" tells them nothing. Say in it what people or agents there can no longer do, and whether the version before
   could still read what this one writes, since that decides if they can take it back. The note stands as you send it: the same code with
   other words is refused. Name the commit in `source`: it is what they check when something is wrong, and a core without it is
   refused, since they tell by it whether they run that one or a newer one. An app that calls
   another's new op goes out after that other one. A person whose account has a guard (identity, `## Let nobody approve or
   vote without my face`) publishes by it alone, since nothing takes a release back.
4. **Say `bundle`** when all of it is out, one app too. It names what the whole brings, and until it is said the networks that vote on
   updates ask nobody.
5. **Read `answers`** for what each made of it.

A release is not taken back: fix what is wrong in a new version and publish that.

## Hold a file against its checksum

Somebody got an app's file in a mail or from a site and asks whether it is the real one. `compare` answers that, given the
file's code id and the checksum text, which the publishing network's `checksums` answers for each code it released:

```
(printf 'program %s\0' "$(stat -c %s tally-2.wasm)"; cat tally-2.wasm) | sha256sum
```

prints the code id. The text has to come from the publisher's own network, for it carries no signature: one that came along with
the file proves nothing.

What people see of all this is on the Software page, which updates' guide links to.

## Links

- `duck://example-0a1b2c3d/valset/settings` opens **About this workspace**, where **Updates from** shows whose new versions this
  network takes and whether they install by themselves, each with the button that asks for the vote that changes it. Send
  it to a person who wants to look or change that themselves.
- `duck://example-0a1b2c3d/@ducktape-industries/release/from/<id>/https/harbor.example` is the switch for one network's updates
  alone: whether they come, what that means, and the one press that fits. `<id>` is that network's id in 64 hex digits, and the
  rest the public node of it that is asked for the link. Alone on a line of a page it stands there as that card. A network
  that neither this one's founding offered nor an open link names has no switch. `link_actions` of this link answers the whole
  op a press sends, as the account you name, with the vote ready made: what `## Turning updates on` puts together by hand.

# Inside release

A network publishes prebuilt program, view, core and web app releases in named channels. A network
that follows a channel fetches each release, and once its publisher said that what it sent goes
together it asks its validators for one vote for all of it, or installs each release by itself where
that vote let it. Only metadata travels as release's ops; the bytes a release names cross a link once,
when the following network asks for them, by crosspond's `Offer` and `Request`. release fills the
protocol role `crosspond/release` by implementing the `release-protocol` crate's trait `Release`
(crosspond's guide).

## Publishing

`Publish { channel, what, note, source, tag }` makes a release the channel's newest of its
subject: `program:<name>`, `view:<name>`, `core` or `web`. A program or view release names code this
network holds as a `program` blob, and is written with the length it is held at, whatever length the
op gave; `params` says `changed` where a follower has to set other params
with this code, which it does by hand and is asked for in no vote, else `kept`, whatever the publisher
set for its own. A core release names each platform's node and halo
binaries, and a web release the archive of the web app a network's nodes serve, a blob of kind
`web`: one of another kind is refused here, since no network's vote would take it. release holds each blob it publishes until a newer release of the same subject replaces
it, and offers it to each following link for as long as it holds it.

A channel carries the newest release of each subject and, last of all, the word that it goes together
(`Bundle`, below). Each has its place in the order it was published (`CARRIES`): a release that replaces
another leaves that one's place and takes the last. For each following link release keeps how far it was
told (`TOLD_TO`) and tells it what comes after that, a page (`crosspond_trait::MAX_PAGE` packets) at a
time, the next one only once the last is answered. So a network that never answers again, as one founded to
try something and then left, costs its publisher that one page however much is published afterwards, and
one that comes back is told what the channel carries by then and nothing that was replaced meanwhile.
Telling a release offers its bytes, takes back the offers of those of its subject the link was told
before, and sends the release for release's own account.

`Publish` tells the links that have no page to answer, those told least first (`IDLE_FOLLOWERS`): a page
of packets a run, and `Send { channel, n }` is the run after it, booked through the scheduler while any
of them is left. It reads nothing of the links that still have a page to answer. Those are told as they
answer: the last answer of a page books `CatchUp { channel, link }`, in a run of its own, since
crosspond brings an answer once and nothing that is refused later may lose it. A link that begins to
follow, or asks again, is told from the first place the same way. release asks crosspond of each link it
is to tell whether it is open, and whether the network there may still use `crosspond/release` here
(`crosspond_trait::opened_by`): release keeps no answer to either, so a link that closed or a role that
was shut counts from that block on. One that closed loses its own subscription, as release also hears it
did (`CLOSED_KIND`). A network the role is shut to keeps its subscription and loses its place
(`TOLD_TO`), so it is told nothing and no later `Publish` reads it. release hears the role open again
(`LET_KIND`, which it listens for from its first follower on) and then tells it from the first place,
what it had been told before too, since crosspond handed over none of those bytes meanwhile. A page it
had not answered as the role was shut stays the only one under way until it does. The first thing a
network that comes back hears is the page it had not answered, of releases whose bytes may be gone here;
what the next page tells takes their place.

What a follower made of a release comes back as the answer to its packet (`Taken`, crosspond's
alone), and `Answers { channel }` keeps each follower's last answer of each subject: taken in
hand, already running, taken from another channel, not run there, or why it was refused.

The same release published again, by whoever, is published once: `Publish` answers the number it has.
One that carries the newest release's code with another note, params, source or tag is refused, naming who
published that code and when, since nothing tells a follower of a note alone.

`Bundle { channel, note }` is what a publisher says after its last `Publish`: that what the channel
carries now goes together, with `note`, what the releases since the last such word bring in plain
words. Programs are published one by one, so without it a follower would ask its validators again for
each one that comes; until it hears the word it asks for nothing. Whoever published the channel's
newest release says it, so an account that may publish one program ends its own publishing.
The word (`Bundled`) names no release: it is about every one that came before it, and crosspond hands over
what one network sends another in the order it was sent. So it has the last place of what the channel
carries: every link is told it after every release it is about, the ones that are behind too, and a newer
release takes it back from whoever was not told it yet, since the word on that one is still to come. One
said again with another note takes the place of the last. `SendBundle` books its runs as `Send` does a
release's, and `BundleTaken` is its answer, which `Answers` does not keep.

A release is told to every following link, in the newest version of the protocol both ends speak or,
for a kind of release that version has no word for, in the oldest that has. A network that speaks no
version so new refuses it, and `Answers` keeps that reason; it is told the channel's newest of each
subject again when it follows again.

## The checksum of a release

`Publish` issues a checksum with the release, and it reads like this (`Checksums { codes }`):

```
checksum 8d1f…
file 4be0…
network example-0a1b2c3d
validator 75bf…
source duck://example-0a1b2c3d/@example/forge/apps/commit/4f1c…
```

The checksum is the sha256 of the lines under it, so whoever has the text works it out with
`tail -n +2 | sha256sum`. They name what the release is: a `file` for each blob it carries, the
network that issued it by its name and the first eight digits of its id, as its `duck://` links do,
a `validator` for each key that validated there as it was published, in order, and the `source` the
publisher named. Name, validators and source are public, so the files are what ties the checksum to
these bytes. A `file` is the blob's id, which is not the plain sha256 of the file: it is the sha256
of `<kind> <length>`, a zero byte and the bytes, with kind `program` for a program or a view:

```
(printf 'program %s\0' "$(stat -c %s app.wasm)"; cat app.wasm) | sha256sum
```

release tells a release with its checksum and those validators (`ReleasedWithChecksum`). The
network that follows works the checksum out again from the release that arrived and the name and id
its own link has for that network, and refuses the packet where the two differ: nothing is
fetched, the release that waits there stays, and `Answers` at the publisher says why. The
validators come with the packet because the link knows the set it trusts now and not the one of a
release published before it changed, and the packet itself is one the link's validators finalized.
What it fetches later is held under the id the checksum names, so other bytes never pass for them.

`Checksums` answers by code. A code this network published reads as this network issued it, since
this is where everyone else reads that checksum. Any other keeps the checksum it first came here
with, so a network that releases the same code again does not take it over.

Some releases have none: one published before this network issued any, one of a network whose
crosspond knows no name for it (`Genesis`), and one that comes from a release too old to send it.
Each is taken as before. A network is told a checksum only where its release is known to read one
(`protocol::can_say`), and `Released` otherwise: an older release would refuse the packet, and
the release with it.

A checksum is worth what the place it was read is worth. A file that came any other way is
compared with one copied from the network that published it (`Compare { code, checksum }`): it says
whose the file is, and never who wrote the checksum, so one that came along with the file proves
nothing. It carries no signature.

## Following

What another network's release says is taken only from the program filling `crosspond/release` there,
never from an account of that network by itself, as for every protocol (`crates/sdk/protocol`). `Follow { link, channel, auto, ring }` sends `Follow { channel }` from release's
own account, whatever is known of what that network speaks: one with no program in the role refuses
it, and `Follows` says `Refused` with its reason. A release that arrives before the follow's answer
is taken: the channel's row is kept from the moment it is asked. Nothing asks another network which channels it publishes, so the one everybody
is meant to follow is `STABLE`, and `Followable` lists the links to networks known to take a follow:
open, carrying `crosspond/release`, and heard to speak a version of the protocol release speaks. It is
a list to choose from, and `Follow` itself goes over any open link this network opened the role to. Over another it is
refused before release asks who sent it (`needs_role_open` of the crosspond trait), as the other network would
agree to be followed while crosspond here turned each of its releases away, and so it is over a link that
network has yet to confirm. A wish (below) is followed as its link
is announced, whatever the role is then, since a link made by hand is given its roles after. When the link closes,
`Follows` says `LinkClosed`, a fetch over it ends `Failed`, a subject takes its releases from the
next channel that sends one, even the release it had from the closed one, and `Unfollow` removes the
row without asking anyone.

`FollowNetwork { network, channel, auto, ring }` names the network by its id, for whoever is to follow
one that is not linked yet, as a new network is. Over an open link whose other end is known it is `Follow`,
and where that network is linked more than once, over the link its channel is followed over already.
Else the wish is kept (`WANTED`, read with `Wanted`) and release subscribes to what crosspond announces:
as such a link is known (`Linked`) it follows over it, with `auto` and `ring` as they were said, and the
wish is gone. So it is as `crosspond/release` is shut to that network, by itself or with everything that network
may do here (crosspond's `Decide`, `StopTaking` or `Part`): a link opened later for a shared channel alone
starts no updates. The vote that turns a channel `auto` says so in the wish, so nobody is asked again, and a
wish for an `auto` channel counts as one: release asks programs for its right as it is kept, and gives it
back where `UnfollowNetwork` drops the last. Who opens the link is crosspond's (`Reach`), and so is why
there is none yet (`Unlinked`). `Followed { network, channel }` answers how that stands under the same two
names, so a reader needs no link's number: as `Follows` has it where a link carries it, `state` null while
the wish waits for one, null once nothing follows. It is null too while the role is shut here to a network
still followed over an open link: nothing of it comes in, and `Follows` keeps the row for when the role opens
again. `UnfollowNetwork` ends the wish and every follow of the channel, over open
links to that network and closed ones.

Two people may follow, stop following and answer at once, and a press may arrive twice. `Follow` of a
channel followed already asks again and rings its newest account, and never turns off what was turned
on: `Settings` and `SettingsEdit` alone do, the first naming both `auto` and `ring`, the second changing
one and leaving the other as it stands. `Unfollow` of a channel no longer followed, `Go` of an arrival that has its
go and is under way or landed, and `Withdraw` of one withdrawn are done already and write nothing.

`auto` says who installs. With it on, whoever can publish there puts code here with nobody looking, so
the validators' vote alone turns it on, as a founding's votes do, and the vote or release's holder turns
it off.

- With `auto` off every release is fetched as it arrives and then waits for the validators' vote,
  which release has valset ask for ("One vote for all that came"). release holds no right over any
  name while no channel is `auto`, and never uses the one it has for an `auto` channel on what came by
  another.
- With `auto` on release Sets each itself, by the right the validators' vote gives its account
  (programs `LetUpdate`): to put new code under what runs already, at least `NOTICE` blocks ahead,
  and nothing else. It sends halo nothing, so on computers the new code does what its program was let do
  there before: a power it states and does not have is given by the vote, after the yes of each computer's
  owner where the program runs, and by no update. release asks programs
  for its right as its first channel is turned `auto`, and gives it back, and asks no more, as the last is turned off or no longer followed. The vote gives it only
  while release asks, so it goes after the op that turns the channel on in the same bulk, and one that passes after the
  channel was turned off or unfollowed gives nothing. Without it nothing goes in, so whoever turns a
  channel on hears of it: the refusal of who may not turn one on asks for the vote that does and says
  that a second follows, and the block after a vote turned one on, release has valset ask whoever votes for
  the second (`AskToBeLet`, by valset `Propose`), unless release is let by then: where both stood in one vote,
  nobody is rung for what it decided. The two are never one request of approvals: each voter answers a vote
  of their own, while a request of several ops is closed by the first who answers it.
  The vote lets release in for the channels it turned on, so only the vote turns one on (`Follow`, `FollowNetwork`, `Settings` or `SettingsEdit`), also where an account holds
  release's name: that account could follow a network of its own by the right given for another. It
  may turn one off, change `ring` and unfollow. For the same reason programs leaves release's own code
  to the vote while release has the right. A channel set `auto` before the vote had to turn it on
  reads as off until it does. What waits for the vote as `auto` is turned on is judged once more in the next
  block, as if it came then (`judge_what_waited`): whoever turned it on said yes to what this network
  publishes, and would otherwise be asked for the batch that had them do it. So the right given in the same
  bulk holds for it too. What may be older than what runs stays with the vote it was asked for in, and what
  needs the vote goes back to it with nobody asked again. Where the right comes later, in a vote of its own,
  what waited is with the vote by then and is judged again as programs announces that right
  (`LET_UPDATE_KIND`), and so it is as new code of release's own lands (`judge_what_each_waited_for`). One
  that release held for review itself is judged for the vote as `auto` is turned off, and stays with what
  waits as the channel is unfollowed, for whoever follows it anew by hand.

Each arrived release is walked through one state machine:

```mermaid
stateDiagram-v2
    [*] --> Requesting: its bytes are asked for
    Requesting --> Held: every blob received, and what the code it replaces is heard
    Requesting --> Failed: a fetch failed, or its bytes could not be kept
    Requesting --> Withdrawn: Withdraw
    Failed --> Requesting: Go
    Withdrawn --> Requesting: Go
    Held --> ReadyToSet: auto off, a name release may not Set itself, an app new here, params changed, a role to take on, or core or web
    ReadyToSet --> Requesting: it is judged for the vote, and nothing says yet what the code it now replaces is
    Held --> Requesting: auto on, and nothing says yet what the code it now replaces is
    Held --> Review: release would Set it itself, and it breaks the live code's interface, may be older, was undone here, meets a callee's interface otherwise or needs newer rules
    ReadyToSet --> Review: it is judged for the vote, and only a person can choose it
    Held --> Scheduled: programs took release's Set
    Held --> SetRefused: it could not be judged, or programs refused it
    Held --> Superseded: a newer release came before it was judged
    Review --> SetRefused: it could not be judged again
    ReadyToSet --> Scheduled: the vote passed, or a person Set it
    Requesting --> Held: Go, while only what it replaces is still to be heard
    ReadyToSet --> Held: Go, where release may Set the name itself, or auto is on and it may from now on
    Review --> Scheduled: Go, unless it needs newer rules or is a core
    Review --> Held: auto on or a go said, and its callee moved or newer rules began
    Review --> ReadyToSet: it is judged for the vote, and nothing holds it back
    Scheduled --> Landed: its code runs
    Scheduled --> NotLanded: its Set ended without landing, as programs says why
    Scheduled --> ReadyToSet: a person took their own Set back before its block
    ReadyToSet --> Landed: the vote took the web app or the core up, as from every state not ended
    NotLanded --> Held: Go
    SetRefused --> Held: Go
    ReadyToSet --> Superseded: a newer release of its subject, as from every state not ended
```

- A release of a program or view this network does not run is answered `NotRunning` and not fetched.
  release adds a program only with an update of the one it was split off from, which is what it keeps
  the release of a program for ("An app that was split off").
- A subject takes its releases from one followed channel, the first that sends one; another
  channel's release of it is answered `NotSource` until `Source` names that channel or the source
  channel is unfollowed.
- An app is one subject whatever a release calls it. The publisher and this network each rename their
  own, so release takes every name programs answers this network ran an app by (`Names`) for the
  same app: whichever name a release came by, it is Set under the name that runs, replaces the
  arrival that came by another, and shares its source. So `Latest` holds one arrival of each app.
- Code that already runs, the web app the network serves already and the core it voted
  already (valset's `Settings`) or that every validator runs ("A newer core"), or a release
  whose code is already being fetched or applied from a channel still followed over an open link, is
  answered `AlreadyHave`. So is one older than the last heard of that app from its source, by their
  numbers on the channel, whether or not the newer was kept: a link that asks again is told from the
  first place, where an app its publisher renamed still has the last release by its old name, and an
  earlier build of the publisher's release tells in the order of the names, not of their numbers. A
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
  to go in. So does one whose code a person took back here, as programs' `Names` says (`before`, `undone`). A go
  never waits for the answer, and one said while only the answer is missing puts the release in. What
  only the vote may Set, as with `auto` off, is asked about as it is to be put in the vote: one that may be
  older is asked for in a vote of its own, and one that was taken back waits as `Review` ("One vote for all
  that came"). What a core replaces is what the validators run ("A newer core"). A web app says itself what it
  replaces, and is not asked about. The network asked answers from
  the codes it published by channel (`ISSUED`), and refuses while its walk over what earlier builds
  published is under way, since no answer yet is not the same as never.
- Every program release release is to Set or to ask the vote for is judged first, with the program SDK's
  `program::schema::diff`, the comparisons the deploy schema check makes:
  - against the program's own code: release reads the `ducktape.schema` section of both, and a
    Breaking difference (`differences`: its code reads the other's old bytes otherwise) holds it. An
    answer that gained a kind earlier readers can't read (`Outgrown`) does not;
  - against each program it calls: its code's `ducktape.calls` section names each, by the role
    it fills or else by its name, with the interface it was built against (founding writes it from
    the crate's links); and against each program its view asks, or a view released on its own, which its
    `ducktape.asks` section names the same way by the part of the interface that is asked (`program::asks`;
    code from before views said it names none). One a view asks that runs nowhere here holds nothing.
    release finds a role's program in this network's role table, so a network
    that fills the role with another program judges against that one, and holds the release when,
    by `judge::meets`, it meets one that runs here otherwise: an op or
    query it sends that the callee reads otherwise, or may answer by a reply it does not read
    (the callee's `ducktape.answers` section says which replies answer which query), so a callee
    that only gained queries, each with a reply of its own, or that now says what an op returns,
    holds nothing. A callee that runs
    nowhere here, or a role nothing fills, holds the release only where
    its code needs it (`judge::Call::stops`): its `ducktape.requires` section names the programs and the
    roles it cannot run without. A missing optional program does not stop the update.
    Code from before that section named roles names the program that filled one,
    so an unfilled role holds it too where one of the programs it names does not run here. Code that
    carries no `ducktape.requires` section is held for any callee absent,
    and code that carries no `ducktape.calls` section is held too, since what it calls is
    unknown. The deploy check's rulings are a reviewer's to apply, so release holds what they
    would pass.
  Both are judged against the code that will run at the height a Set sent now lands
  (`NOTICE` blocks ahead), which programs answers for the names asked with every Set already booked
  counted (`Names`), and the release is Set over that code. So one of two releases of a
  subject close together lands over the other, and a Set someone else booked is never undone.
  Where a program it calls meets it only by such a booked Set, and not by the code that runs now,
  the release is Set to land after that one (programs `Schedule`): it lands in a later block,
  and not at all if that Set does not land. One that meets all that runs is Set after none, which tells
  programs that it was judged. None is Set after itself: what new code calls of its own program, it answers
  itself.
  Releases of an `auto` channel that need each other each find the other's old code, so by themselves
  both would be held, each until the other moved. So a release held only for programs it calls is judged
  once more beside the releases that wait here for those, held or for the vote
  (`composing::fit_only_together`), and where all of them fit then, release Sets them in one go, each after the
  others it needs, and programs lands them as one. programs takes these Sets one after another and refuses
  one that asks a role by a trait which nobody there implements yet, so whoever fills the role is Set before
  who asks there (`composing::in_turn`). programs refusing one of these Sets refuses that whole judging: none
  is Set without the rest.
  release cannot do that where only the vote may Set one of them (the program that fills the `crosspond` role,
  or code that takes a seat), where two of them ask each other by traits that both only now implement, nor
  where programs lands no changes as one (`as_one` of its `Changes`), as under older rules. None of those that
  need each other (`programs_role::needing_each_other`) can go
  first, so there all of them wait for the vote (`go_by_the_vote`), with what they need, and are asked for with
  the rest that waits for it. A release that needs such a set, or something else only the vote may Set, and
  that nothing there needs is no part of that: it stays held, and goes in by itself once what it needs is
  scheduled. The two may come in either order, so as one comes to wait for the vote, what is held here for it
  is judged again. A vote is asked for what one channel brings, so where two channels brought releases that
  only a vote could bring together, they stay held and the one judged last says so (`WayIn::NoOneVote`), which
  alerts the ring account, for a person to say `Go` to each.
  A held release, or one whose interfaces could not be read, ends `Review { why, over }` (`over`
  the code it was judged against). One that will not go in by itself alerts the ring account, so
  naming an agent as the ring account has an agent review it. Its account's `Go` is the review's
  answer: it Sets the release as it is over `over`, so code that moved since ends `SetRefused` rather
  than land unjudged. One held
  for a program it calls, whose own release had not arrived yet, is judged again (`Judge`) as a
  change to that program is scheduled, lands or ends, whoever made it, and one held for a role nobody
  fills as the program that came to fill it lands, so an
  `auto` channel's releases install whatever order they arrive in, and a person's `Go` that met such a
  reason is carried out once the reason is gone, without another. One whose code needs newer rules than
  are in force (`ducktape.since`) is held in the same way under the program that fills the validators
  role, and judged again as that one announces that newer rules began: until then programs would refuse
  its Set, so a `Go` is refused with that reason and leaves it held ("Newer rules"). Both are for what
  release Sets itself. Where only the vote may Set the name, on an `auto` channel too, a release is
  `ReadyToSet` whatever it meets: releases that wait for the vote are judged together as the validators are
  asked. What doesn't fit yet is left out and asked for later, and what only a person can choose becomes
  `Review` there (below). One in `Review` that release held to Set itself and may not Set any more stays so
  and is judged with those (`coming::join_what_waits`), so nobody is told of the same reason twice.
  A view, core or web release has no interface of its own and is not compared.
- That the bytes are here and what becomes of them are two facts, and crosspond tells the first
  once. As the last blob arrives release keeps them, moves the arrival to `Held` and books `Judge`
  with the scheduler for the next block, in a run and with fuel of its own: whatever refuses there,
  or spends all there is, undoes neither the bytes nor the op that brought them, and the scheduler
  tells release (`JudgeRefused`), which ends the arrival `SetRefused` with that reason. Every judging
  goes this way: a go over held bytes, each of a page of them (`GoLatest`), and one held for its
  callee. That run has what the network lets every run spend, and what waits may be of any number. So what
  a code says of itself and how two of them meet is found once and kept (`SAYS`, `BREAKS`, `MEETS`), a run
  finds only as much of it as half of its fuel buys (valset's `Settings`), and a judging that asks more
  does nothing but keep what it found and book itself for the next block, until all of it is known
  (`codes::judged`). The last of these runs judges by what is known alone. It is one run, whose reads
  grow with the programs that wait and with whom they call. What is kept of a
  code goes as it neither runs nor waits any more, and all of it as new code of release's own lands, which
  may read codes otherwise. One a newer release
  replaced before its judging ends `Superseded` there. A go said to one that is `Held` is kept, and its
  judging reads it.
- release Sets a program release that says `kept` of its params over the code that will run there with
  its params kept byte for byte (`Schedule`, `NOTICE` blocks ahead, expecting that code), and a
  view release as `SetView`, each only where it may Set that name itself: the release came by an `auto`
  channel, the vote let release update what runs, and the program does not send as other accounts,
  which stays the vote's alone (`programs_role::may_set`). An arrival that is
  `Held` is not superseded as a newer one comes: its judging, or programs' answer to a Set in flight,
  ends it.
- What release does not Set ends `ReadyToSet` and waits for the validators: every release with `auto`
  off, one that says `changed` of its params, a name release may not Set, an app new here, code that fills a role
  (`Stated::fills`) no program here fills, and every core and web release, whatever `auto` says: the
  page runs with the keys of whoever opens it. A role is the network's to
  give, and release's own Set keeps the roles as they are, so the vote gives that one with the code; one
  another program fills stays with it and holds nothing up.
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
  itself, as on every channel by hand, the fetched release waits as `ReadyToSet` for the vote, or as
  `Review` for a person, and a `Go` is refused, whoever says it, naming whose Set it is and handing over the
  very op, ready for them to sign, or as a vote where the vote holds the name. One whose code takes on a role waits so too, and its
  `Go` is refused naming the role and the Software page, which asks for the validators' vote that gives
  it.
- release retries nothing. What the ring account must act on is told to it through the
  notifications role. Whether a release is installed is release's fact and whether somebody was told
  is that role's, so each report goes in a run of its own in the next block
  (`scheduler_role::run_apart`), and one that is refused, or that spends all its fuel, undoes
  nothing here. A release that waits for the vote is told by the request the validators' program sends
  each of them, never here. Everything else is told of its own arrival, object `arrival/<n>`, since each
  asks for something else: `Failed`, `SetRefused`, `NotLanded`, `Review`, and the `ReadyToSet` of a
  program whose release says `changed` of its params, which no request holds, alert; `Scheduled` and `Landed` are
  present where the channel is `auto`, since otherwise whoever voted knows. None rings: nobody is
  waiting on the other end. A core's `Review` tells nobody ("A newer core"). Any other tells nobody where each
  of its reasons ends with an update: newer rules, a program it calls that runs an older version, or a newer version of its own
  (`judge::Unmet::ends_with_an_update`). A release may wait for more than that: a program that runs
  nowhere here, a role nobody fills, or a program whose version here is not of the line it was made for.
  On an `auto` channel nobody is told of it while the channel may bring more, nor while another release
  here that has yet to go in brings what it lacks (`rules::may_yet_go_in`): what keeps that other one out
  is told of it, or people are asked for it. Where that ask was refused, nobody is, and this one
  alerts. Once all a channel sent is judged, what lacks something no release here brings is judged
  again (`coming::settles`) and alerts: a person has to add that program, or this network changed it for
  itself, so that no update of it is due. What only a person can choose, such as a release that breaks
  the interface running here, alerts at once.
- The role tells a relation as it begins and never again while it stands. So before each state that is
  told, release reports the arrival as concerning nobody. That ends whatever notice stands, and is no
  change where none does.
- `Notifier::words` words each for the role by where things stand now. Release shows its arrivals
  nowhere itself, so a notice is filed under the app it is about and opens that; one of the core or the
  web app opens nothing. The report's detail is the same words, as an agent hears them.
- Each state is reported before release sends the message whose answer moves the arrival on (a
  `Request`, a `Schedule`), since that answer runs before anything release emits after the
  message, and reports run in the order they were booked, so the last one told is where the
  arrival stands.
- Only crosspond knows whether a request has ended, so an arrival that ends while one is
  unanswered sends `Cancel` and takes a refusal for a request that ended already.

### One vote for all that came

A person who runs a network approves an update once. So release keeps, for each channel it follows, what
the channel brings next (`COMING`, read with `Coming`), and asks for one vote once all of it is here:

```mermaid
stateDiagram-v2
    [*] --> Gathering: a release arrives
    Gathering --> Gathering: another arrives, or one is fetched and judged
    Gathering --> Asked: the publisher's word is here and nothing is on its way
    Asked --> Gathering: a newer release arrives
    Asked --> Asked: a program one was left out for moves, newer rules begin or new code of release lands, and it fits now
    Asked --> Asked: the code one was to replace is gone, and another runs in its place, or another core was chosen
    Asked --> Gathering: valset refuses to ask
    Asked --> Held: only a person can choose one of them, and the ring account is told
    Held --> Asked: what held it back is gone
    Gathering --> Asked: the program in valset's role changes after it refused
```

- `on_the_way` holds the arrivals still fetched or judged, and `waiting` those that are `ReadyToSet` for
  the vote or were held back from it (`Review`). `says` is the publisher's word, null until it is heard and
  again as a newer release arrives. A publisher that speaks no version of the protocol with that word counts as having said it, so what it
  sends is asked for as it comes.
- The asking is a run of release's own, booked for the next block (`AskForVotes`) and again for each
  after it until it knows how all that waits meets, so whatever refuses there undoes no arrival.
  `NotAsked`, and valset's own refusal, are kept as `refused`, which `Coming` answers until a vote is
  asked for or a newer release arrives. What valset refused is asked for again as the program in that
  role changes (`HELD_FOR`), since an older one may not read a vote that a newer one takes. The other
  vote asked for beside it stands.
- `composed` judges what waits as the update it makes. Each program is judged as above, over the code
  that will run where the vote's changes land, and against each program it calls twice: as that program
  runs, and as this update would leave it. What does not fit is left out, then what needs it, until all
  that stays fits together. Left out too is one that needs newer rules, until those begin ("Newer rules"),
  one that says `changed` of its params, of which the ring account heard as it came, a core that is older
  than the rules in force, which no vote takes, and one that may be older than what the validators run
  ("A newer core").
- A release that may be older than what runs is asked for all the same, in a vote of its own beside the one
  for what is known to be newer, with whatever fits only beside it. That is the first release of every app
  whose code came with the founding or by hand, and every release of one this network changed for itself, so
  in one vote people would decline the good updates for these. Its note opens with what older code can do
  and names each app with the reason (`Asks::note`). Each of the two is judged to fit whether or not the
  other passes.
- Where the channel is followed by hand and a vote holds an app that an automatic one would have put in, its
  note ends with that option, where it is turned on and that these go in with it
  (`how_to_be_asked_no_more`): a guide is opened by
  whoever looks for something, and the request is read by everybody who is asked each time.
- What a person has to choose is told and not asked for, since one press on a vote would put in code that
  can't read the app's rows, or that somebody took out: a release that was taken back here, breaks the
  live code's interface, takes on an office that the app's running code has not, or calls a program that
  runs nowhere here, or that is of another line, while no release that is here brings it, whatever that one
  waits for. As the validators are
  asked for the others it becomes `Review`, which alerts the ring account once for each reason. It stays in
  `waiting` and is judged again with the rest as what ends its reason moves (`HELD_FOR`): the app itself, the
  program it calls, or whoever comes to fill the office. So once its reason is gone it goes into the next vote
  by itself.
- Nobody is told of a release that goes on by itself: one that waits for newer rules, for a program whose new
  version is due, or for what another release that waits here brings.
- A seat (`docs/roles.md`, "Offices and seats") that nobody fills and new code takes on goes into the vote
  with that code (`Change::Publish`), and what asks there is judged beside it and lands after it. It is a
  place where programs ask each other and gives nobody power over a person, and whoever approves the vote
  reads there which role each program fills. Left out, it took with it every program that asks there: on a
  network from before the seats of files, messaging, model and running, eleven of thirty-four.
- The motion is written by `updating::Update` (`crates/lib/screens/updating`), which that page uses too, so a vote
  asked for here and one asked for there for the same update are one vote. The judging of the page is its
  own, since it reads through a view and handles adding and undoing as well; both rest on
  `program::schema::judge`.
- Code that states a grant the halo program does not give it yet brings that grant into the same vote,
  and the request says so in words, a line each. As at founding, the first vote leaves out optional
  powers reserved to a computer's owner, such as reaching local servers. Where the program has a grants row already, so that a
  computer may run it, a new power over a computer is left out with whatever else that code would newly do
  there (`halo_role::waits_for_owners`): each computer's owner says yes to it apart from any update, and
  Software shows the program as not allowed yet once the new code runs. A grant too new for this release to name leaves all of
  that program's grants out: nobody can agree to what is not said. So does a program in the role `halo` that leaves
  `permitting` out, since a vote with an op it refuses would bring nothing at all.
- A publisher sends its programs as each is ready, so several words may have come by the time a vote is
  asked for. The request says each word said of what the update holds, the newest first. `SAID_OF` keeps
  what was said of an arrival after it came and before anything newer did, until that arrival landed or
  gave way to a newer one: a Set that was taken back leaves it waiting with its own word.
- Each release is asked for once over the code it replaces: `asked` keeps the arrivals the last asks held
  and `ASKED_OVER` that code for each. Another ask goes out only where its update holds one they did not, or
  holds it over other code, since it reaches whoever declined the last one too. So an
  update of the same releases stays as it was asked when newer rules begin: valset puts its core on them by
  itself and remembers who declined. Where a program or the web app was brought to something else while a
  vote on it is open, that vote would leave it out with all that needs it, and what was left out would wait
  with nobody asked: so as the other code lands, the update is judged and asked for over that one. A core
  has no such code, since its vote names how many choices valset made before it: so as another core is
  chosen, its row goes, and it is asked for after that one. Newer rules count as a choice too, and valset
  brings the open vote over them by itself, so those ask nothing here. Where
  somebody brought it to the very release, it is done, and the open vote still puts in the rest (programs
  README, `Schedule`). An ask of a build that kept no `ASKED_OVER` goes out once more as it is
  judged next. A newer update takes the place of the one asked for before where it
  changes all that one does (valset README, "Several at once").
- A release left out for a program it calls is judged again as that program moves (`HELD_FOR`), and one
  that needed newer rules as those begin, which valset announces. New code of release may take what the
  code before left out, so as it lands it judges anew all that waits here (`judge_what_waits`), and asks where
  the update then holds more. A change a person took back is not asked for again: that was their choice, and
  `Review` says so.
- Nobody's vote is cast here: valset refuses to ask where nobody can be asked, and any account may ask for the
  vote themselves from the page.

### An app that was split off

A new version can leave to an app of its own what the version before did itself: model once called each AI
provider, and now an adapter, a program for each, does. A network that took such a version alone would lose
that work, and nobody who votes there could know. So the version's code names those apps
(`Program::SPLIT_OFF`). What counts is what it names and the code it replaces did not
(`Stated::new_since`): a network that took such an app off again is not asked about it with every later
version.

- release keeps the newest release of each program that does not run here as its channel told it
  (`TURNED_DOWN`), and fetches none of its bytes. It takes it up, as an arrival with its bytes to fetch, as
  a version that split it off is judged (`along::take_up`): one that waits for the vote as the validators
  are to be asked, and one release Sets itself once nothing but other programs holds it back. A version
  judged before the new app's release came is judged again as it comes.
- `COMES_WITH` keeps which program's update such an arrival comes along with until it runs, and a newer
  release of it comes along the same way. An arrival without that mark is of an app that ran here and was
  taken off, which release never adds again.
- The new app goes in by the vote alone, whatever `auto` says, with empty params. The same vote gives its
  name to whoever holds that of the program it was split off from (`updating::SplitOff`), since who may
  change the one could change that work before. It stays in a vote only while that program's new version is
  in it too, or is one release Sets itself.
- It may take on an office (`docs/roles.md`, "Offices and seats") by that vote. The program it was split off
  from was trusted with that work until now, and the vote's note names each role it comes to fill
  (`Update::note`). So Email's update brings the program that keeps its mailboxes' keys. A role linked
  networks come by (`crosspond/…`) stays a person's to give: that trust says nothing of who may reach the new
  app from outside, and only the Software page names what a vote opens to them.
- The new version lands after it. On an `auto` channel it waits as `Review` until the vote has the new app
  scheduled, and then goes in by itself. Where the channel brought no release of the new app, it waits for
  one.

A network that takes its updates from the pack by a Software page older than `SPLIT_OFF` brings along what the
pack's catalog says an app needs, and nothing else. So the catalog names what an app split off among its needs
(`pack::said`). On a page that knows `SPLIT_OFF` an update leaves off those this network took off, as the changes
that landed say, unless the new code itself requires them.

`Program::LANDS_AFTER` names programs whose newer code has to be there first though no interface shows why:
model hears a request from the agent it is for, where older code of harness asked as itself. A version that
names one its older code did not waits while a release of it is here and not in yet, and goes in after it, or
beside it in one vote. One that only a person can choose counts too, since the new version beside the old
program is what would fail. Where none is here, it goes in alone.

### A newer core

The core is what the validators' computers run, and no row of programs says what that is: a network runs the
one it was founded with, or the one somebody put on a computer, without a vote that chose it. So release asks
valset what each validator's computer says of itself (`Running`), and a core is known by the commit it was
built from (`core_here`), which is one for all platforms. `Publish` refuses a core whose `source` names none.

- One that every validator says it runs is here already, and is neither fetched nor asked for: a network founded
  yesterday would otherwise fetch hundreds of megabytes and ask its founder for what runs there.
- Otherwise it takes the place of each other build a validator runs. One that executes less than the released
  core does is older, and so counts that of a computer that never told what it runs. Of any other only the
  publisher knows, so release asks it which release of the channel that commit is, as it asks for the code of
  an app, and waits for the answer. Where one executes as much and names no commit, as a build made by hand
  may, there is nothing to ask about, and nobody knows.
- One that nobody knows to be newer is `Review` and is asked for in no vote, not even in one of its own: a
  network can stop on an older core, and a person who reads the request can't tell. Nobody is told of it
  either, since nobody has anything to do: a `Go` doesn't put it in, one said before its files came ends there
  with that reason, and the Software page offers what the network's own node knows to be the newest.
- So a publisher sends every core it puts out, in the order they were built, or a network on one it left out
  is not asked for the next.

### Newer rules

Code can need newer protocol rules than a network runs (`ducktape.since`). Rules begin by a vote of the
validators' people that cannot be undone, so no channel begins them, and nobody would think of them who
only approved the core that brought them. So as a release here waits for newer rules and for nothing that
a person has to decide about it, release has valset ask for them (`newer_rules::ask_to_begin`), on an
automatic channel and on any other. valset keeps that ask and reaches people only once enough validators
execute that version (valset README, "Asking for a vote"), so it may be sent before anyone took up the core.

What people are asked for is valset's to say, whoever asked, so release reads it there first (the open
ones of its `Votes`):

- Where they are asked for that version or a newer one, release leaves the ask alone, a person's too: those
  who declined are not asked again, and rules a person chose are not taken back for older ones. The one it
  does replace is its own ask for newer rules once the release it was for gave way (`ASKED_TO_BEGIN_FOR`, the
  last arrival that needed them). Any other that waits for those asks again as the older ones begin.
- Where they are asked for older rules, its ask takes the place of that one, since newer rules bring older
  ones along.
- Where they are asked for none, or for some that can begin no more, it asks. So once an ask ended with no
  rules begun, the next release judged to wait for newer rules asks again.

What still waits as rules begin is judged again and asks for the next ones. Those held on an automatic
channel are judged again as a newer valset lands, too.

### What an upgrade moves

`CarryOn` is the next page of what an upgrade began (`crates/sdk/moves`): the index of the codes
published before by channel (`ISSUED`), which answers another network's `Origins`, what each channel
brings (`COMING`) from the arrivals kept, and the end of the notices an earlier build kept of how many
waited. Then what each channel carries, in
order (`CARRIES`), and how far each follower was told (`TOLD_TO`), from how far that build had come with
each release (`SENT_TO`, `BUNDLED_TO`). A release published before that is read could pass a follower
by, so none is until then, and a link that begins to follow meanwhile waits in `CAUGHT_UP_TO`, where that
build kept those it still brought up to date, and is told from the first place as the walk ends. Then release
asks each channel it follows once more for all it carries (`HEARD_AGAIN`), since earlier builds kept nothing
of an app that did not run here. As after any `Follow` said again, what had failed, was refused or was
withdrawn here is fetched anew. The last
walk judges anew all that waits here. It begins again with every upgrade, since each may judge otherwise than
the code before it.

Before any of that, release listens for the networks it keeps anything of, those it wants a channel of and
those that follow one here: a build that had followers alone did not, and would miss that one was shut out.

## On a screen

`release-view` is release's app, called **Releases** as the catalog offers it. **About this workspace** frames its screen,
**Updates from**, for whichever program fills release's role.
It asks and tells release by the name it runs under (crates/lib/screens/releaser). It has a line for each network release could
follow (`Followable`), follows, or will follow once there is a link to it (`Wanted`), as a founded network's first one:

- **Follow** takes the channel everybody is meant to follow (`STABLE`), with automatic off. What it sends is then asked for in
  one vote as it comes ("One vote for all that came").
- **Automatic** is a switch for each network followed. On, a new version of an app that fits installs by itself. It reads as on
  only where release also has the right to do that (programs `MayUpdate`), so a channel release calls auto without it reads as
  off, and turning it on asks for the right.
- **Unfollow** stands in every state: while a vote waits, where the program that keeps the apps lets nobody install by itself,
  so that the line says "By hand" in place of the switch, before there is a link and after it closed.
- **Try again** stands where the last try to link opened none, whose reason (crosspond `Unlinked`) the line says. It is
  crosspond `Seek`, which anyone with an account sends: the vote for that link stands. Where no computer runs the program
  of the role `egress` for whoever asks (halo `Slots`), that is why, so the line says where to run it and its page in
  Software is one press away.

Whoever holds release's name (schedule-view `holds_name`) does these at once. Anyone else with an account starts a vote for the
same, whose note says what it does with the network named, since the op names a link by its number alone.

Turning it on is always a vote, whoever holds release's name, since what the network sends is then installed with nobody here
looking. It is one vote of two parts in this order: release's `Settings`, by which release asks programs for the right, then the
one that gives it (`LetUpdate`), which programs refuses while release does not ask. Once release has the right, a second network
takes the first of the two alone. Turning it off is `Settings` alone, and release gives the right back as the last automatic
channel goes.

Votes count together only where they are the same bytes, and `Follow` and `Settings` name the account release tells of what
waits. So the page takes an open vote that differs from the reader's in that account alone as the one it would start, and rests
that act.

Where the network's programs or release is older than installing by itself, the switch rests, and says that updating them in
Software brings it.
