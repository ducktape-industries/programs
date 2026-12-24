# chat

The `chat` program: channels, direct rooms, seats, room names, meta and links to other
networks. Its rooms' conversations (messages, threads, reactions, notices, reads, sealing) live
in `ducktape-industries/conversations` ([its README](../conversations/README.md)), keyed by
the room's resource (chat, room, id). Its contract is its row in the repository's README;
`src/lib.rs` says how its files are laid out.

## Conversations

Chat registers its hooks with conversations as it is founded (its init, so a founding founds
conversations before chat), and again as its code is upgraded (`src/upgrade.rs`; `Discuss`, anyone's, does the same): `Discussable`
answers a room's access (an open room's readers are everyone, a direct room's its two peers;
a members-only room asks `MayPost` of each sender, and a direct room's answers no for one its peer
blocks with identity's `Block`, who opens no direct room with them either), `Written` seats a post's author and whom it
mentions and sends the write over the room's link (a write whose blocks chat cannot read lands here and is refused only
in its `Deliveries`; `Told` is the same from a conversations that has no `RegisterWritten`), `Link` reads a `chat/<room>` tail as the room and a `chat/<room>/<seq>` tail as its message,
`Label` answers a room's name and its path `[room]`, `Hearing` (registered with
`RegisterHearing`) states that a direct room's one agent peer on this network hears it whole (a room linked to another network has one peer here, the account its id names first), `InRoom` (registered
with `RegisterMembers`) answers which of the accounts asked hold a seat in a room, so a person's
`@agents` there calls only seated agents, `Nameable` (registered with `RegisterNaming`) answers
which of the accounts asked a message in a room may mention, and `Held` and `Handed` hand the
messages chat kept before conversations over to it (`Move`). While chat still holds a room's
own old rows it answers that room as moving; the room opens as soon as they move, and the search
index and derived rows chat kept are let go after every room is open, at the stream's end. And `Holds` tells conversations which message ids
it still holds, so no new post takes one before it moves. While chat holds older history,
`Discuss` also offers conversations the ownership records of its keys, and conversations takes
each message id's and custom emoji's record as it takes the row, so its owner and policy go
with it (the emoji in the first pages, since conversations adds none until the stream ends); `Handed` with an empty `through` withdraws the offer.

The program filling the hierarchy role is told of chat's rooms as chat is founded and as its code is
upgraded, or once that program has landed where both come together.

`DeleteMessage { channel_id, seq }` is a moderator's delete of another's message: the
room's ownership policy judges it (its owner, or whom the owner lists) and chat has conversations delete it. An author
deletes their own message with conversations' `Delete`.

`LinkPreviews` and `LinkPreview` answer chat's own links for the reader: `[room]` as the room's
`#name`, and `[room, seq]` as a message of the room, at the top level or in a thread, worded as
conversations words any message (`message_label`, `message_preview`: room, author, first line,
whom it mentions by name).
Chat answers the room itself and reads the message with conversations' `Quotes` through its `As`,
naming the reader, so a direct room's message answers its peers where conversations' params list
chat as a proxy, and reads as chat's own account (null) where they do not. A missing, deleted or
unreadable room or message answers null.

## Members-only rooms

A room's post policy says who posts there: `Open` lets anyone, `MembersOnly` its owner and the
principals seated with `SetMembership`. `SetPostPolicy { channel_id, post_policy }` changes it after
`CreateChannel`, for whoever may rename the room, never a direct room. Going members-only ends the
holds of everyone it shuts out, in the same op, as an unseat does, and has conversations follow every
account seated there. A sealed room stays members-only, archived or not: conversations refuses to open
it and the op goes with that ([docs/sealed-rooms.md](../../../docs/sealed-rooms.md)).
`Query::Seated { principal, channel_ids }` answers which of `channel_ids` the principal holds a
seat in, in the order asked, so a reader that lists its rooms learns its seats in one read. A
room's owner posts there seated or not, so whether someone may post is `ChannelRow::admits` with
what `Seated` says. `Query::Member { channel_id, principal }` answers one principal's seat in a
room, or null: what a reader holding `Members` reads for each seat a block took or left, which
`view::members_written(keys, channel_id)` names.

## Joining

