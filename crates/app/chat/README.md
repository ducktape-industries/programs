# chat

The `chat` program: channels, direct messages, threads, reactions and members. Its contract is
its row in the repository's README; `src/lib.rs` says how its files are laid out.

## Posting text

`Post { channel_id, message_id, text, thread }` posts as `PostMessage` does, with its blocks
parsed in chat from `text` by `parse_message`, the composer's own markdown (each line its own
paragraph, `<@N>` a mention). A writer with text in hand, an agent or a script, sends it as it is;
the posted message is the one `PostMessage` with `parse_message(text)` makes.

## Citation blocks

Message blocks can carry `Citations(Vec<Citation>)`; each citation has a stable `reference`
and an optional `source { title, url }`. Inline `Mark::Citation(reference)` spans display the
reference's reading-order number. The source block is last and contains only referenced
sources. Posting and editing normalize provider citation markers and `[^reference]` into
these spans. Repeated references share one entry. Missing source data stays unavailable;
a provider turn ID never becomes a guessed URL. Fenced and inline code remain literal.
Edits retain recorded sources for surviving reference identities and discard removed ones.
This uses the existing posting/editing permissions, without a source lookup or history rewrite.

## Folded detail

`Details { summary, blocks }` is a summary line drawn first and blocks folded under it until
the reader opens them: a report's result above it, its explanation folded. `parse_message` reads
it from a `<details>` line and a `</details>` line, the fold's label on a `<summary>…</summary>`
line right after the opening one (or on it); the lines between parse as a message's do, folds
nest, and an unclosed fold runs to the message's end. A fold without a summary is labelled
Details where it is drawn. Mentions, tags, links, quoted messages, citations and plain text read
the blocks a fold holds as they read the rest (`every_block`), and a message's citation sources
stay its last block. It is optional: a message without one reads as before.

## Threads

A reply's `thread` is its thread's root. Every op that names a thread (`PostMessage`, `Post`,
`Notify`, `NotifyWith`, `Take`, `Release`, `Break`) may name the root or any reply under it: a
reply's seq stands for its root, so a reply to a reply lands under the root, and the root counts
it once. The queries (`Thread`, `Busy`, `Holders`) take the root's seq.

`PostAlsoInChannel { channel_id, message_id, blocks, thread }` posts a reply the channel's
timeline shows too: one message, under its root in `Thread` and at its own seq in `Roots`, so an
edit, a delete or a reaction is the same in both. `PostSealedAlsoInChannel` is its sealed room's
twin. Anyone who may post in the room may send either. A row's `thread` alone does not say where it
is shown, so `InTimeline { channel_id, seqs }` answers which of `seqs` the timeline shows (its roots
and these replies), for a reader holding rows `MessagesAround` served.

## Clients

A post keeps the client its poster's frame names (`ctx.client()`: the signer's own word for the
software it signed with, such as `ducktape-app/0.1.0+437f749 (linux; cef)`), in `client/` by
channel and seq, and keeps none when the frame names none. `Clients { channel_id, seqs }` answers
each seq with its client or null; messages posted before clients were kept have none. It is for
showing, and for choosing what to show, never for deciding who may act.

## Members-only rooms

A room's post policy says who posts there: `Open` lets anyone, `MembersOnly` its owner and the
principals seated with `SetMembership`. `SetPostPolicy { channel_id, post_policy }` changes it after
`CreateChannel`, for whoever may rename the room, never a direct room. Going members-only ends the
holds of everyone it shuts out, in the same op, as an unseat does.
`Query::Seated { principal, channel_ids }` answers which of `channel_ids` the principal holds a
seat in, in the order asked, so a reader that lists its rooms learns its seats in one read. A
room's owner posts there seated or not, so whether someone may post is `ChannelRow::admits` with
what `Seated` says.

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
seats. In a room whose meta says `listed = involved` (forge's change rooms, board's job rooms)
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

## Room names

A network may name the rooms it keeps. `SetRoomNames { patterns }` sets the list: each pattern
is an exact name, or one where `*` stands for any run of characters (`draft/*`, `jobs/j-*`).
While the list holds a pattern, `CreateChannel`, `CreateChannelWithMeta` and `RenameChannel`
refuse `invalid_input` a name no pattern matches, and the refusal names the patterns. A direct
room, and a room whose id is a program's own (a `:` id such as `forge:<repo>:<n>`, which only
that program opens), is named by what opens it and never checked. The empty list, where every
network starts, takes any name, and a room already open keeps its name until it is renamed.
Only the validators' vote or an account holding chat's name (programs `Owner`) sets it.

## Message quotes

A linked quote is a Markdown quote containing only `[Quoted message](duck://<chain>/chat/<channel>/<seq>)`.
The destination stores the reference, not the source author or excerpt. A client resolves the
preview for its current reader; copying the reference never copies private source text.
`Quotes { sources, page }` resolves a page of distinct `(channel_id, seq)` references in one
query. It answers `Quoted` pairs, each with the reference and its message or `None` for a
missing, deleted or unreadable source. No limit asks for one source; explicit limits and
opaque cursors traverse the batch. The source set is part of the cursor scope. The caller may
be anyone; each source read follows the same Reader rules as other message reads, including
trusted `As` proxies. References never grant access, and quote composition never creates a thread.

## Who reads

