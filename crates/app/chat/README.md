# chat

The `chat` program: channels, direct rooms, seats, room names, meta and links to other
networks. Its rooms' conversations (messages, threads, reactions, notices, reads, sealing) live
in `ducktape-industries/conversations` ([its README](../conversations/README.md)), keyed by
the room's resource (chat, room, id). Its contract is `contract/src/lib.rs`: each op and query, with
what it does and who may send it.

## Conversations

Chat registers its hooks with conversations as it is founded (its init, so a founding founds
conversations before chat), and again as its code is upgraded (`src/upgrade.rs`): `Discussable`
answers a room's access (an open room's readers are everyone, a direct room's its two peers;
a members-only room asks `MayPost` of each sender, and a direct room's answers no for one its peer
blocks with identity's `Block`, who opens no direct room with them either), `Written` seats a post's author and whom it
mentions and sends the write over the room's link (a write whose blocks chat cannot read lands here and is refused only
in its `Deliveries`; `Told` is the same from a conversations that has no `RegisterWritten`), `Link` reads a `chat/<room>` tail as the room and a `chat/<room>/<seq>` tail as its message,
`Label` answers what a room is called and its path `[room]` (a direct room is called by the two in it as they
are named now, or by the name its opener's app wrote where the one in another network has no account here yet), `Hearing` (registered with
`RegisterHearing`) states that a direct room's one agent peer on this network hears it whole (a room linked to another network has one peer here, the account its id names first), `InRoom` (registered
with `RegisterMembers`) answers which of the accounts asked hold a seat in a room, so a person's
`@agents` or `@here` there calls only seated agents, `Nameable` (registered with `RegisterNaming`) answers
which of the accounts asked a message in a room may mention, and `Held` and `Handed` hand the
messages chat kept before conversations over to it (`Move`). While chat still holds a room's
own old rows it answers that room as moving; the room opens as soon as they move, and the search
index and derived rows chat kept are let go after every room is open, at the stream's end. And `Holds` tells conversations which message ids
it still holds, so no new post takes one before it moves. While chat holds older history,
an upgrade also offers conversations the ownership records of its keys, and conversations takes
each message id's and custom emoji's record as it takes the row, so its owner and policy go
with it (the emoji in the first pages, since conversations adds none until the stream ends); `Handed` with an empty `through` withdraws the offer.

The program filling the hierarchy role is told of chat's rooms as chat is founded and as its code is
upgraded, or once that program has landed where both come together.

`DeleteMessage { channel_id, seq }` is a moderator's delete of another's message: the
room's ownership policy judges it (its owner, or whom the owner lists) and chat has conversations delete it. An author
deletes their own message with conversations' `Delete`.