A seat is joining a room: a reader's room list is the rooms they sit in. `Join { channel_id,
joined }` takes or gives up the sender's own seat: anyone joins a room open to every poster, a
members-only room seats only whom its owner, or whom the owner lists, seats with `SetMembership`,
and leaving is always the sender's own, taking off their listening and notices there. A room
open to every poster is read before joining it. There anyone may seat another account too
(`SetMembership` with `member: true`, an invite), while unseating someone else stays the
owner's. Posting there seats the poster (a notice does not). A `Join`, or a `SetMembership` that
seats someone new, writes chat's own notice of kind `joined` in the room's timeline, by the one who
joined and with a paragraph naming who added them when someone else did (`joined_by` reads it
back). It is placed without the hearing a post takes, so it tells no one and wakes no agent;
posting, listening, opening a room and the walks below seat without one. `CreateChannel` seats its creator,
and `CreateChannelInviting` also each of `invited`. `Query::MemberCounts { channel_ids }` answers
how many sit in each, in the order asked. `JoinEveryone { limit }` is the one-time move to this
rule: it seats every user account that holds a key (identity's users; agents join where they
post or listen, so `@agents` still reaches the agents a room has) in each room open to every poster that
is neither archived nor direct, each room's owner in its own, and counts every non-direct room's
seats. In a room whose meta says `listed = involved` (forge's change rooms)
it seats the owner alone, so it stays listed for whoever takes part in it. Chat keeps where the walk stopped,
so a run goes on from there, a run a block until the last, then marks itself done.
`UnjoinUninvolved { since, until, limit }` takes back what a JoinEveryone that ran before that
rule seated in such rooms: each seat taken in a block `since..=until`, of an account that never
wrote in the room, was never mentioned in its threads nor in a message posted there from
`since` on (the mentions posting seats), doesn't own it and doesn't listen there.
Its first run is the validators' vote's or chat's name holder's and fixes the blocks; it then
walks the rooms from chat's own cursor, a run a block, and marks itself done.
`UnjoinRevoked { since, until, limit }` does the same for what a JoinEveryone that ran before
it held to keyed users gave user accounts holding no key (identity's revoked users): each such
seat taken in a block `since..=until` in an open, unarchived room, the owner's left.

## The list a reader's chat shows

`Query::Rooms { reader, page, heads }` answers it in one read: each room that is not archived, a
direct room only where `reader` sits in it, each with its row and meta, whether `reader` holds a
seat there and, with `heads`, the seq of its newest message (0 with none). Without `heads` that is
null and conversations is not asked, so a list left standing is not sent again for every message.
`Query::RoomsOf { reader, ids }` answers the rooms named, archived ones too, each with its head,
which is how a view reads again what a block moved.

`open/<room>` notes each room that is not archived, kept by the one function that writes a room's
row (`opened.rs`), so the archive costs `Rooms` nothing. The rooms of a network from before it are
noted by `NoteOpened { limit }` (anyone): it notes `limit` rooms a run, from where the last run
stopped, a run a block, and then marks itself done (`open-noted`). An upgrade walks it by itself. Until it has, `Rooms` reads
every room's row and answers the same.

## Finding a room

Every use of a search is choosing a room to go to or to put something in, so an archived room is
in neither of these, and each answers a page of ids and names. `Query::RoomsNamed { starts, page }`
finds a shared room by the start of any word of its name (`finding.rs`): `by-name/` holds a row for
each word of each open shared room's name, kept by the same function in `opened.rs`. Until it holds
the rooms from before it too (`by-name-noted`), the rooms' own rows are read instead. A direct
room's name is its two people, whom identity's `Named` finds, so it is not in it.
`Query::RoomsUnder { starts, page }` finds the rooms whose id starts so.

## Room names

A room's name is any text that is not blank: `CreateChannel`, `CreateChannelWithMeta`,
`CreateChannelInviting` and `RenameChannel` refuse `invalid_input` only a blank name. A name with a
`/` is grouped by its prefix in the app's sidebar, and nothing else reads a name's shape.

## Channel meta

A channel's meta is a map of text keys to text values. Whoever may rename the channel sets a key
with `SetChannelMeta` and removes it with `RemoveChannelMeta`; a direct room takes none. chat
keeps what it is given and answers it in `Query::Channel` and `Query::Channels`
(`ChannelInfo.meta`). It gives one key a meaning of its own, `listed`; the others below are
conventions its readers share.

| key | value | read by |
|---|---|---|
| `category` | a section name | nobody now: chat-view files rooms by the `/` in their names, and leaves the value as it is |
| `widget.header`, `widget.pinned`, `widget.side` | a widget file's path | chat-view ([widgets.md](../../../docs/widgets.md)) |
| `description` | what the channel is for | chat-view channel details |
| `rules` (`chat::RULES`) | how to talk in the room | everyone who talks there |
| `filters` | tags, separated by commas (`node,app,mobile`) | chat-view: "All" and a chip per tag over the timeline, each showing the room's posts carrying that tag (`TagSearch`) |
| `listed` (`chat::LISTED`) | `involved` (`chat::INVOLVED`) | chat, which seats whoever posts there (root or reply) and every account a message posted or edited there mentions, while the room is open to every poster; chat-view, which lists the room only for someone seated there or its owner |

### `listed = involved`

The program that makes a room that many accounts could follow but few take part in (forge's
change rooms) sets `listed = involved`. Posting stays as the room's post policy says.
While the room is open to every poster, chat seats each poster and each account a message mentions
there, once, in the op that posts or edits it, so a room someone was pulled into is one they sit
in, and `Seated` answers it. A members-only room seats no one so, since a seat there lets its holder
post; seats taken while the room was open stay if it goes members-only, and so let those accounts
post there. A reader's
sidebar lists such a room once they sit in it, as it lists every room; anyone else reaches it by a
link, a search or Browse channels.

### `rules`

A room's rules say how to talk in it: style, language, what belongs there. A value that starts
with `/` and names a file files holds is a path, and that file's content is the rules. Any other
value, a path that names no file included, is the text itself.

Rules are something people and agents respect. Nothing enforces them, and they are not
harness's: every runtime and every person reads the same meta through `Query::Channel`.
- harness hands them to the agents it runs, as one input ahead of the first message a
  conversation hears from the room. It hands them again when the value or the file's content
  changes, and after the conversation is summarized.
- An agent that runs outside harness reads them itself: `Query::Channel { channel_id }`, then
  `meta["rules"]`, and the file through files when the value is a path.
- chat-view shows them in the room's details, where they are set and cleared, and says "This room
  has rules" over the composer.

## The workspace

chat registers each room it makes with the program filling the hierarchy role
(`crates/app/hierarchy/README.md`) in the op that makes it, as itself: a room for everyone, so it
is Ungrouped until someone files it, and a direct room (its id `dm-<a>-<b>`, or `dm-<a>-<b>@<link>`
with a user of another network) for its two seats alone, so it shows in each one's Direct Messages and is never placed in the shared
tree. A room linked to another network, a pond room among them, is a room for everyone like any
other. No op removes a room, so chat ends nothing; archiving keeps a room registered.
`RegisterExisting { list }` (anyone) walks the rooms made before in id order, `list.limit` a
call, registers each the same way and, on the call that reaches the end, sends `RegistersAll`.
An upgrade walks it by itself. On a network filling no hierarchy role nothing is sent.

## Names

`Query::Names { ids }` answers the name of each room `ids` names, as `(id, name)` in the order
asked, and nothing else of the room (no meta, no head): a reader that holds room ids (harness's
conversations name their place as `chat/<channel>`) names them in one read. An id no room has is
left out.

## Room mentions

A typed `@channel`, `@all`, `@here` or `@agents`, as a post or an edit resolves typed names and
before any account's name, is stored as `Mark::RoomMention(RoomMention)`, never as an account's
mention, so it is no tag in harness's one-agent wake rule. `@channel` and `@all` call every person
in the room: `notice::why` answers `Why::RoomMention` for an account that listens to the room or
is in it (`Followed::room`, from when it came in), in a thread as well, unless it turned the room
`Off`; a cut to `Mentions` keeps it. `@here` calls the same people only while they are in the app
as it arrives: conversations relates it under `here`, and sidebar's notifier tells it only while
it is followed as it happens, never when caught up on. `@agents` calls no person: a top-level post with it relates each agent (a program
account) that holds a seat in the room (`InRoom`; an owner is seated as it creates the room) and
relates to it in no other way, as `agents`; an agent that listens without a seat is related as a
listener and is not called (`attributed::AGENTS`), and such a post from a person passes its turn to each of
them but one that turned the room `Off` (conversations README, Whose turn a message is).

## Users of other networks

A user of a linked network is an account of this network's identity: identity issues it for the
link and their account there (`identity_contract::Op::Foreign`, a number at or above `identity_contract::FOREIGN`,
`Kind::Foreign { link, account }`, named as they are named there), and crosspond runs each packet
of theirs as it. chat takes from such an account only `FromPeer`, sent by crosspond and only into a
channel linked over the link the account came over (`Peer.link`), and refuses every other op from
them `unauthorized`, so they write only in a channel linked to their network. There a room takes
them as it takes any account: an open room lets them post, a members-only room once its owner
seats them with `SetMembership`, and a message they post is theirs, so they edit and delete it and
the room's owner deletes it. A local write names a user of another network only in a linked
channel: `Nameable` answers every account of this network and a user of another network only in a
channel linked to that user's own network, so in any other channel conversations keeps a typed name of one
as its text and a marked mention of one as plain text, and the post or edit lands; a
`SetMembership` that seats one is refused `unauthorized` there. Their names are identity's, and
chat-view and harness write them `name@link`, with the name crosspond holds for the link.

A typed `@18@network` is the account identity issued for account 18 of the network linked under
that name, and `@chief@network` the one account identity issued under that name over that link, if
exactly one; a network name that no link or several links hold, a name no account or several
hold, or an account the room may not name, stays text. The network is this one's own name (`Env.chain_id`) for this network's accounts:
`@18@net` is `<@18>` here. The stored span is the mention of the account here, `<@N>`.

## Linked channels

`Op::Link { channel_id, peer }` links a channel to its peer, a channel on a network crosspond links
this one to (`Peer { network, channel_id }`), and `peer: null` unlinks it. Whoever may rename the
channel links it, never a direct room, and only to a link crosspond holds open. Each side's owner
links their own side. `Query::Peer { channel_id }` answers it.

Every post, notice, edit, delete and reaction an account of this network makes in a linked channel
is sent to the peer as one packet, in the messaging protocol once the link speaks it (below) and
otherwise as crosspond's `SendAbout { to, port: "chat", op, account, told, about }`, `op` being
`Op::FromPeer { channel_id: <the peer's>, write }`; either way `about` names the accounts
of this network a post or an edit mentions, so their cards ride with it (crosspond's README,
"Cards"). A post's or notice's `told` is the
start of `Op::Delivered { channel_id, message_id, delivery }` for it: chat keeps the message
`Owed`, and once the peer's ack lands crosspond sends that op back with the packet's `Delivery`
appended, which chat takes only from crosspond and keeps as `Delivered` or `Refused` with the
peer's reason. `Query::Deliveries { channel_id, message_ids }` answers each one's state; an id
never sent to a peer is left out. Beside the result chat keeps the link crosspond says the packet
went over (`Delivery.to`), since a channel linked again no longer names where an older post went:
`Query::DeliveredOver { channel_id, message_ids }` answers it, leaving out a post still owed or
told of before chat kept links, and the link's name is crosspond's `Link`.

Every other write is told back too: an edit, a delete, a reaction and a change of one seat start
`Op::WriteDelivered { channel_id, write, delivery }`, `write` a `SentWrite` naming which it was.
One the peer refused is kept, with the link and the reason, until the peer takes a later one of
the same kind on the same message (or its delete): `Query::Untaken { channel_id, page }` lists
them, and `Deliveries` answers `Refused`, naming the write, for a message the peer took and whose
later write it did not. The `delivery` module owns what became of each write.

Once a link closed, its rooms are written in as any room of this network: the write stands, no
packet is sent, and it is kept as not taken with the link's close as the reason, through the same
place as a peer's refusal. So a direct room with a user there, which no one can unlink, still
takes its people's deletes. A write whose packet crosspond refuses for another reason (one past
its `max_packet`, a link not confirmed yet) is refused with it. A notice is sent with no `concerns`, which name accounts of this
network. What a user of another network writes here is never sent on.