A direct room (`dm-<a>-<b>`) reads only for its two peers:
`MessageById`, `ThreadAttention`, `Roots`, `MessagesAround`, `Thread`, `Members`, `Reactors`,
`Clients`, `InTimeline`, `Repliers`, `Wraps` and `Sealed` naming such a room are refused `unauthorized` for anyone else,
and `TextSearch` and `TagSearch` leave out every room their reader can't read (naming one is
refused). Every other room reads for anyone, a members-only one included: its post policy says
who posts, not who reads. Chat judges the query's origin, never a field the caller
fills: a signed key reads as the account the identity role says it acts as, or, for a reader key,
reads as (`identity::Query::ReadsAs`; a key on no account reads no direct room), a program as its own account, and the kernel every room. `viewer`
only marks `reacted_by_me`.

This is chat's query gate, not secrecy. A plain message's text travels in its signed frame and
sits in chat's state on every node, and a node's block, frame and state reads never ask chat. Only
a sealed room's posts (Sealed rooms, below) are ciphertext on chain.

`Query::As { reader, query }` asks one chat query, as its borsh bytes, for `reader`. Chat honours
it only from a program its params list: a borsh `Vec` of program ids, set with chat's Set by
whoever holds the name. From any other program
it reads as that program's own account, and from a signed key as that key's account. An `As`
inside an `As` is refused `invalid_input`. Harness asks every chat read it makes for an agent so,
its `network_query` and tool files' queries to chat included, so an agent's own `As` reaches chat
inside harness's and is refused.

Channel rows (`Channels`, `Channel`, `Names`, `Seated`) and each account's own lists (`Listening`,
`Notices`, `Watching`, `Chosen`, `ChosenBy`, `Followed`, `PostedIn`, `Unread`, `Busy`, `Holders`)
still answer anyone.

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

The program that makes a room that many accounts could follow but few take part in (board's job
rooms, forge's change rooms) sets `listed = involved`. Posting stays as the room's post policy says.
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

## Attachments

An `Attachment` block names a file of files by `path` and `snapshot`, and files lets a
snapshot's objects go once the path gets a newer commit. So as a message is posted or edited,
chat asks files (`Stat` at that snapshot) for each attachment it newly names and holds the file
object and its chunks on a line of the message's, noting them under `attached/`; an edit that
drops the attachment, or deleting the message, lets go of them. One files can no longer name
posts as before with nothing held. `Query::Attached { path, snapshot }` answers the held file
object, or null, so a view reads the file by blob whatever files has let go since. Posters send
the same blocks.

## Custom emoji

The network keeps one set of custom emoji: `:name:` names a picture blob. `AddEmoji { name,
image }` adds one, for anyone: a name is lowercase letters, digits, `_` and `-`, and names one
emoji, so a name already there is refused `already_exists`. `image` is a blob the network holds
(a view puts it through blobs first, as an attachment is). The emoji's row is its adder's, of the kind `chat.emoji`, so `RemoveEmoji {
name }` is whoever added it, or whom that row's ownership names. `Query::Emojis { page }` lists
the set by name: name, image, added_by and added_at.

A reaction with one is the text `:name:`, and so is message text. `AddReaction` takes one form:
a fully-qualified Unicode emoji (`src/emoji.rs`) or a custom emoji the network holds as
`:name:`; a held emoji's bare name is taken as `:name:`, and anything else is refused
`invalid_input` saying the form (a sealed room still takes only Unicode's). `RemoveReaction`
takes back a reaction its sender holds, named as it reads, or in that same form, so one whose
emoji was removed can still be taken back. A write from a linked network's peer keeps that
network's form. `FoldReactions { after, limit }`, anyone's to send, folds each reaction kept
under a held emoji's bare name, from before this rule, into its `:name:` (counts, reactors and
attribution move with it), and walks on by itself a run a block until the last. It leaves a
linked room's reactions as they are, since its peer keeps them in its own form.
A view draws the picture where a name has one, so a removed emoji reads as `:name:` again, and a
linked channel's peer on another network sees the text.

## Deleted threads

A root's `reply_count` is its thread's live replies: a reply's delete lowers it. `MsgRow::stands`
says whether a row still shows, live or a tombstone holding a live reply, and the chat view lists
only standing rows. `CountReplies { after, limit }`, anyone's to send, sets each root kept from
before that rule to its live replies, and walks on by itself a run a block until the last.

## Names

`Query::Names { ids }` answers the name of each room `ids` names, as `(id, name)` in the order
asked, and nothing else of the room (no meta, no head): a reader that holds room ids (harness's
conversations name their place as `chat/<channel>`) names them in one read. An id no room has is
left out.

## Search

`Query::TextSearch { text, viewer, channel_id, page }` answers one page of the messages holding
every whitespace-separated term of `text`, newest first, in one channel or all; `next` resumes it.
Text is NFC and case folded, and a word is a run of letters and digits, or one character that is
no letter, digit, whitespace or ASCII punctuation (an emoji, a symbol). Each word of a term is a
whole word of the message, but the last word of the last term may be the start of one (`fer` finds
`ferry`, as a search box reads what is typed so far), and the message holds each term as typed
(`j-371` needs its hyphen). A letter of a script written without spaces is kept a pair of
characters at a time, so a word is found wherever it stands in the text (`北京` in `我们明天去北京`),
and a single character as the start of a pair. Which letters those are is UAX #14's: the
line-break classes ID, CJ, NS, SA, H2, H3, JL, JV, JT, AK, AS and AP (Chinese, Japanese, Korean,
Yi, Thai, Lao, Khmer, Myanmar, Tai Tham, Javanese, Balinese and the rest), and those scripts' own
marks (CM, VI, VF of a script whose letters are mostly in those classes). A shared mark (a joiner,
U+0345) is a letter or not as it is anywhere else. No character's class depends on its neighbours,
so a term cuts the same way as the same text inside a message. `src/unspaced.rs` holds them as
LineBreak-17.0.0.txt and Scripts-17.0.0.txt give them; `tables/unspaced.py` makes that file
from later ones. A term with no word in it (`->`) is refused. `Query::TagSearch` pages the
messages whose `#tags` hold a tag the same way.

Both read chat's word index (`word/`: each word of a message's text, and each of its tags as
`#<label>`, keyed newest first; `room-word/`: the same, room by room), kept as a message is posted,
edited or deleted, so a search reads the places its words are at and the messages there, never
chat's other messages, and a search in one room never reads another room's. A search reads no
sealed room and no room its viewer may not read, as the walk does. Several words are
joined by moving each word to the furthest place any of them is at, so a common word costs what the
rarest one holds. A search with only the start of a word reads each word that starts so: `f` costs
more than `fer`.