`LinkPreviews` and `LinkPreview` answer chat's own links for the reader: `[room]` as the room's
`#name`, or a direct room as the name of the other one in it, and `[room, seq]` as a message of the room, at the top level or in a thread, worded as
conversations words any message (`message_label`, `message_preview`: room, author, first line,
whom it mentions by name; a program's own notice names no author).
Chat answers the room itself and reads the message with conversations' `Quotes` through its `As` (`message_at`),
naming the reader, so a direct room's message answers its peers where conversations' params list
chat as a proxy, and reads as chat's own account (null) where they do not. A missing, deleted or
unreadable room or message answers null.

## Members-only rooms

A room's post policy says who posts there: `Open` lets anyone, `MembersOnly` its owner and the
principals seated with `SetMembership`. `SetPostPolicy { channel_id, post_policy }` changes it after
`CreateChannel`, for whoever may rename the room, never a direct room. Going members-only ends the
holds of everyone it shuts out, in the same op, as an unseat does, and has conversations follow every
account seated there. A sealed room stays members-only, archived or not: conversations refuses to open
it and the op goes with that (conversations' guide, A sealed room's protocol).
`Query::Seated { principal, channel_ids }` answers which of `channel_ids` the principal holds a
seat in, in the order asked, so a reader that lists its rooms learns its seats in one read. A
room's owner posts there seated or not, so whether someone may post is `ChannelRow::admits` with
what `Seated` says. `Query::Member { channel_id, principal }` answers one principal's seat in a
room, or null.

## Whose a room is

A room is its opener's until ownership's `Transfer` hands its record to another account, a group or the
validators' vote. The room's own row takes its owner's writes alone, so chat cannot put the new owner in it: chat
watches ownership (`ownership_contract::watch`), each hand-over arrives as `Transferred { event }`, and
chat reads the record and keeps whose the room is now in `handed-to/<room>` (`src/whose.rs`). Every read
of a room's row goes through it (`state::room`), so `Channel`, `Channels`, `Rooms` and who may post in a members-only
room name the owner the record names. A group or the vote reads as `Root`: no one account posts there as its
owner. The next write of the row, which only the new owner's side can make, puts that owner in the row and
drops the note. Anyone may send `Transferred`, since only the record decides. A direct room stays its two
people's whatever its record says, since its owner is one of the two who read it. A room handed over before chat
watched is found by the walk of the upgrade that starts the watch, so a hand-over made while it walks is
heard on either side of it.

## Joining

A seat is joining a room: a reader's room list is the rooms they sit in. `Join { channel_id,
joined }` takes or gives up the sender's own seat: anyone joins a room open to every poster, a
members-only room seats only whom its owner, or whom the owner lists, seats with `SetMembership`,
and leaving is always the sender's own, taking off their listening and notices there. A room
open to every poster is read before joining it. There anyone may seat another account too
(`SetMembership` with `member: true`, an invite), while unseating someone else stays the
owner's. Whoever another seats, there or in a room as it opens, is an account identity holds: a number
nobody has is refused. Posting there seats the poster (a notice does not). A `Join`, or a `SetMembership` that
seats someone new, writes chat's own notice of kind `joined` in the room's timeline, by the one who
joined and with a paragraph naming who added them when someone else did (`joined_by` reads it
back). It is placed without the hearing a post takes, so it tells no one and wakes no agent;
posting, listening and opening a room seat without one. `CreateChannel` seats its creator,
and `CreateChannelInviting` also each of `invited`. It, `CreateDmChannel` and `CreateForeignDm`
answer an `OpenedRoom`: the room's id and who sits in it, each by name, so an account number that
was a guess, or a room opened between the wrong two, shows in the answer. Two people share one
direct room, so `CreateDmChannel` with a user of another network opens the room `CreateForeignDm`
does, and `direct_room` names it for a view that links to it. `Query::MemberCounts { channel_ids }` answers
how many sit in each, in the order asked.

### The room newcomers are seated in

A network names one room each person is seated in as their account is made, so nobody arrives to a
list with no room in it and the people there see who came: `SetNewcomersRoom { channel_id }`, null
to name none, and `Query::NewcomersRoom` answers it. The founding names its first room
(`crates/sdk/founding/onboarding.toml`); a network founded before that names none until someone
does. The validators' vote may set it, or a member of the network's owners group (ownership's
`NameOwners`), and no room's own owner, since it takes a seat for other people. A room that would
seat nobody is refused as it is named: a direct one, one archived or members-only, and any room
where no program fills the subscriptions role.
Chat hears of the account from the program that makes it (`src/newcomers.rs`): while a room is
named it is subscribed at identity's address, the subscriptions role hands it each activity there
(`Announced`, that role's alone to send), and identity's `user-created` seats that account as its
own `Join` would, with the same `joined` line and nobody named as having added them. It is a seat
like any other: whoever leaves is not seated again, nor is anyone whose account was made before
the room was named. While the named room is archived or members-only
nobody is seated, and the name stays.

### What a room hears of other programs

`Hear { channel_id, address, on }` has a room told what happens at another program's address, or tells
it no more. Whoever may rename the room sends it. An address is a `duck://` path without the network:
one resource, or anything above it, which hears all that is below. Every activity its program
announces there stands in the room's timeline as one line (`src/hearing.rs`): what the program calls
the thing, linked, and what happened. `Query::Hears { channel_id, page }` lists what a room hears and
`Query::HeardIn { address, page }` the rooms that hear exactly an address.