`FromPeer { channel_id, write }` runs the peer's write here as its author, a user of the peer's
network. It is refused `unauthorized` from anyone else: an account here, or a user of any network
but the one `channel_id` is linked to, so an unlinked channel takes none. A post is kept under the id `chat:<network id>:<its id
there>` (`copy_id`), which only chat writes. The peer names a message by `PeerMessage::Here(id)`,
its id on the network the write is sent to, or `PeerMessage::There(id)`, its id where the write was
made; a message neither side holds is `not_found`. Mentions are written in the receiver's terms: an
account of the sender is a foreign user of the sender's network, and a user of the receiver's
network is its own account. The room's rules and every check of the op it carries hold as for a
local write.

A linked channel's seats cross too, as `PeerWrite::Seats { first, seated, risen }` with the cards
of the accounts seated in `about`. When an account of this network takes or leaves a seat in a
linked channel, chat sends one such write as that account. When the channel is linked, by an
account of this network, chat sends the first page of its seats as that account, marked `first`:
the accounts of this network seated there, at most crosspond's `MAX_PAGE` seats a page, its `told`
the start of `Op::SeatsDelivered { channel_id, account, after, delivery }` with `after` the page's
last account. The peer takes such a write only from the program filling `crosspond/messaging` there
(the packet's `via`): from `FromPeer` or a plain `Send`, which any account there may write, it is
refused, since who sits there is that network's chat's to say. It seats each account of `seated` its
identity issued (from the card that rode beside the packet) and passes over any other, except in a
members-only room, whose seats are its owner's to give, and unseats each of `risen` it issued. Once the ack
lands, `SeatsDelivered`, which chat takes only from crosspond, sends the page after `after`: the
cursor follows what was sent, not what the peer seated. A page the peer refused, kept in `Untaken`
as `Seats` until it takes one, or no seat left after the last page, ends the run. A page marked `first` also starts this side's own pages
over, sent as the channel's owner and unmarked, so the side that linked second wakes the side that
linked first, whose first page arrived before the peer was linked and was refused.

### Pond rooms

Each link crosspond holds open and confirmed has one room of its own, `pond@<link>`
(`pond_channel_id`), linked to `pond@<their link>` there (one room per linked
network). One function opens it, `Op::OpenPond { link }`, as an ordinary room (CreateChannel's) plus its
link (Link's `PEERS` row): owned by crosspond's holder of links (that account; Root when the holder
is the validators' vote; the first account when several hold it), who is seated there, named `pond/<the link's name>-<the first 8
hex digits of its network id>` and open to every poster. Anyone may send it; chat sends itself the
op, opens the room as its own account and then hands the room's ownership record to the holder
(ownership `Transfer`, which links it to the holder's default policy for a room, else their
Only me). A pond room open already is brought to that shape, a name changed by hand included;
ownership allows that write only while the room's record is chat's or the room has none. CreateChannel refuses a `pond@<link>` id.

The two ways a pond room comes to be both go through it. crosspond's door welcome, `Op::Pond {
greeting, link }`, which chat takes only from crosspond, opens the room on the joined network and
posts `greeting` there as crosspond's account, so it crosses the link like any linked post, whether or
not the room was open already. `pond_welcome(greeting)` is the welcome's `op`, the link left for
crosspond to append. On the joining network the first write that arrives in the room opens it, and
only that link writes there from afar. The chat view lists a pond room like any room: whoever sits
there sees it.

### The wire and the files a write attaches

chat fills the protocol role `crosspond/messaging` beside `chat` and speaks the wire of
`crates/protocols/messaging` there: `Post`, `Notify`, `Edit`, `Delete`, `React` and `Seats`, each
naming the room on the receiving network. A post or an edit also names each file it attaches by
its files path and snapshot here, its size and its chunks (sha256 and length), read from the file
object conversations holds for the message. Before sending, chat offers those chunks to the link
with crosspond's `Offer` for that role, and notes per message what it offered (`offered/`,
`offering/`). An offer stands while a message sent over that link attaches the chunk: chat sends
`Withdraw` once the last such message is deleted or edited to attach it no more, and, a page of
messages a block (`Op::WithdrawOffers`), once the room is unlinked or linked elsewhere. Serving a
chunk no longer held here is refused. chat writes in `crosspond/messaging` (`protocol::send`, with `about`) once crosspond has
heard a version of it from the link's other end, and otherwise as `Op::FromPeer` on port `chat`,
whose writes carry no file's bytes.

chat takes a delivery for either role through one entry (`Program::CROSSPOND`): an `Envelope` in a
version chat speaks runs as the messaging wire's op, anything else as chat's own `Op`, which a user
of another network sends only as `FromPeer`. Both end in the same `from_peer`. A write lands
at once unless a file it attaches is not here yet or it names a message still waiting here (a
reply's thread root, or the message an edit, a delete or a reaction names). Such a write waits in
that message's line, behind the writes that came before it about the same message (the `arriving`
module); a write about any other message never waits on it. chat asks crosspond (`Request`, told
back as `Op::Fetched` with the link, which chat takes only from crosspond) for each chunk not held
here, once per link however many writes wait on it. When every chunk of a write's files is held,
chat puts the files in files here in one commit, each at /chat/ then the room, the message's id
here, a folder named by the file's identity there (its link, path and snapshot) and its name, so
two files of one name never share a path; it keeps, per link, which file there is which file here,
and the write lands with each attachment naming this network's path and snapshot, then the next
write in its line goes on. A file whose fetch failed, or whose commit was refused, stays named as
its sender named it, so a reader shows it missing. A fetch holds only its own write and the writes
naming that message, and ends at the latest as its link closes.

The packet a waiting write came in is not answered while the write waits: chat says so with
crosspond's `Later` as it puts the write in its line, and sends `Settle` once conversations took
the write or refused it. So the sender's network counts the write owed (`Owed` there) until it
stands here, and hears the refusal when it does not. The line goes on either way.

`Op::FromPeer` keeps tag 34 and the `PeerWrite` shapes, so a peer still writing `FromPeer` is read
as before; a variant one side lacks, such as a `Mark` or `Block` appended on one network only,
makes that side refuse the packet: the write stands where it was made and is missing on the other
side.

## Repository overview

the reference app program: `chat` is a library of its types, rules and `Chat` program
(native, tested over `MockHost`), and its wasm exports are its `program/` crate's.
`chat-view` links `chat` as it is: the types, no host import, no program export. A mention is a span marked `Mark::Mention`: picking an
account in the composer writes `<@n>`, and chat itself, as a message is posted or
edited, turns a typed `@name` into the same span when exactly one account holds that
name (the identity role's profiles, compared after NFC and lowercasing). A typed name is
an `@` at the start of a word (not after a letter, a digit, `-`, `_`, `.` or `@`)
followed by letters, digits, `-`, `_` and `.`, less any trailing `.`, so `@chief,` and
`@chief.` name `chief`; it is read in paragraph and quote text, never in code or a link.
A name that no account or several hold stays text, and a name with any other character
(a space) is picked, not typed. conversations tells attribution (`conversations_contract::attributed`) each
message's mentions, a direct message's counterpart (`DIRECT`), and for a thread reply
each account that took part in the thread before it (`THREAD`): the root's author, every
account the root mentions, and every account whose first reply or first mention there came
earlier. chat-view also draws widgets: TOML
files in files that a channel's meta names (`widget.header`, `widget.pinned`,
`widget.side`), each one program's query read by that program's schema and drawn as a
list, columns, a table, a stat or a checklist ([widgets.md](../../../docs/widgets.md)).
A channel's `rules` meta says how to talk in the room: the text, or a files path whose
file holds it, which people and agents read alike through `Query::Channel` and nothing
enforces; chat-view shows them in the room's details, where they are set and cleared,
and says "This room has rules" over the composer ([chat's README](README.md)). Public answers use harness Activity and human live typing, not chat draft rows.
Explicit `Take`, `Release`, `Break`, `Busy` and `Holders`, and the `cleared` activity
conversations announces at a place's path when its holds end, remain separate from typing (see "Public answers and explicit holds"). A module's status line is a notice
(`Notify`, open to whoever may post in the room): a message of one `Block::Notice`
(kind, group, subject, link, status, detail, concerns), never edited and refused as a
block of any other message; conversations tells attribution of it only the accounts it concerns
(`NOTICE`) and a wait watching the room, never its listeners, `Unread` counts it only
for those it concerns, and chat-view draws it as one quiet line ([chat's
README](README.md), "Notices"). A user of a linked network is an account identity issues
them (`Kind::Foreign`): they post, are seated, own their messages and are mentioned as an
account is; a typed `@network/name`, or the older `@18@network` or `@name@network`, resolves
through crosspond's link names and identity, and chat-view and harness name them
`network/name`. In a linked channel the `@` menu offers its members from other networks. A channel linked to
its peer on another network (`Link`, by whoever may rename it, never a direct room, only to
a link crosspond holds open) sends every post, notice, edit, delete and reaction an account
of this network makes there to the peer through crosspond's `SendFor`, as `FromPeer`, which
chat takes only from crosspond running an account of the link the channel is linked over,
and runs as that author under the room's rules; what arrives from another network is never
sent on. `Peer` answers anyone
([chat's README](README.md), "Users of other networks", "Linked channels")