A chat that kept messages before it kept the index walks every message for a search, as before,
until `Op::IndexText { after, limit }` has indexed them: a run indexes the next `limit` messages
after `after` (null: the first), returns where the next run starts and books it for the next
block, until the last, which marks the index built (`index-built`). Anyone may send it; once the index
is built it does nothing. It writes
each message's words as the message stands, so posts, edits and deletes meanwhile, and two walks at
once, leave the index as it would be had chat always kept it. A chat that starts empty keeps its
index from its first message.

Harness's `chat_search` tool reads `TextSearch` and shows each hit through `search_terms`, `sentences_holding` (the sentences of
its text that hold a term, a sentence ending at `.`, `?` or `!` before whitespace) and
`around_matches` (the bytes on each side of each match, overlapping windows joined), so a search
answers what it found rather than whole messages.

## Public answers and explicit holds

Human typing is an offchain live track owned by the current view. Agent answers
come from harness public Activity. Neither creates chat draft rows or draft ops.
See Offchain typing permissions below for transport authorization.

`Take` explicitly holds a channel foot or thread root where its sender may post.
Only another explicit hold makes that place busy; typing never takes a hold or
blocks posting. Taking your own hold is idempotent. A hold ends on its holder's
post in that place, `Release`, authorized `Break`, or loss of posting permission
through archiving, membership or post-policy changes. No hold expires on time.

`Busy` returns another principal's explicit hold; `Holders` pages the holds in
that exact place. Each `Holder` carries `Holding::Lease` and its starting height.
`WatchPlaces` sends `deliver ++ borsh(PlaceEvent::Cleared)` when a hold ends.
An empty deliver removes the watcher. A watcher rereads Busy after notification.
`Migrate { height, first, last }` moves each watcher the programs role renamed
by `height` to its new id, keeping a watch the new id set since; anyone may run it.

## Each reader's own lists

chat keeps no reader's order of their lists: chat-view keeps it on the device. `SetRoomOrder`
(op tag 23) and `RoomOrder` (query and reply tag 20) are retired, their tags refused.