A direct room, a sealed one and an archived one are refused, and an archived room that heard something
before shows nothing while it is archived. Conversations' own addresses are refused too: a line in a
room is said in a conversation, so such a room would hear itself without end. So is an address whose
program does not run here, which would stay silent. Everyone reads a room, so chat takes only what
anyone may read (subscriptions' `SubscribeToPublic`), whatever the address.

Chat posts each line, so its author is chat's account, and its id (`heard_id`, `heard_from`) carries
the account of the program whose news it is, which a reader shows in chat's place. The first
listener at an address, a room or the one newcomers are seated in, subscribes chat there and the last
to go unsubscribes it. A hearing outlives a rename of the program it names.

## The list a reader's chat shows

`Query::Rooms { reader, page, heads }` answers it in one read: each room that is not archived, a
direct room only where `reader` sits in it, each with its row and meta, whether `reader` holds a
seat there and, with `heads`, the seq of its newest message (0 with none). Without `heads` that is
null and conversations is not asked, so a list left standing is not sent again for every message.
`Query::RoomsOf { reader, ids }` answers the rooms named, archived ones too, each with its head,
which is how a view reads again what a block moved.

`shown/` notes whose list shows a room (`shown.rs`): everyone's where the room is shared and not
archived, each of its two people's where it is direct. `Rooms` reads everyone's and then the
reader's own, so neither the archive nor the direct rooms of others cost it anything, and a list
goes through the shared rooms by id and then the direct ones. A cursor from before that order
answers `stale`: its reader starts the list again. `Query::Directs { reader, page }` answers the
reader's own direct rooms alone, by id and name: whom a person talks with, for a reader that needs no
other room.

`open/<room>` notes each room that is not archived, kept by the one function that writes a room's
row (`opened.rs`); `RoomsUnder` reads it. The rooms of a network from before either table are noted a
page of rooms a run, from where the last run stopped, a run a block, and then marked done
(`open-noted`, `shown-noted`): an upgrade walks both by itself. Until it has, `Rooms`, `Directs` and `RoomsUnder` read every room's row and answer the same.

## Finding a room

Every use of a search is choosing a room to go to or to put something in, so an archived room is
in neither of these, and each answers a page of ids and names. `Query::RoomsNamed { starts, page }`
finds a shared room by the start of any word of its name (`finding.rs`): `by-name/` holds a row for
each word of each open shared room's name, kept by the same function in `opened.rs`. Until it holds
the rooms from before it too (`by-name-whole`), the rooms' own rows are read instead. In a script
written without spaces every letter starts a word (the words library's `starts`), so `의실` finds
`회의실`. A direct room's name is its two people, whom identity's `Named` finds, so it is not in it.
`Query::LinksFound { text, page }` (the contract `store::found`) answers the shared rooms the same
index finds, as links, and after them the direct rooms the reader has with whoever `Named` finds.
`Query::RoomsUnder { starts, page }` finds the rooms whose id starts so.

## Room names

A room's name is any text that is not blank: `CreateChannel`, `CreateChannelWithMeta`,
`CreateChannelInviting` and `RenameChannel` refuse `invalid_input` only a blank name. A name with a
`/` is grouped by its prefix in the app's sidebar, and nothing else reads a name's shape.

## Channel meta

A channel's meta is a map of text keys to text values. Whoever may rename the channel sets a key
with `SetChannelMeta` and removes it with `RemoveChannelMeta`, each over whatever stands there; a
direct room takes none. A text someone writes at length (`description`, `rules`) goes by
`SetChannelMetaOver { channel_id, key, value, over }`, `over` the text it was written over, none where
there was none, and `value` none to take away what was read. Where someone wrote it since, chat puts
the two into one text (`crates/lib/both-edits`): what only one of them changed is as they left it, and
where both changed the same words both stand, the earlier first. A text cleared beside an edit keeps
what the edit put in, and one that ends blank leaves no key. chat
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
An upgrade walks the rooms made before in id order, a page a run, registers each the same way and, as it
reaches the end, sends `RegistersAll`. On a network filling no hierarchy role nothing is sent.

## Names

`Query::Names { ids }` answers the name of each room `ids` names, as `(id, name)` in the order
asked, and nothing else of the room (no meta, no head): a reader that holds room ids (harness's
conversations name their place as `chat/<channel>`) names them in one read. An id no room has is
left out.

## Users of other networks

A user of a linked network is an account of this network's identity: identity issues it for the
link and their account there (`identity_contract::Op::Foreign`, a number at or above `identity_contract::FOREIGN`,
`Kind::Foreign { link, account }`, named as they are named there), and crosspond runs each packet
of theirs as it. chat takes from such an account only the messages of the protocol
`crosspond/messaging`, sent by crosspond and only into a channel linked over the link the account
came over (`Peer.link`), and none of its own ops, so they write only in a channel linked to their
network. There a room takes
them as it takes any account: an open room lets them post, a members-only room once its owner
seats them with `SetMembership`, and a message they post is theirs, so they edit and delete it and
the room's owner deletes it. A local write names a user of another network only in a linked
channel: `Nameable` answers every account of this network and a user of another network only in a
channel linked to that user's own network, so in any other channel conversations keeps a typed name of one
as its text and a marked mention of one as plain text, and the post or edit lands; a
`SetMembership` that seats one is refused `unauthorized` there. Their names are identity's, and
chat-view and harness write them `network/name`, with the name crosspond holds for the link. How a typed
`@name` or `@network/name` becomes a mention is conversations' (its README, Typed names).

## Linked channels

`Op::Link { channel_id, peer }` links a channel to its peer, a channel on a network crosspond links
this one to (`Peer { network, channel_id }`), and `peer: null` unlinks it. Whoever may rename the
channel links it, never a direct room, and only to a link crosspond holds open. Each side's owner
links their own side. `Query::Peer { channel_id }` answers it.

Every post, notice, edit, delete and reaction an account of this network makes in a linked channel
is sent to the peer as one packet of the messaging protocol (below), whatever messenger that network
runs. `about` names the accounts of this network a post or an edit mentions, so their cards ride with
it (crosspond's README, "Cards"). The write goes whatever is known of that network: one where no
program implements the protocol refuses it, and it stands here, kept as not taken with that network's
reason. Nothing sends it again: its author writes once more when they know it can be taken. A post's
or notice's `told` is the start of `Op::Delivered { channel_id, message_id, delivery }` for it: chat keeps the message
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

Over a link that closed, or one not confirmed yet, crosspond carries nothing, and the room is written
in as any room of this network: the write stands, no packet is sent, and it is kept as not taken with
that as the reason, through the same place as a peer's refusal. So a direct room with a user there, which no one can unlink, still
takes its people's deletes. A write whose packet crosspond refuses for another reason (one past
its `max_packet`) is refused with it. A notice is sent with no `concerns`, which name accounts of this
network. What a user of another network writes here is never sent on.

A message of the protocol runs the peer's write here as its author, a user of the peer's network. It
is refused `unauthorized` from a user of any network but the one the room is linked to, so an
unlinked channel takes none. A post is kept under the id `chat:<link>:<its id there>` (`copy_id`),
which only chat writes. The peer names a message by `Named::Here(id)`, its id on the network the
write is sent to, or `Named::There(id)`, its id where the write was made; a message neither side
holds is `not_found`. Mentions are written in the receiver's terms: an
account of the sender is a foreign user of the sender's network, and a user of the receiver's
network is its own account. The room's rules and every check of the op it carries hold as for a
local write.

A linked channel's seats cross too, as the protocol's `seats { first, seated, risen }` with the cards
of the accounts seated in `about`. When an account of this network takes or leaves a seat in a
linked channel, chat sends one such write as that account. When the channel is linked, by an
account of this network, chat sends the first page of its seats as that account, marked `first`:
the accounts of this network seated there, at most crosspond's `MAX_PAGE` seats a page, its `told`
the start of `Op::SeatsDelivered { channel_id, account, after, delivery }` with `after` the page's
last account. The peer takes such a write only from the program filling `crosspond/messaging` there
(crosspond answers that, not the packet's own bytes): from a plain `Send`, which any account there
may write, it is refused, since who sits there is for the program filling that role to say. It seats each account of `seated` its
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
Only me). A pond room open already is its holder's from then on: linked to its peer, it is kept as it is
whoever sends the op again, a name its holder changed included, and one its holder unlinked is refused `unauthorized`,
naming the holder and the `Link` to ask them for. Only while the room's record is chat's, or it has none, is it brought to
that shape. CreateChannel refuses a `pond@<link>` id.

The two ways a pond room comes to be both go through it. crosspond's door welcome, `Op::Pond {
greeting, link }`, which chat takes only from crosspond, opens the room on the joined network and
posts `greeting` there as crosspond's account, so it crosses the link like any linked post, whether or
not the room was open already. `pond_welcome(greeting)` is the welcome's `op`, the link left for
crosspond to append. On the joining network the first write that arrives in the room opens it, and
only that link writes there from afar. The chat view lists a pond room like any room: whoever sits
there sees it.

### Direct rooms sealed between two networks

A direct room of two people takes nothing in the clear, so chat answers `SealedOnly { kind, id }` yes for
one, whichever networks the two are of, and conversations refuses a plain write there from either
side. A room with an agent stays plain. An account of another network counts as a person unless its card
says otherwise (`conversations_contract::foreign::is_a_person`).

Such a room's posts are MLS messages, and conversations' guide, "A person of another network", says how
its two groups work. chat's part (`src/sealing.rs`) is to carry them: `Op::News`,
which only conversations sends, goes as the protocol's `news`, and a post conversations keeps sealed goes as
`sealed` with its MLS message, read back with `MlsSealed`. Both are taken only from the program filling
`crosspond/messaging` there. An ask for keys goes whatever is known of the other network, as any write
does, and a network that cannot take it says so by refusing it. One thing alone is held against the link
first, by the asker and by the asked: that the other end takes changed cards (crosspond's `PeerReads`), since
a network that takes none never hears that a device was removed. What the other network refused comes back
as `Op::NewsDelivered`, which chat takes only from crosspond and hands to conversations as `NewsRefused`,
with why and whether that network had told it takes such news. `Query::SealsAcross { channel_id }`
answers what it has told: `Ready`, `Untold` or `Closed` for a closed link, and null for a room of one network.

### The wire and the files a write attaches

chat fills the protocol role `crosspond/messaging` beside `chat`, by implementing the trait
`Messaging` of `crates/protocols/messaging`: `post`, `notify`, `edit`, `delete`, `react`, `seats`,
`news` and `sealed`, each naming the room on the receiving network. A program that implements those
exchanges with chat, whatever else it is. A post or an edit also names each file it attaches by
its files path and snapshot here, its size and its chunks (sha256 and length), read from the file
object conversations holds for the message. Before sending, chat offers those chunks to the link
with crosspond's `Offer` for that role, and notes per message what it offered (`offered/`,
`offering/`). An offer stands while a message sent over that link attaches the chunk: chat sends
`Withdraw` once the last such message is deleted or edited to attach it no more, and, a page of
messages a block (`Op::WithdrawOffers`), once the room is unlinked or linked elsewhere. Serving a
chunk no longer held here is refused. chat sends with `protocol::send` (its `about` the accounts
mentioned), in the newest version both ends speak, or the oldest that has a word for the write where
none is known or that one has not.

chat takes a delivery through its entry (`Program::CROSSPOND`): an `Envelope` in a version chat
speaks runs as the protocol's message, and anything else from another network, an op of chat's own
among them, is refused. A write lands at once unless a file it attaches is not here yet or it names a message still waiting here (a
reply's thread root, or the message an edit, a delete or a reaction names). Such a write waits in
that message's line, behind the writes that came before it about the same message (the `arriving`
module); a write about any other message never waits on it. chat asks crosspond (`Request`, told
back as `Op::Fetched` with the link, which chat takes only from crosspond) for each chunk not held
here, once per link however many writes wait on it. From then until the write has landed or been
refused chat holds each chunk of its files that is here, one that just came and one that was here
already: the relay lets go of what it brought once a program holds it, and a file of another message
that had the same chunk may go meanwhile. When every chunk of a write's files is held,
chat puts the files in files here in one commit, each at /chat/ then the room, the message's id
here, a folder named by the file's identity there (its link, path and snapshot) and its name, so
two files of one name never share a path. The write lands with each attachment naming this
network's path and snapshot, then the next write in its line goes on. A file whose fetch failed, or
whose commit was refused, stays named as its sender named it, so a reader shows it missing. A fetch
holds only its own write and the writes naming that message, and ends at the latest as its link
closes.

Each message has copies of its own, also of a file another message here attaches: the network keeps
the bytes once, so nothing is fetched or kept twice, and no message's file goes with another's. chat
put these files, so chat takes them out. It keeps for each message which file there is which file
here, and whether the message named it when it was last written, as conversations told it
(`Op::Written`); a write chat cannot read, from a conversations newer than it, counts as naming them
all. A file goes once the message names it no more, since it was deleted or edited here
or there or its write was refused in the end, and no write still waiting about that message attaches
it. It goes in a commit of its own over the snapshot chat put it at, so files refuses to remove one
that somebody wrote over since, and that one stays. The copies carry no `source.message`, by which
conversations removes what a person's app put for a message: on a network whose files keep a root
for chat, only whoever put a file there may remove it, or a program its meta names to take it out.
These copies name none, since chat put them itself.

The packet a waiting write came in is not answered while the write waits: chat says so with
crosspond's `Later` as it puts the write in its line, and sends `Settle` once conversations took
the write or refused it. So the sender's network counts the write owed (`Owed` there) until it
stands here, and hears the refusal when it does not. The line goes on either way.

A write that uses what the version both ends speak lacks, such as a `Mark`, a `Block` or a message
added since, goes in the version that has it, for the other network to take or refuse.