`Query::PostedIn { account, page }` answers the channels an account wrote in the timeline of, kept
as each post is noted (beside `Followed`'s room seq): a post adds its room whenever the author's
list misses it. The rooms written in before chat kept the list are added by
`Op::FillPostedIn { after, limit }`, which reads the first post chat keeps of each (room, author)
pair (`posted/`): a run reads the next `limit` pairs after `after` (null: the first), adds each
author account's room its list misses, returns where the next run starts and books it for the next
block, until the last, which marks the list filled (`posted-in-filled`): a run after that does
nothing. Anyone may send it, and running it again adds nothing.

Each account saves messages for itself. `Op::SaveMessage { channel_id, seq, saved }` saves the
message for the sender's account, or takes it back out (`saved: false`): any account may, for
itself only. Saving one already saved, or unsaving one not saved, does nothing; a message chat does
not hold is refused. `Query::Saved { account, page }` answers that account's saved messages, newest
saved first, each with when it was saved (`SavedMessage`); a deleted message stays as its tombstone,
and one in a direct room its reader is no peer of is left out. `Query::SavedIn { account,
channel_id, page }` answers the seqs of the room's messages the account saved, in seq order, for the
marks the room shows; a direct room answers only its peers. Chat's Inbox reads `Saved` for its Saved tab.

## What is meant for a reader

`notice::why` says whether a message is meant for an account, and why: it is in a direct room of
theirs, mentions them, replies in a thread they are in (they wrote its root, replied, or were
mentioned there before it), or is in the timeline of a room they listen to. What they chose for
the room goes over it, one of three levels: All (`Listen`) is every message; Mentions, the default
(`SetNotices` with `Mentions` or none), is their mentions, room mentions that reach a room they
sit in or listen to (`Query::Followed`), direct rooms and threads they are in; Off is nothing.
chat-view's notifier tells by it.

`Query::Concerned { channel_id, after, page }` names, a page at a time, the accounts the messages
after `after` in a room may concern: a direct room's two peers; else each new message's mentions
and the accounts its notices concern, each replied thread's root author, mentions and
participants, the room's listeners, and for a message that calls the room's people its members. It holds every account `notice::why` could say yes for, so a
notifier that tells many accounts at once reads each room once and asks `why` only for those.

`Query::Unread { account, rooms }` counts by it: for each `(channel_id, since)`, the messages after
`since` meant for `account`, answered as `UnreadCount { channel_id, to, meant }` in the order asked,
`to` being the room's head it counted to (a room no channel has counts nothing). The cursors are the
reader's own (chat-view keeps them on the device), so it names them. It answers a count, not the
messages, so a reader's badge costs one small read however much it left unread.

`Query::ReadCounts { account, rooms }` accepts `(channel_id, ReadPosition)` pairs. A position
keeps its legacy baseline, a separate timeline cursor and per-thread cursors; advancing the
timeline does not read replies. It returns `ReadCount { channel_id, to, unread, meant }` for each supplied room its caller may read, in order. `unread` excludes deleted and own messages;
`meant` also applies the same involvement and notice choices as `Unread`. A room the caller
may not read (another pair's direct room) is left out rather than refusing the rest; naming
`account` grants no access.
The old `Unread` query and reply remain unchanged.

`Query::Unreads { account, rooms, rows, page }` takes the same pairs and answers which places hold
what `ReadCounts` counts: one `UnreadPlace { channel_id, thread, root, unread, meant, first, newest,
rows }` for each room timeline (`thread` none) and each thread (`thread` its root's seq, `root` that
message) with an unread message. A page holds at most `page.limit` unread messages: it walks the
rooms from the one with the newest message, and each room from its head down, and stops once it
holds that many. Neither query walks the stored rows between `since` and the head: each finds a
room's unread seqs from keys alone (the timeline's roots above its cursor, each thread answered
after `since` and its replies above that thread's cursor) and reads only those rows, so what
both cost follows the unread messages and the threads active since `since`, never the read
history below them. A place that a page boundary cuts comes again on the next page with
its older part: `unread` and `meant` count the place's messages on this page, by the one rule
`ReadCounts` counts by, so a room's places across the pages add up to its count. `first` is the
oldest unread seq on the page, where opening the place lands; `rows` are its newest `rows` unread
messages on the page, oldest first. A room its reader may not read is left out, as `ReadCounts` and a search
leave it out.

`Query::ForMe { account, rooms, rows, page }` is `Unreads` with only the messages `meant` counts:
the same walk and places, but a page holds at most `page.limit` meant messages, and each place's
`unread`, `meant`, `first` and `rows` are of those alone, so a room busy with posts that do not
call the reader fills no page. No view reads it now: chat's Inbox reads `Asks`.

## Room mentions

A typed `@channel`, `@all`, `@here` or `@agents`, as a post or an edit resolves typed names and
before any account's name, is stored as `Mark::RoomMention(RoomMention)`, never as an account's
mention, so it is no tag in harness's one-agent wake rule. `@channel` and `@all` call every person
in the room: `notice::why` answers `Why::RoomMention` for an account that listens to the room or
is in it (`Followed::room`, from when it came in), in a thread as well, unless it turned the room
`Off`; a cut to `Mentions` keeps it. `@here` calls the same people only while they are in the app
as it arrives: `why`'s `reader_in_app` says so, chat-view's notifier passes it for what arrives
while the app at the screen runs, a host that tells many accounts (`crates/pushd`) never does, and
a count (`Unread`, `ReadCounts` and the queries built on them), which can't tell, counts it as
`@channel`. `@agents` calls no person: a top-level post with it relates each agent (a program
account) that listens to the room, holds a seat there or owns it, and relates to it in no other
way, as `agents` (`attributed::AGENTS`), and harness wakes every agent such a post from a person
reaches, each once (harness README). `Query::Concerned` names the room's members for a message
that calls its people, in a thread as well.

## Who hears a room

Each account chooses what a room tells it, one level of three: All, every message (`Listen`);
Mentions, chat's default (`SetNotices` with `Mentions` or none); or Off (`SetNotices` with `Off`).
The two ops write one choice, and each takes the other off; listening in a room open to every
poster joins it, and leaving a room clears the choice. An account's manager in identity chooses for it, or for several accounts at once, with
`ChooseForMany { accounts, channel_id, listening, notices }`: one choice for every account named, each the sender or one it manages, all written or none; a
choice both listening and cut is refused. `Query::Chosen` reads one account's choice for a room,
and `Query::ChosenBy { channel_id, accounts }` several in one read, in the order asked. chat-view's
room details offer the reader's own choice, then a row for each active agent the reader manages
(and one for all of them), read with `ChosenBy` and written with `ChooseForMany`.

## Asks

An ask is a question put to accounts (`chat::asking`): open, or with two to four options, one of them
perhaps the default its asker goes on with. It is an ordinary message; the ops on asks are `DismissAsk` and `CloseAsk`.
An open ask names no options and draws no italic line; options with no bold label have no default. `asking::blocks` writes it in blocks every reader already shows: a first line that mentions whom
it asks, the question in bold and `#ask`; one numbered line per option (`N. label`, then
` — detail` when it has one), the default's label alone in bold; and an italic line saying what goes
ahead unless someone picks. A reader that draws no buttons shows it as text, and an answer is a
reply in its thread, typed or pressed. `asking::read` finds an ask in any message of that form, one
typed by hand included, and `asking::answer` reads a reply's words as an option: its label, case
folded, or its number. `asking::check` refuses what `read` could not read back. chat-view draws
an ask put to its reader as buttons, one per option and Other, and its answer once given.

`Query::Repliers { channel_id, roots }` answers, for each root asked and in the order asked, the
first reply each account wrote in its thread that is no notice, in reply order (a deleted one included, marked
deleted), so a reader learns who has answered which asks, and in what words, in one read.

chat keeps which asks are still open for each account they are put to (`OPEN_ASKS`, and per thread
the time its oldest open ask was put, `ASK_THREADS` and `WAITING_SINCE`, all written by the op that
posts, edits or deletes a message). An ask is open for an account it names, in a room that account
may post in, from when it is posted, or edited to name them, until they reply in its thread with
anything but a notice or an ask back to its asker: one reply answers every ask of theirs in the
thread. `DismissAsk { channel_id, seq }`, any account's for itself, closes one ask open for its
sender without a reply: nothing is posted and `ANSWERS` notes nothing; a message chat does not
hold is refused, and an ask not open for the sender is left as it is. `CloseAsk { channel_id, seq }` is its asker's: it closes the ask for every account it names, as when
its answer reached the asker somewhere other than its thread. Whoever may edit the message may send
it (its author, or whom its access list names); nothing is posted, `ANSWERS` notes nothing, a message
chat does not hold is refused, and an ask open for no one is left as it is. An ask in a reply belongs to its root's thread. Reading it leaves it open; deleting it, or
editing them or `#ask` out of it, closes it. `Query::Asks { account, rows, page }` answers one
`AskPlace { channel_id, thread, root, asks, since, rows }` per asking thread, the one waiting
longest first, a page at a time read straight off `WAITING_SINCE`: `asks` the open asks put to
`account` there, oldest first, `since` when the oldest was put, and `rows` the thread's newest
`rows` replies after it. A room its reader may not read, or `account` may not post in (archived, or
members only and `account` unseated), is left out; an archived room's asks come back with the room.
Asks posted before the index was kept are not in it.

chat also keeps, for each account, every reply of theirs that answered asks put to them
(`ANSWERS`, by the account and the reply's time, newest first): the reply that closes asks, as
above, notes them there. `Query::Answered { account, page }` answers one
`Answer { channel_id, thread, root, asks, answer }` per such reply, the newest answer first, a page
at a time read straight off `ANSWERS`: `asks` the asks it answered and `answer` the reply. A room
its reader may not read is left out; an archived room's answers stay. `FillAnswered { after,
limit }`, anyone's to send, notes the asks answered before chat kept them: it reads the next
`limit` messages after `after`, and for each ask among them and each account it names that is not
its asker and no longer holds it open, notes the first reply that account wrote after it in its
thread that is no notice and asks its asker nothing back. It walks on by itself a run a block until
the last, and running it again notes nothing new.

## Notices

A module's status line (a pod ended, a check failed, a change merged) is a notice: `Notify {
channel_id, message_id, thread, notice }` posts a message whose one block is `Block::Notice(Notice
{ kind, group, subject, link, status, detail, concerns })`, where the room lets the sender post, as
`PostMessage` does. Only `Notify` and `NotifyWith` write one: `PostMessage`, `Post` and
`EditMessage` refuse a `Notice` block, and a notice is never edited. A later state of the same thing
(a run's start, then its end) is the next notice under the same `group`.

`NotifyWith { …, by, text }` is `Notify` with what a person wrote under the line and who acted.
`text`, when it holds anything, is markdown as `Post` takes it (`parse_message`), written as the
blocks after the notice's own, so a line whose event has words of its own (a review's body and line
comments) shows them under it. A notice is a message whose first block is the `Notice`
(`MsgRow::notice`), and a mention in its text tells no one, since a notice is told only to its
`concerns`. `by`, when given, names who did what the line reports (a review, a merge), a
`Principal`, an account that exists, never `Root`: `by` follows the line's thread as if it had
replied there, so the replies under the line reach it by the thread rule (`Why::Thread`,
attribution's `THREAD`), while the line itself is told only to `concerns`, which leaves out whoever
acted. It reaches no one a mention in a reply could not, so it is allowed wherever `Notify` is.
`NotifyBy` (tag 32) is retired: `NotifyWith` with `text: null` does what it did.

chat tells attribution each reaction as an object of its own, kind `reaction`
(`attributed::REACTION`), one for each message, emoji and reacting account (`reaction_id`): it
relates the message's author for `REACTION`, with the borsh of `Reacted { message_id, emoji }` as
its detail, and taking the reaction back, or deleting the message, withdraws it. A reaction on
one's own message, or on a message no account wrote, relates no one, and a network with no
attribution seated takes the reaction all the same. harness delivers it to an
agent only when it ends a message wait, as that wait's wake; otherwise the agent never hears it.

chat tells attribution a notice only for the accounts in `concerns` (`attributed::NOTICE`) and for
a wait watching the room (`WATCH`), never for the room's listeners, a mention or a thread's
participants, so harness wakes the agents it concerns and nobody else. `notice::why`
(`Why::Notice`) and `Query::Unread` count it only for the accounts it concerns, unless they turned
the room `Off`; a cut to `Mentions` keeps it. The notice's own text (`notice_text`) is one line:
the subject, the status word, the detail and the link, and a row's `text` follows it with its
body's. chat-view draws the notice as one quiet line: a mark in the status's tone, the subject (a
link when it has one), the status, the detail, and whom it is for, with its body under it as any
message's blocks are drawn.

A notice's `link` is either a whole link (`duck://…`, `https://…`) or a path on the reader's own
chain, `<program>/<tail…>` (`ducklink::path`), which is how a program links, since it can't name
its network's chain. A reader puts its own session's chain in front (`ducklink::on_chain`) and
never takes a chain from the path, so a path can't point at another network.

## Users of other networks

A user of a linked network is an account of this network's identity: identity issues it for the
link and their account there (`identity::Op::Foreign`, a number at or above `identity::FOREIGN`,
`Kind::Foreign { link, account }`, named as they are named there), and crosspond runs each packet
of theirs as it. chat takes from such an account only `FromPeer`, sent by crosspond and only into a
channel linked over the link the account came over (`Peer.link`), and refuses every other op from
them `unauthorized`, so they write only in a channel linked to their network. There a room takes
them as it takes any account: an open room lets them post, a members-only room once its owner
seats them with `SetMembership`, and a message they post is theirs, so they edit and delete it and
the room's owner deletes it. A local write names a user of another network only in a linked
channel: a post or an edit whose blocks mention one, typed or marked, and a `SetMembership` that
seats one, are refused `unauthorized` in any other channel. Their names are identity's, and
chat-view and harness write them `name@link`, with the name crosspond holds for the link.

A typed `@18@network` is the account identity issued for account 18 of the network linked under
that name, and `@chief@network` the one account identity issued under that name over that link, if
exactly one; a network name that no link or several links hold, or a name no account or several
hold, stays text. The network is this one's own name (`Env.chain_id`) for this network's accounts:
`@18@net` is `<@18>` here. The stored span is the mention of the account here, `<@N>`.

## Linked channels

`Op::Link { channel_id, peer }` links a channel to its peer, a channel on a network crosspond links
this one to (`Peer { network, channel_id }`), and `peer: null` unlinks it. Whoever may rename the
channel links it, never a direct room, and only to a link crosspond holds open. Each side's owner
links their own side. `Query::Peer { channel_id }` answers it.

Every post, notice, edit, delete and reaction an account of this network makes in a linked channel
is sent to the peer as one packet: crosspond's `SendFor { to, port: "chat", op, account, told }`,
`op` being `Op::FromPeer { channel_id: <the peer's>, write }`. A post's or notice's `told` is the
start of `Op::Delivered { channel_id, message_id, delivery }` for it: chat keeps the message
`Owed`, and once the peer's ack lands crosspond sends that op back with the packet's `Delivery`
appended, which chat takes only from crosspond and keeps as `Delivered` or `Refused` with the
peer's reason. `Query::Deliveries { channel_id, message_ids }` answers each one's state; an id
never sent to a peer is left out. A write whose packet crosspond refuses
(a closed link, a packet past its `max_packet`) is refused with it, so a message stands here only
when its packet is committed. A notice is sent with no `concerns`, which name accounts of this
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

### Pond rooms

Each link another network joined here over has one room of its own, `pond@<link>`
(`pond_channel_id`), linked to `pond@<their link>` there and open to every poster (eddy j-899:6/8/9:
one room per linked network). crosspond's door welcome opens it: `Op::Pond { greeting, link }`,
which chat takes only from crosspond, opens the room named `pond/<network>` and posts `greeting`
there as crosspond's account, so it crosses the link like any linked post; a pond room open already
is left as it is. `pond_welcome(greeting)` is the welcome's `op`, the link left for crosspond to
append. On the joining network the room opens, owned by no account, on the first write that arrives
in it, and only that link writes there from afar. The chat view leaves pond rooms out of its lists.

The packet's `op` is the receiver's encoding of `Op::FromPeer`, so both networks must run a chat
whose `FromPeer` tag and `PeerWrite` shapes match, `Block`, `Notice` and `Mark` within them. `Link`
is tag 33 and `FromPeer` tag 34, written in the enum so an op another change adds never moves them
(`src/tests/tags.rs`). A variant one side lacks, such as a `Mark` or `Block` appended on one network
only, makes that side refuse the packet: the write stands where it was made and is missing on the
other side.

## Sealed rooms

A direct room between two people, or a members-only room of people, can be sealed, so what its readers write is ciphertext on chain and in every block (J-377, J-389, J-900). chat does no crypto. It keeps opaque bytes and checks the bookkeeping, and each device seals and opens with the `seal` crate (`crates/lib/seal`). Participation still shows: who posts, when, how much, reactions and thread shape.

**Device keys.** `PublishDeviceKey { key, sig }` records a 32-byte X25519 public key for the sender's account under the signing key that sent the frame. It's refused unless identity says that signing key acts as the sender's account, and unless that account is a person (identity's `Profile` kind is `User`): a conversation with an agent is never sealed. `sig` is that signing key's signature over `device_statement(program, chain_id, account, key)` under the namespace `VIEW_SIGN` = `ducktape/view-sign/v1`, in the scheme identity's `Get` holds for the key. Both come from `program::view_sign`, the namespace a view's `key.sign` signs under and the statement it signs: `device_statement` is `view_sign::statement(program, DEVICE_PURPOSE, device_message(chain_id, account, key))`, that is borsh(the id chat runs under, `env.program`, `DEVICE_PURPOSE` = `"seal-device/v1"`, the message). The host frames a view's `key.sign` with the id of the program the view belongs to, so chat's view signs under chat's own id, a renamed `owner/name` id too, and that message is borsh(the network's chain id, the account, the key), the chain id being `env.chain_id`, the network's name every frame carries, not the salted `<label>#<salt>` a view's session names. chat checks it with the kernel's verify, the check a frame's proof passes, so `sig` takes a frame proof's form: 64 bytes or an SSHSIG blob for Ed25519, `personal_sign` for secp256k1, the WebAuthn assertion envelope for a passkey. A sig that doesn't sign exactly this account, network and key is refused `invalid_input`, so a network can't add a device to its own user's directory. A key names one device in chat: a key any row holds, retired ones too, is refused `already_exists`, except the same account and signer publishing it again, which does nothing. A signer may hold several keys, one per view that keeps a secret store. A device key is live while its row stands and identity still maps its signing key to its account, so removing a signing key in identity retires every device key it published, with no chat op. `RetireDeviceKey { key }` retires one by hand. An account holds at most `KEYS_PER_ACCOUNT` = 72,314 keys: both members' wraps of one room (`DEVICE_WRAP_BYTES` = 116 borsh bytes each) must fit one frame of `abi::BLOCK_BYTES`, so the bound is `BLOCK_BYTES / (2 × 116) − 1`. A key that is dead in identity counts until it's retired. A sealed members-only room's readers together hold at most `DEVICES_PER_ROOM` = 2 × `KEYS_PER_ACCOUNT` keys, what a direct room's two members fit, so one rekey's wraps always fit one frame: a reader publishing a key past it, or a seat that would take the room past it, is refused `wrong_state`. `Query::DeviceKeys { accounts }` answers the live keys, each with its signer, scheme, sig and `framed_under`, the program id chat ran under when it took the key: another network checks a device by verifying `sig` itself over the statement framed under that id, without trusting this one, and a later rename of chat doesn't change what an old sig signed. It's derived from identity at read time and moves with identity's blocks, not chat's, so ask it fresh before acting on it.

**Sealing.** `Seal { channel_id, wraps }` seals a room at epoch 0: a direct room, whose readers are its two members, or a members-only room, whose readers are its owner and every seated account. An open room is refused `invalid_input`, since anyone reads it. A reader who may post sends it, once, and it's never undone. Every reader must be a person (identity kind `User`): a room with an agent runs on the network and is never sealed. In a direct room each member must have a live device; in any room the sender must, so a device holds the key. The wraps must cover exactly the readers' live devices, each once.

**Readers.** A sealed members-only room's readers follow its seats. `SetMembership` seats only a person there, within the device budget above; the new reader starts with no wrap, and a reader's device wraps it in (`Wrap`), every epoch, so it reads the history. Unseating a reader other than the owner makes the wraps it holds at the current epoch stale: posts are refused "rekey first" until a `Rekey` installs the next epoch for the remaining readers' devices alone, so nothing posted after it opens on the removed reader's devices. What it could open before stays open to it. A wrap is the room's epoch key sealed to one device (`DeviceWrap { device, wrapped }`, `seal::wrap`'s 80 bytes).

**What a sealed room takes.** Its own ops (`PostSealed`, `Rekey`, `Wrap`, `Unopenable`) and the ops that carry no text: reactions, `DeleteMessage`, membership and archiving, `Take`/`Release`/`Break`, `Listen`, `SetNotices`, `Watch` and `ChooseForMany`. `AddReaction` there takes only a fully-qualified emoji from Unicode's `emoji-test.txt` (`src/emoji.rs`). A sealed members-only room also takes `RenameChannel`, `SetChannelMeta` and `RemoveChannelMeta`: its name, description and rules stay public room metadata, as its name was when it was made, and only its messages are sealed. Every other op that carries text (`PostMessage`, `Post`, `EditMessage`, `Notify`, `NotifyWith`, `SetPostPolicy`, `Link`, `FromPeer`, and the meta ops and `RenameChannel` in a direct room) is refused `wrong_state`. `sealed::admitted` classes every op in one exhaustive match, so an op added later has to be classed on purpose.

**Posting.** `PostSealed { channel_id, message_id, thread, epoch, nonce, ct }` posts a message whose `ct` is the borsh of its `Vec<Block>`, sealed under the epoch key with XChaCha20-Poly1305. Its AAD binds the room, the message id, the epoch and the author's account. `epoch` must be the room's current one exactly. While any device wrapped at the current epoch is no longer live, or no longer a reader's, the post is refused `wrong_state` "rekey first". `Rekey { channel_id, epoch, wraps }` installs `current + 1`, with wraps covering exactly the readers' live devices that hold the current epoch. A device new to the room never enters through a rekey.

**New devices.** `Wrap { channel_id, wraps: [EpochWrap { epoch, device, wrapped }] }` gives a live member device the key of any epoch the room has reached. The device's own account wraps it, and another reader may only once the device's account has no live device holding a good wrap at the current epoch (every device lost, or a reader just seated). A later wrap replaces an earlier one. A device's first wrap in the room, meaning no wrap of it there before, posts a notice, `chat:device:<room>:<device hex>`: "<account> added a device; it can read this conversation's history". The devices `Seal` wrapped are no new devices. `Unopenable { channel_id, epoch, device }`, signed by the key that published `device`, marks a wrap that doesn't open, and a later wrap clears the mark.

**Reading.** Every existing read shows a sealed post as one paragraph, `chat::SEALED` ("🔒 Sealed message"), so an older reader sees that line. `Sealed { channel_id, seqs }` answers each post's author, message id, epoch, nonce and ciphertext, `Wraps { channel_id, devices }` those devices' wraps, and `Sealing { channel_ids }` each sealed room's current epoch. `TextSearch` and `TagSearch` leave sealed rooms out, history from before the seal included. Deleting a sealed post drops its ciphertext.

What came before `Seal` stays plaintext in every block anyone kept.

The protocol that replaces this scheme, MLS (RFC 9420) with chat as its Delivery Service, is
specified and not yet built: [docs/sealed-rooms.md](../../../docs/sealed-rooms.md).

## Repository overview

the reference app program: `chat` is one crate whose types, rules and `Chat` program are
always built (native, tested over `MockHost`), and whose wasm exports sit behind its
`program` feature. `chat-view` links `chat` with the feature off: the types, no host
import, no program export. A mention is a span marked `Mark::Mention`: picking an
account in the composer writes `<@n>`, and chat itself, as a message is posted or
edited, turns a typed `@name` into the same span when exactly one account holds that
name (the identity role's profiles, compared after NFC and lowercasing). A typed name is
an `@` at the start of a word (not after a letter, a digit, `-`, `_`, `.` or `@`)
followed by letters, digits, `-`, `_` and `.`, less any trailing `.`, so `@chief,` and
`@chief.` name `chief`; it is read in paragraph and quote text, never in code or a link.
A name that no account or several hold stays text, and a name with any other character
(a space) is picked, not typed. Chat tells attribution (`chat::attributed`) each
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
Explicit `Take`, `Release`, `Break`, `Busy`, `Holders` and `WatchPlaces` remain
separate from typing (see "Public answers and explicit holds"). A module's status line is a notice
(`Notify`, open to whoever may post in the room): a message of one `Block::Notice`
(kind, group, subject, link, status, detail, concerns), never edited and refused as a
block of any other message; chat tells attribution of it only the accounts it concerns
(`NOTICE`) and a wait watching the room, never its listeners, `Unread` counts it only
for those it concerns, and chat-view draws it as one quiet line ([chat's
README](README.md), "Notices"). A user of a linked network is an account identity issues
them (`Kind::Foreign`): they post, are seated, own their messages and are mentioned as an
account is; a typed `@18@network` or `@name@network` resolves through crosspond's link
names and identity, and chat-view and harness name them `name@link`. A channel linked to
its peer on another network (`Link`, by whoever may rename it, never a direct room, only to
a link crosspond holds open) sends every post, notice, edit, delete and reaction an account
of this network makes there to the peer through crosspond's `SendFor`, as `FromPeer`, which
chat takes only from crosspond running an account of the link the channel is linked over,
and runs as that author under the room's rules; what arrives from another network is never
sent on. `Peer` answers anyone
([chat's README](README.md), "Users of other networks", "Linked channels")

## Offchain typing permissions

`PrepareLive { channel_id }` may be submitted by anyone. It refreshes the room’s
wildcard grant, its owner’s grant and the caller’s grant if they are a member;
it does not join, listen, mark seen or store typing content. A waiting live view
submits it to establish permissions for an existing room or after reconnect.
Room creation, post-policy/archive changes, membership changes and sealing keep
these grants in sync. Live readers follow chat’s read policy; publishing also
requires post permission and an unsealed room. A removed member’s override is
revoked so the current wildcard policy applies. The shared `typing_room` function
maps any channel ID to `typing/<SHA-256 hex>`, within the existing live namespace
bound without imposing a channel-ID limit. Publishers use `typing/{account}/*`;
readers watch `typing/*`. Only generic live permission rows persist, never draft
content or presence. The view uses these tracks for human typing; no onchain Drafting caller remains.

Drafting and Undraft op tags 21 and 22, Drafts query/reply tag 18 are retired and remain reserved. Holding::Draft retains tag 1 for old bytes, but no operation stores or emits it.

## Link previews

`LinkPreviews { paths, page }` returns `LinkPreviews(PageResponse<(Vec<String>, Option<String>)>)`.
Each path is the decoded tail of a link addressed to this program. Paths are sorted and
deduplicated; an omitted limit returns one reference, and `next` resumes the same batch.
A missing or unsupported target returns no label. Labels are plain text for the current
reader, not content to copy into a post. Queries are available to anyone.
Chat accepts `[channel, seq]` message paths and applies the same reader checks as other message reads. Deleted or unreadable messages have no label.

`LinkPreview { path, lines }` returns `LinkPreview(Option<program::preview::Preview>)`: what a
reader shows of one link to this program when it previews it, under the same reader checks. A
`[channel, seq]` message gives its room, author and at most `lines` of its first lines as
words; a `[channel]` room its name; null for a missing, deleted or unreadable target.
