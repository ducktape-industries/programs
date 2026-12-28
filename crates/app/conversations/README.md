# conversations

The `ducktape-industries/conversations` program: the conversation of any resource a program
registers as discussable (a chat room, a files folder, a page, a forge change), each at an
address (the resource, and a thread in it by its root message), with its messages, threads,
reactions, notices, follows, reads and sealing. Who reads and posts in a resource is its
program's to say; conversations asks it and keeps no rule of its own. Its contract is
`contract/src/lib.rs`: each op and query, with what it does and who may send it.

## Resources and their programs

A program makes its resources discussable with `Register { hooks }`, sent as itself: the tags of
its own queries and ops conversations calls. `discussable` answers a resource's `Access` (who
reads, who posts, whether it is moving) as its conversation opens and whenever the program
`Retell`s it; `may_post` answers one sender for a resource that asks; `RegisterWritten`
names the op the program takes for each write that lands (a post, an edit, a delete, a reaction) as a `Written`: which
message and whose, with what was done and its blocks each in an `Open`, so a block or a kind of write added here never
makes a program built before refuse the post (`told`, its form with the blocks bare, is what a program that has not
registered `written` still hears); `link` maps a
link's tail to the resource it names and, for a message, its seq (a `Linked { kind, id, seq }`), which `Query::Linked { link }` brokers for a
whole link of this network beside a link in conversations' own form, by resource alone;
`Query::LinkedAt { link }` answers the place the link names, its part included: a message's is the discussion it
was said in (`discussion.rs`: its thread, else the place itself where the program uses no threads), so it is the place an answer
to it is announced at. Anyone may ask either: like the announcement of a post, it says where a message is and never what it says. `label` answers a resource's title and link path,
which `Query::Label { resource }` brokers for readers such as harness.
For this program's own `message` kind (the object attribution's changes name, by message id) it
answers the title of the message's conversation and `link::path` of its place and seq; `hand` names the query
and op a program hands its old messages over through (below). A resource whose program
registered nothing takes no post. `Delete` is its author's, whoever operates the network's (identity's
`Operates`) for any message, or the resource's program's, which
carries its moderators' deletes (chat's `DeleteMessage`).

A program may also name what the parts of its resources are called with
`RegisterPartLabel { part_label }`, sent as itself (a signer's is refused `unauthorized`): the
tags of its query asked with a resource's kind and id and a part's anchor (the place without its
thread), answering a `Label { title, path }`, the path being the program's own link to that part.
Any program registers it for any kind of part, and conversations knows none of them.
`Query::PlaceLabel { at }` brokers it: a place with no part is labelled by the resource's `label`
hook, a part by its program's part label hook, and null where the program names none (pages
answers a block with its first line and `[page, block, comments]`). A view holding a title lets the question
stand: the node follows what the hook read in the program that answers it, whatever rows those are.

Where there is room for only a few words, a view calls a resource by `view::called` of the contract
crate: its kind and id (`task 1952`, `change web:12`), or its kind alone where the id is a number a
clock or a device made up, as a page's is, which says nothing to a person. No program is named in it
and none answers it, so it is drawn before any title is read.

A program may also say which conversation place one of its objects sits at with
`RegisterPlaceOf { place_of }`, sent as itself: the tags of its query asked with an object's kind
and id, the names it tells attribution about it, answering an optional `Address` of one of its own
resources. `Query::PlaceOf { object }` brokers it to the readers of the conversation there, and
answers null where the program registered none, states none, or names another program's resource. harness asks it so an agent's working
mark stands where the object that woke it is discussed (pages answers a block `<page>.<block>`
with its page's `[block:<id>]` part).

A program whose own links name parts of its resources says which with
`RegisterLinkPlace { link_place }`, sent as itself: the tags of its query asked with a link's tail,
answering an optional `Address` of one of its own resources, the part included, since the `link` hook
answers a `Linked`, which has no field for a part. The answer is read from the link alone, never from
who asks or what the program holds then, because whoever listens at a link's place reads it again to
leave. `LinkedAt` and `Linked` ask it first and the `link` hook where it answers null or the program
registered none, so a link a program gives for a part (`PartLabel`'s path) is read back as that part
(pages answers `<page>/<block>` and `<page>/<block>/comments` with the page's `[block:<id>]` part).

A program may also say who hears its resources by default with `RegisterHearing { hearing }`,
sent as itself: the tags of its query that answers a resource's `Hearing { owner, level }`.
conversations asks it on each post and on each unread count, and reads none: a program that
registered no hearing states no default (pages answers a page's maker at All; chat answers a
direct room's one agent peer at All). `Query::Hearing { resource }` brokers that hook for readers
such as harness, whose turn rule hands a person's untagged post to the agent hearing its place
whole when no other agent answers there. Each registration replaces the program's whole one.
`Query::Hears { resource, accounts }` answers what each account hears at a resource (`Hears`:
`Listens` where it chose Listen, `Whole` where the default makes it the owner hearing all,
`Unchosen`, `Mentions` or `Off`), its own choice over that default, and
`Query::Hearers { resource, page }` lists who hears the resource's top level a page at a time:
those hearing every top-level post first (`listening`: the owner hearing it whole, then each
listener in the order it chose), then each account following it, each with what it hears. A page
past the listeners reads only its own followers, so a place's cost does not grow with who follows
it, and a reader that wants the listeners alone stops at the first that is not listening.

A program may also say who takes part in its resources with `RegisterMembers { members }`, sent as
itself: the tags of its query asked with a resource's kind and id and a list of accounts,
answering those of them it counts as the resource's members (chat answers the accounts holding a
seat in the room). A person's `@agents` or `@here` calls the agents among the resource's listeners
and followers that its program counts, and no other, so an agent that listens to a place without
taking part in it is not called; a program that registered none counts every account asked. They are
also the followers a sealed conversation counts as its readers (Sealed rooms, below).
`Query::Members { resource, accounts }` brokers that hook. Each registration replaces the program's
whole one.

A program may also say who may be named in its resources with `RegisterNaming { naming }`, sent as
itself: the tags of its query asked with a resource's kind and id and a list of accounts, answering
those of them a message there may mention (chat answers every account of this network, and a user
of another network only in a channel linked to another network). As a message is posted or edited,
conversations asks it once for the accounts the message names: a typed name that resolves to one it
does not answer stays text, and a marked mention of one becomes plain text, its handle, so the
message lands either way. A program that registered none lets this network's accounts be named and
no user of another network. `Query::Nameable { resource, accounts }` brokers that hook for readers
such as a composer, whose `@` offers of another network's users only those it answers.

A program may also keep a direct conversation to sealed posts with
`RegisterSealing { sealed_only, news }`, sent as itself. `sealed_only` is the tags of its query,
asked with a resource's kind and id, that answers whether the conversation takes nothing in the clear
(chat answers yes for a direct room of two people): a post, an edit, a notice or typing there is refused
before its first group starts as it is after. `news` is the tag of its op that takes
`NewsTold`, what a sealed conversation with a person of another network has to tell that network, which the
program carries (Sealed rooms, below).

A program turns a switch of its resources' conversations with `Switch { switch, on }`, sent as
itself (a signer's is refused `unauthorized`); sent again it replaces the value, and a switch it
never turned reads as its default, which is how conversations behaved before switches. Both are
judged in `place`, where every new message lands (`Post`, `PostText`, `Notify`, `Relay`).
`NotifyParent` (off by default): a new message at a part of one of its resources (an anchor such
as `block:5`) also leaves an activity row, written as the message's author with the id
`<conversations>:parent.<its id>`, in the conversation one part above it: one notice of kind
`activity` with no subject, whose link is the message's path on this network in conversations'
own form (`ducklink::path`). A notice with no subject is its link, and readers draw it as that
link, a message's link drawn as its place and the message. It concerns no one and goes no higher.
`MsgRow::source_message_id()` returns the original message id from the notice group only
when the activity kind and the parent id generated by conversations agree.
Other rows keep their own id.
`Threads` (on by default): off, a
thread reply in any of its resources' conversations is refused `invalid_input`, replies written
before stay as they are, and the conversation at each place is one discussion (below). `Query::Switches { program }` answers each switch and whether it
is on. pages turns `NotifyParent` on and `Threads` off, task turns `Threads` off, each at its init; chat turns none.

## Moving a program's old messages

A program that kept its own messages before conversations hands them over in one resumable
stream: `Move { program, limit }` (anyone) asks the program's `held` query for a page of rows
and the derived indexes to rebuild, writes them, and sends the program's `handed { through }`
op so it deletes what it handed. `Move` answers whether the stream ended: once the program holds
nothing it is sent an empty `through` and `Move` answers true. chat and pages send `Move` for
themselves as their code is upgraded, a page a run, and register again without a `hand` hook once they hold nothing. Message ids and custom emoji are
written unclaimed, and their ownership records come with them: the handing program offers them
as itself (ownership `Offer`), and conversations takes each from the program's key of the same
bytes onto its own (ownership `Take`), owner and policy kept. A handed emoji is taken only where
ownership records the account the program says added it, and while any program still hands its
history, `AddEmoji` is refused, so each name has one owner through the stream (a program hands
its emoji first). Until a program's stream ends, its `holds` query keeps every message id it still holds from any new post, and a moved id
conversations already holds is refused rather than overwritten. A key package is taken only when
it verifies against its device's identity entry for the handing program.
While a resource's program says it is moving, conversations refuses every write and read of it
(`wrong_state`); it opens the moment its program retells it moved. A resource its program has
not told yet reads as the program's `discussable` answers it now, so a room still waiting its
turn reads as moving, never as empty.

## Posting text

`PostText { at, message_id, text }` posts as `Post` does, with its blocks
parsed in conversations from `text` by `parse_message`, the composer's own markdown (each line its own
paragraph, `<@N>` a mention). A writer with text in hand, an agent or a script, sends it as it is;
the posted message is the one `Post` with `parse_message(text)` makes.

People write `<@N>` in what another program keeps as markdown too, such as a change's description. Its view
draws the account's name there with `document::mentions_named`, over the blocks it parsed itself.

Three ticks or more open code, and as many or more close it, so code may hold shorter ones. Closed on
the line they open, with nothing beside them, they are one line of code; with words beside them they
are code in a sentence. Otherwise the code is the lines under them, up to a line of closing ticks or
the text's end: one word after the opening ticks is the language, and more than one are the code's
first line. Ticks with nothing after them are words. `contract/src/message/fence.rs` alone reads
these edges, for `parse_message` and for `markup`, which a composer draws the draft by, so a message is
written as it will be sent.

## Editing

A message may be edited from two devices at once, or by its author and an account they list. The chain
puts the two in order, and `EditOver` puts them together: it carries what the author wrote (`blocks`)
and the message as they read it (`over`), and conversations alone also holds what stands, so it joins
the three in the op (`src/joined.rs`, over `crates/lib/both-edits`) and refuses nobody for coming
second. What only one of them changed is as they left it; where both changed the same words both
stand, the earlier edit's first; a text one of them cleared keeps what the other put in. The texts are
compared as a person types them (`typed_text`, which `parse_message` reads back). A file either took
off is off and one either added is there. Every edit of a message is therefore somewhere in it, and
every reader sees the same one. One that says what the message already says applies and writes nothing,
so an edit sent twice is one edit. `base_rev` records the revision the edit went over.

`Edit` writes over whatever stands and only records its `base_rev`. Older apps send it, and so does a
linked network relaying its author's edit: that network has already put its author's edits in order,
and the copy here may stand revisions behind it.

A node shows either as soon as it predicts it, before its block, as it shows a post (`FLUSHES`).

## Typed names

As a message is posted or edited, a typed `@name` becomes the mention the composer's pick makes:
`<@N>`, marked `Mark::Mention` (`src/mentions.rs`). A typed name is an `@` at the start of a word (not
after a letter, a digit, `-`, `_`, `.` or `@`) followed by letters, digits, `-`, `_` and `.`, less any
trailing `.`, so `@chief,` and `@chief.` name `chief`. It is read in any block's text, never in code
or a link. It is a mention where exactly one account of this network goes by the name (identity's
`Resolve`, which compares after NFC and lowercasing and passes over a revoked account), and the place's
program lets a message there name that account (`Nameable`). A name that no account or several go by
stays text, and a name with any other character (a space) is picked, not typed.

`@network/name`, `@name@network` and `@18@network` name a user of another network: the account
identity issued under that name, if exactly one, or the one issued for account 18 there, over the
link of that name. The network may be this one's own name (`Env.chain_id`): `@18@net` is `<@18>` here.
A network name that no link or several links hold, or an account the place may not name, stays text.

`@channel`, `@all`, `@everyone`, `@here` and `@agents` (`RoomMention::words`) are read before any
account's name and kept as `Mark::RoomMention(RoomMention)`, never as an account's mention, so none is a
tag. `@everyone` is the same call as `@all`, kept as `RoomMention::All` with the word as it was typed. `@channel` and `@all` call every person in the room, in a thread as well:
each is related under `channel`, unless they turned the room `Off`; a cut to `Mentions` keeps it.
`@here` calls the same people under `here`, and sidebar's notifier tells it only while the room is
followed as it happens, never when caught up on. `@here` and `@agents` also call the room's agents,
at its top level and in a thread, where a person writes them, and `@agents` calls no person: each agent
(a program account) that the place's program counts as a member (`RegisterMembers`; in chat, one that
holds a seat) is related as `agents` (`attributed::AGENTS`), unless the post tags it as well or it turned
the room `Off`. An agent that listens without a seat is related as a listener and is not called. An
agent's own `@agents` or `@here` calls no agent, so none sets the others off by the room. Whom a call
reaches is decided here alone: harness reads the agents called in `Query::Reached` and gives each its
turn (Whose turn a message is).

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

## Parts

An address's anchor may name a part of its resource ahead of any message, like
`[{kind: block, id: 5}]`: the part's own timeline. A post there lists in `Roots` at that part
alone, and a reply under one of its messages sits at `[part, {kind: message, id: <root seq>}]`.
A part has no access, followers, listeners or watchers of its own; its resource's serve it. Its
root key is the resource's key, `\0`, then the part (`Address::root_key`), and a message row's
`root_key` names the part it sits at. A resource numbers its messages with one seq across all its
parts, so every op and query that names a message by resource and seq (`React`, `Edit`,
`EditOver`, `Delete`, `Save`, `Reactors` and the rest) reaches a message at any part, and a
resource's head and unread counts cover every part. A thread is its root's, so `Thread`, `Busy`
and `Holders` take the resource and the root's seq wherever the root sits, and a hold on a part's
timeline is the resource's. Rows are kept by place, and `SEQ_PLACES` names the part a part row's
seq sits at, so a read by resource and seq finds it. `Roots`, `MessagesAroundAt` and
`InTimelineAt` read the one place `at` names; `MessagesAround`, by resource, reads
its own place. A message ahead of a part in
an anchor is refused. `Parts` pages a resource's parts that hold a message, each with its anchor,
how many messages show in its timeline and its newest seq, replies counted.
`Heads` answers each asked resource's newest seq, replies counted, and `Newest` the same with
whether the asking reader wrote that message. In a sealed conversation every answer that says how far
it goes is as the last block has it (Reading, below). Neither is a timeline-only head or an unread
count: a reply can move the head without moving the timeline. `PartHeads { resource, parts, page }` answers the rows `Parts` does for the parts
given, by anchor, in the order asked, leaving out one that holds no message: what a reader holding
`Parts` asks for the parts it wants read again.

## Threads

A reply's thread is its thread's root, its address's anchor `[{kind: message, id: <root seq>}]`.
Every op that names a thread (`Post`, `PostText`, `Notify`, `PostMls`, `Take`, `Release`, `Break`) may name the root or any reply under it: a
reply's seq stands for its root, so a reply to a reply lands under the root, and the root counts
it once. The queries (`Thread`, `Busy`, `Holders`) take the root's seq.

`Post { at, message_id, blocks, in_timeline: true }` posts a reply the resource's
timeline shows too: one message, under its root in `Thread` and at its own seq in `Roots`, so an
edit, a delete or a reaction is the same in both. `PostMls` and `PostAccountMls` take the same
`in_timeline` in a sealed room. Anyone who may post in the room may send either. A row's `thread` alone does not say where it
is shown, so `InTimelineAt { at, seqs }` answers which of `seqs` the timeline at `at` shows (its roots
and these replies), for a reader holding rows `MessagesAround` served.

## Clients

A post keeps the client its poster's frame names (`ctx.client()`: the signer's own word for the
software it signed with, such as `ducktape-app/0.1.0+437f749 (linux; cef)`), in `client/` by
channel and seq, and keeps none when the frame names none. `Clients { resource, seqs }` answers
each seq with its client or null; messages posted before clients were kept have none. It is for
showing, and for choosing what to show, never for deciding who may act.

## Message quotes

A linked quote is a Markdown quote containing only `[Quoted message](duck://<chain>/chat/<channel>/<seq>)`.
The destination stores the reference, not the source author or excerpt. A client resolves the
preview for its current reader; copying the reference never copies private source text.
`Quotes { sources, page }` resolves a page of distinct `(resource, seq)` references in one
query. It answers `Quoted` pairs, each with the reference and its message or `None` for a
missing, deleted or unreadable source. No limit asks for one source; explicit limits and
opaque cursors traverse the batch. The source set is part of the cursor scope. The caller may
be anyone; each source read follows the same Reader rules as other message reads, including
trusted `As` proxies. Who reads a conversation is asked only of one where the message stands, whose access was
kept as it was posted, so a program may ask for a message of its own resource while it answers a query itself.
References never grant access, and quote composition never creates a thread.

## Asking for a few

A place can hold any number of people and messages, so what a screen shows of them is asked a few
at a time. `SomeReactors { resource, seqs, each }` names at most `each` of those who chose each
emoji and says whether more did, and `ReactorsOf` pages through one emoji's. `Writers { at, page }`
answers who wrote at a place, threads counted, reading one row a writer (`WROTE`, a row for every
message that stands); until the messages kept before that table are noted in it, it reads the
place's messages instead. `RepliesBetween { resource, root_seq, from, before, page }` answers a
thread's replies newest first, as `RootsBetween` answers a timeline: the newest page, the page before
the oldest one held, or everything from it on. `RepliesFrom { resource, root_seq, from, page }`
answers them the other way, oldest first from reply `from` on, so a thread opened on one of its
replies is read around that reply however long the thread is. `Repliers { resource, roots }` answers
each thread's people by the first reply each wrote there, reading one row a person (`REPLIED`), noted
as a reply is kept (`src/repliers.rs`); until the replies kept before that table are noted in it, it
reads the thread instead. `Reactors` answers everyone at once and stays for clients built before
these.

## Who reads

A direct room (`dm-<a>-<b>`) reads only for its two peers:
`MessageById`, `Roots`, `MessagesAround`, `MessagesAroundAt`, `Thread`, `Members`, `Reactors`,
`SomeReactors`, `ReactorsOf`, `Writers`, `RepliesBetween`, `RepliesFrom`,
`Clients`, `AttachedIn`, `InTimelineAt`, `Repliers`, `Wraps` and `Sealed` naming such a room are refused `unauthorized` for anyone else,
and `TextSearch` and `TagSearch` leave out every room their reader can't read (naming one is
refused). Every other room reads for anyone, a members-only one included: its post policy says
who posts, not who reads. conversations judges the query's origin, never a field the caller
fills: a signed key reads as the account the identity role says it acts as, or, for a reader key,
reads as (`identity_contract::Query::ReadsAs`; a key on no account reads no direct room), a program as its own account, and the kernel every room. `viewer`
only marks `reacted_by_me`.

This is conversations' query gate, not secrecy. A plain message's text travels in its signed frame
and sits in conversations' state on every node, and a node's block, frame and state reads never ask
conversations. Only
a sealed room's posts (Sealed rooms, below) are ciphertext on chain.

`Query::As { reader, query }` asks one conversations query, as its borsh bytes, for `reader`.
conversations honours it only from a program its params list: a borsh `Vec` of program ids, set with
conversations' Set by whoever holds the name. From any other program
it reads as that program's own account, and from a signed key as that key's account. An `As`
inside an `As` is refused `invalid_input`. A program that asks for an account it runs
(identity's `Runs`) needs no such list: the SDK's `reads_for` envelope carries the account and
identity judges it (`docs/roles.md`, A query for an account), which is how harness asks for an agent.

`Label` and `PlaceLabel` answer a conversation's title, and `PlaceOf` the place of an object in one,
to its readers alone: a direct room's, a quickchat's or a kept page's title says as much as its
messages do. The readers are those `Discussable` tells of the resource asked, and a resource it
tells nothing of is open to all. So a program's label hook answers conversations about a private
resource only where its `Discussable` answers for that same resource; for any other object it names
(pages' blocks and versions) it checks the reader itself.

chat's room rows (its `Channels`, `Channel`, `Names`, `Seated`), who is in a conversation (`Access`,
`Sealing`, `Hearing`, `Hears`, `Hearers`, `Members`, `Nameable`) and each account's own lists (`Listening`,
`Notices`, `Watching`, `Following`, `Chosen`, `ChosenBy`, `Followed`, `PostedIn`, `HasPosted`, `Unread`, `Busy`, `Holders`)
still answer anyone. So who takes part in a private conversation is visible to everyone on the
network: a stranger can learn which two accounts a direct room or a quickchat is between, and which
account keeps a page or a task, though not its title or what is said there.

## The links a thread writes

`Query::ThreadLinks { at, page }` answers the duck:// links the messages of one thread write, its first
message (which `at` names as its last part) and its replies, newest message first, each beside the seq of the
message that writes it, to whoever may read the conversation. It reads `thread-link/` (`src/thread_links.rs`),
which every write of a message keeps: a post adds its links, an edit swaps them, a delete takes them out.
A link is a paragraph's link mark whose address parses as a duck:// link, so one in
a quote or in a fold's summary is left out. `parse_message` writes a typed address into its mark as
ducklink spells it (`crates/lib/typed-link`), so a link typed as `chat/pond@3` is one too. An upgrade notes the
messages kept before that, a page a run (`src/upgrade.rs`). A sealed message's links are never seen here, so none is noted.

## What links a message

A thing may link a message with nobody writing the thing's link in the conversation, as a task links the
message it was asked for in. `Query::Linking { at, between, page }` answers those links for a conversation's
messages (`src/linking.rs`): each message's seq, its root (the message its thread opened on, or itself) and the
duck:// link of the thing. `at` is the conversation without a thread, and `between` the stretches of its timeline
asked about, so a reader asks for the messages it holds; a stretch covers the threads that opened in it too.
conversations keeps none of these links: each is a fact of the program whose thing it is, which registers with
`RegisterLinking { linking }`, sent as itself, the tags of its query asked with the same three fields and
answering the same `PageRows`. A program answers for its own things alone, a link of any other program or network in
its answer is dropped, and one that does not answer is left out, so none hides another's. The program answers from
what it keeps, without asking conversations: the kernel refuses a question to a program that is answering one, so
one that asks back answers nothing and is left out. The answers are read
in the frame of the reader's own question, so a view that lets it stand is asked again when a program's links move.

## Who spoke last, and what started since

`Query::Speakers { at, page }` answers, for a thread or for a place or part with no thread named, the
message it opens with and each account's newest message there, newest first (`SPOKEN`), so a reader
finds the last word of a person among agents without reading the messages. `Query::Started { at,
after, before, limit }` answers the seqs of the posts started at a place's top level, or at one part of
it, past the message `after` (`src/started.rs`, `STARTED`): a reply, one shown in the timeline too, an
automatic notice and a deleted message are none. A resource's messages share one numbering, so how far
a thread or a part has been left behind is one bounded read: how many posts the top level started since
the last word that counts. Which word counts, and how many are too many, is the asker's rule (harness's,
for where an agent may still post).

## Reading a page again

`Query::Reread { read, held }` answers the page `read` names, one of `Roots`, `Thread` or
`MessagesAroundAt`, to a reader that still has some of its messages. `held` names each by its seq
and a digest of the row as it was answered, the viewer's own marks included, and the answer holds
`Held(seq)` where the row is answered the same now and the whole row anywhere else: an edit, a
delete, a reaction or a reply counted under it makes it another row. Order, cursor and who may read
are the page's own. `reread::RowsHeld` is the reader's half of it: `named` makes `held` of the rows
a reader has, `row` and `rows` put the page together again. A view reads every page of messages this
way, with nothing held the first time, so a message received once does not cross again unchanged.

## Attachments

An `Attachment` block names a file of files by `path` and `snapshot`, and files lets a
snapshot's objects go once the path gets a newer commit. So as a message is posted or edited,
conversations asks files (`Stat` at that snapshot) for each attachment it newly names and holds the
file object and its chunks on a line of the message's, noting them under `attached/`, and says that
no block of its reads a chunk, so a storage of the network may have them in the validators' place;
an edit that drops the attachment, or deleting the message, lets go of them. One files can no longer
name posts as before with nothing held. `Query::Attached { path, snapshot }` answers the held file
object, or null, so a view reads the file by blob whatever files has let go since. Posters send
the same blocks.

`Query::AttachedIn { resource, page }` lists the files a conversation's messages hold, newest message
first, its threads and parts counted: what a reader picks from to attach one again. It reads
`holding/`, a row for each message that names a file, kept as the message is written, and `attached/`
for the file object each one holds, whose chunks it answers; the messages kept before it are noted by an
upgrade's walk of `attached/`. Two files of the same bytes have the same chunks, whatever else their
objects say, so a reader tells one content by them. A file of a sealed folder is left out: its chunks
are ciphertext that opens by the key in its own meta (`sealed-wrap`), so a new file of them would open
for no one.

A file attached again is a new file of the new message's own, put with the chunks the first one has: the
network keeps a blob once however many lines hold it, so the bytes are neither sent nor kept twice, each
message holds and removes only its own file, and the bytes stay until the last line on them goes.

A file put for one message says so in its own meta (`source.message`, files' `PUT_FOR`: the message's id),
and it leaves files with that message: a delete or an edit, whoever sends it, removes at files' head
each file the message names no more, where the file there is still the one the message attached and
its meta names that message. A file put for anything else, saved over since or gone already is left
alone, and so is the copy chat put here of a file a message from another network attaches, which
carries no such meta: chat removes it itself. conversations removes them as itself, whoever sent the
change, so where files keep a file to its uploader (a network whose files keep a root for chat) the
uploader names it in the file's meta as the program to take it out (files' `TAKEN_OUT_BY`), which
the composer does. The message's own change stands even where files refuses the removal (a write list
over the folder, or a file put before the composer named anyone), and the refusal is kept (below).

## What a voice says

A voice is an attachment whose recorder marked it as one, with its length in the file's own meta
(`SOUND_MS`). As a message that carries one is posted, or edited to carry one, conversations asks the
program seated at the `transcripts` role for its words (`voices.rs`), naming the sound by the blobs its
bytes are in, which it notes under `voices/` beside the message. That program tells it `Transcribed`
when it is over, and the search index then holds the words. Conversations keeps no copy of them: what
a voice says is the transcripts program's, true of those bytes wherever they are posted.

`Query::Voices { resource, seqs }` answers each voice those messages carry with what became of it:
its words, nobody speaking in it, still being written down, or why it has no words. Wherever a message
is read as text (`MsgRow::text`, a quote, a link's preview, a notice, a report, search) a voice reads
as its words once there are some, and as its file's name until then. The message's blocks never
change: a machine heard the words and may have misheard them, so the voice stays what was said.

`WriteDown { resource, seq }` has the voices of one message written down, for whoever may read it: one
posted before the network had a transcripts program, or one whose words could not be written. A
network with no program at the role writes nothing down, and its voices read as their files' names. A
sealed place's voices are never asked for, since no node could hear them.

## What a linked web page says

A message that writes an `https://` link reading as its own address can show what that page says of
itself: its title, and where it says them what it is about and its picture. No node reads pages. The app
of whoever wrote the message does (view-wire's `link.page`), once the message stands, and sends
`ShowWebPage { resource, seq, address, page }` as them, so a message waits on no site, the site hears
only from the person who linked it, and a link posted by an agent, or from an app that reads no pages,
shows none unless its author sends the op. Nobody checks what a page is said to say: it is its author's
word, as the message is, and only the author, or an account the author lets edit the message, shows a
page, replaces it or takes it off (`page: null`).

`web_pages.rs` keeps each under `web-page/` beside its message, with the picture, a JPEG blob of kind
`WEB_PICTURE`, held on a line of it. An edit that no longer writes the link and a delete drop the page
and let the picture go. `Query::WebPages { resource, seqs }` answers those of the messages asked for. A
message's blocks and `text` never change for a page, so search, quotes, notices and previews read the
link alone, and a linked network, which is carried the message and not its pages, shows the link.

## What another program refused

A message stands though a program it asked something of refuses: the notifications program its
report, files the removal of a file the message names no more, or the transcripts program a voice.
`refused.rs` is where such an ask is sent and its answer read: a refusal is kept beside the message
with the program, the files it was about (none for a report) and why, until the same ask is taken.
`Query::Refused { message_id }` answers what is kept, to whoever may read the message, so its author
learns that nobody was told or that a file is still there.

## Custom emoji

The network keeps one set of custom emoji: `:name:` names a picture blob. `AddEmoji { name,
image }` adds one, for anyone: a name is lowercase letters, digits, `_` and `-`, and names one
emoji, so a name already there is refused `already_exists`. `image` is a blob the network holds
(a view puts it through blobs first, as an attachment is; an agent's `blob_put` before the op does), and is refused
`not_found` while it holds none, one put a moment ago that no quorum has yet too. conversations holds it on a line of the emoji's own from then on, so it stays
whatever its putter lets go of, until the emoji is removed; an upgrade's walk holds the pictures added before that. The emoji's row is its adder's, of the kind `chat.emoji`, so `RemoveEmoji {
name }` is whoever added it, or whom that row's ownership names. `Query::Emojis { page }` lists
the set by name: name, image, added_by and added_at.

A reaction with one is the text `:name:`, and so is message text. `React` takes one form:
a fully-qualified Unicode emoji (`src/emoji.rs`) or a custom emoji the network holds as
`:name:`; a held emoji's bare name is taken as `:name:`, and anything else is refused
`invalid_input` saying the form (a sealed room still takes only Unicode's). `React { on: false }`
takes back a reaction its sender holds, named as it reads, or in that same form, so one whose
emoji was removed can still be taken back. A write from a linked network's peer keeps that
network's form.
A view draws the picture where a name has one, so a removed emoji reads as `:name:` again, and a
linked channel's peer on another network sees the text.

## Blocked authors and reports

Who blocks whom is identity's (`Block`), and conversations keeps no copy. A row by an author its
reader blocks is left out of every answer that carries rows (`Roots`, `RootsBetween`, `Thread`, `RepliesFrom`, `Reread`, `MessagesAround`,
`MessagesAroundAt`, `MessageById`, `Repliers`, `Quotes`, `Saved`, `TextSearch`, `TagSearch`, link
previews) and lights no `Unread`, whether it came before the block or after (`src/blocked.rs`). It
stays for every other reader, and the kernel reads it. A page answers what it read: it may hold
fewer rows than its limit, or none, with a `next` to read on from. A thread's root says the newest
reply its reader is shown as `last_reply_seq`, null where they are shown none; its `reply_count`
counts every reply.

What is newest for a reader who blocks someone is found past one row for each author they block,
never by reading that author's posts: each author's newest message in a timeline and in a thread is
one row (`src/spoken.rs`, `SPOKEN`), written as it is posted, and for the messages kept before that
table by an upgrade's walk.

`Report { resource, seq, note }`, any account's, reports a message its reporter can read, or with no
`seq` the resource itself (an account as `identity`, `account`, its number), to whoever operates the
network. Each operator is told through the notifications role for the reason `Report`, about the
object of kind `report` and its number, which `Label` names and links for operators alone and the
notice's words (`Drawn`) tell by who reported it. The report keeps the message's
text as it stood, through a later edit or delete, so an operator reads what was said in a direct room
when one of its two reports it; of a sealed conversation it keeps only the note. `Reports { page }`
answers operators alone, newest first, and `SettleReport { number }`, an operator's, marks one dealt
with and withdraws its notice (`src/reports.rs`). An operator has both on one screen, conversations'
own link with the tail `reports`, which the refusal of either names so that whoever may not reads
where to send one. As with every read gate here, that is no secrecy: a
report's words are public on chain.

## Deleted threads

A root's `reply_count` is its thread's live replies: a reply's delete lowers it. `MsgRow::stands`
says whether a row still shows, live or a tombstone holding a live reply, and conversations-view lists
only standing rows.

## Search

`Query::TextSearch { text, viewer, resource, page }` answers one page of the messages holding
every whitespace-separated term of `text`, newest first, in one channel or all; `next` resumes it.
Where the text is the start of a word alone, a page reads some of the words that begin so, in
order, and `next` goes on to the others (`store::starting`), so what a page reads does not grow
with the words the network holds. Every page also ends once it has spent what one question may, and
before a message it can't pay for unless it began there (`words::Budget`), so a search is answered
under a network's default limits however many messages it reads for the few that hold its words. A
page may so hold fewer hits than its limit, or none, and still go on: a reader goes on while `next`
is there.
Text is NFC and case folded, and a word is a run of letters and digits, or one character that is
no letter, digit, whitespace or ASCII punctuation (an emoji, a symbol). Each word of a term is a
whole word of the message, but the last word of the last term may be the start of one (`fer` finds
`ferry`, as a search box reads what is typed so far), and the message holds each term as typed
(`mp4-to-webm` needs its hyphens). A letter of a script written without spaces is kept a pair of
characters at a time, so a word is found wherever it stands in the text (`北京` in `我们明天去北京`),
and a single character as the start of a pair. Which letters those are is UAX #14's: the
line-break classes ID, CJ, NS, SA, H2, H3, JL, JV, JT, AK, AS and AP (Chinese, Japanese, Korean,
Yi, Thai, Lao, Khmer, Myanmar, Tai Tham, Javanese, Balinese and the rest), and those scripts' own
marks (CM, VI, VF of a script whose letters are mostly in those classes). A shared mark (a joiner,
U+0345) is a letter or not as it is anywhere else. No character's class depends on its neighbours,
so a term cuts the same way as the same text inside a message. The words library
(`crates/lib/words`, which pages' search cuts by too) holds this rule: its `crates/lib/words/src/unspaced.rs` holds
those letters as LineBreak-17.0.0.txt and Scripts-17.0.0.txt give them, and its
`tables/unspaced.py` makes that file from later ones. A term with no word in it (`->`) is refused. `Query::TagSearch` pages the
messages whose `#tags` hold a tag the same way. `Query::LinksFound { text, page }` (the contract
`store::found`, `finding.rs`) answers what `TextSearch` finds in every channel the reader reads as
links: each message from the first word found on, whom it mentions by name, beside where it was said
and by whom.

Both read conversations' word index (`word/`: each word of a message's text, and each of its tags as
`#<label>`, keyed newest first; `room-word/`: the same, room by room; both packed, many places to a stored row
under `words/` and `room-words/`), so a search reads the places its words are at and the messages there, never
conversations' other messages, and a search in one room never reads another room's. A search reads no
sealed room and no room its reader may not read. Several words are
joined by moving each word to the furthest place any of them is at, so a common word costs what the
rarest one holds. A start beside whole words is joined the same way where at most `store::LISTED`
words begin so (none: no message holds them, whatever the whole words hold); where more do, the
whole words are joined alone, newest first, and each message they find is read for the start.

A new message's words wait before they come into the packs (`src/waiting.rs`). If each were written there with
its message, every word would rewrite a pack in both indexes, some 100 rows a message on duckpond in December
2026. Two messages that share a common word would also share its pack, whatever their rooms.

- *A message writes one row*, in `words-waiting/`, with all its words, keyed newest first as the packs are. A
  message with more than 4 KiB of them goes into the packs at once and pays for that itself, since every search
  and every run below reads all that waits, and nothing else bounds how much one message says.
- *The oldest 1,024 come in together*, so that a word many of them say rewrites its pack once. That is about 18
  packs a message, 8 of the index over all rooms and 10 of the rooms'. A whole batch is more than a block should
  carry, so each run of `CarryOn` writes some 256 packs and asks for the next run. The runs write every word for all
  rooms in the order of the packs, then every word again room by room, and last they remove the rows.
  `words-brought` keeps from which place on no message waits, and where the next run goes on.
- *The first message of each room and every 64th after it* asks for a run, which begins a batch once 1,024 wait.
  In rooms of any size one message in 64 or more asks that way, and no count is kept that messages of
  two rooms would both write.
- *A search reads what waits beside the packs*, so it finds a message as soon as it is posted. For that it reads
  every waiting row, up to some 1,100 as a rule, also when it searches one room, and it is charged for them.
- *An edit or a delete* changes the message's own row while it waits. Once a batch has begun with the message, or
  brought it in, the edit changes the packs, one or two for each word that came or went. So does an
  edit of a message that never waited: one that said too much, or one older than `words-waiting/`. An edit that
  makes a row too long moves the message into the packs with all its words.

`CarryOn` brings words in ahead of the walks an upgrade left, since every search reads what waits.

Harness's `chat_search` tool reads `TextSearch` and shows each hit through `search_terms`, `sentences_holding` (the sentences of
its text that hold a term, a sentence ending at `.`, `?` or `!` before whitespace) and
`around_matches` (the bytes on each side of each match, overlapping windows joined), so a search
answers what it found rather than whole messages. Where its answer fills before the page it read
ends, it goes on from the last hit it showed with `text_search_after`, which takes the request that
page answered: a cursor holds the last place passed, one every word was at or not, and, for a
half-typed word, the word its page started from.

## Public answers and explicit holds

Human typing is an offchain live track owned by the current view. Agent answers
come from harness public Activity. Neither creates draft rows or draft ops.
See Offchain typing permissions below for transport authorization.

`Take` explicitly holds a channel foot or thread root where its sender may post.
Only another explicit hold makes that place busy; typing never takes a hold or
blocks posting. Taking your own hold is idempotent. A hold ends on its holder's
post in that place, `Release`, authorized `Break`, or loss of posting permission
through archiving, membership or post-policy changes. No hold expires on time.
`Release` and `Break` return whether there was a hold to end, since a foot and each
thread are places of their own: one sent to the wrong place ends nothing and says so.

`Busy` returns another principal's explicit hold; `Holders` pages the holds in
that exact place. Each `Holder` carries `Holding::Lease` and its starting height.
conversations announces at the subscriptions role, at a place's own duck:// path (the resource's
`<owner>/<name>/<kind>/<id>`, then its thread's root seq where it has one); a post in a place
sealed to a group (`is_sealed`, never the group its access names, which only says it may be), and
its holds, are never announced. What it announces of a place that only its peers read (`Readers::Peers`, a
direct room) goes to them alone (`AnnounceTo`), so no one else is told who wrote there. `cleared` says the last hold or draft in the place ended,
with `borsh(PlaceEvent::Cleared)` as its event, after which a subscriber rereads Busy. Neither
activity settles: a wait on a place ends when the one awaited posts there, not when a hold does.
`LinkEnds { paths, page }` says so of each path (the link_ends contract, `store::ends`): `AnAct` for a place and
for the message a thread hangs under, `Came` where the place takes no posts now, and null for a sealed place,
a reply, or a message or resource that is not there. `posted`
(`POSTED`) says a post landed, with `borsh(Posted { resource, seq, message_id, author, thread,
mentions, notice })` as its event, `thread` being the seq of its thread's first message, and its
author as `by`; a notice carries no `by`, since it is a program's account of an act elsewhere. The
blocks stay here. `access` (`ACCESS_KIND`) says who may post at a resource may have changed, at the
resource itself, sealed to a group or not, since who takes part in one is public: its own program
took an account off it (`Follow`, `following` false) or retold its access (`Retell`). Its event is
`borsh(AccessChanged { resource, account })`, `account` null where it may be anyone; it has no `by`
and settles nothing. A program that let someone in because a resource let them post (huddle, a call
held in a room) subscribes to that resource and asks its program again when told, so nobody keeps a
place they no longer have. A watch
kept from before subscriptions, under its program's stored name (below), is told each event as it always
was (`deliver ++ borsh(event)`) until its program drops it with `DropWatches`, once it is subscribed: no
walk of an upgrade drops one, since its program may be updated later than this one. A conversations that
tells watches alone has no `DropWatches`, so a program that sends it is updated after this one and never
stops the only telling there is.

## Program renames

Every key leads with a resource's root key, `program kind id`, and nothing moves when a program is
renamed: its rows stay under the name they were first written under. `NAMES` maps each renamed
program's current name to that stored name (`StoredAs`) and back (`Now`); the programs role's
`renamed` hook fills it, following a chain of renames to the first name and ending the follow when
the first name is given back. Inside conversations a program is named by its stored name alone:
`names::op_in` and `names::query_in` translate an op's or query's resources, addresses and program
names in, `names::reply_out` translates every reply's resources and root keys out, and hook
queries, told emits, watcher emits, the program a caller acts as, links read in and links written
for readers cross the same way. An op or query under either name reaches the same conversation,
and every answer names the program as it is now. Every query that translates reads `NAMES`.
A rename is followed as its hook lands. A retired name is never given to a new program.

## Each reader's own lists

`Query::HasPosted { account, resource }` checks one entry of the index `PostedIn` lists, without listing
other resources. It answers whether the account has posted at the top level, not whether it
replied or received a notice. A new network's founding procedure uses it for chief's first post.

`Query::PostedIn { account, page }` answers the channels an account wrote in the timeline of, kept
as each post is noted (beside `Followed`'s room seq): a post adds its room whenever the author's
list misses it.

`Query::Following { account, page }` answers the resources whose conversations an account follows: each
its program made it follow (`Op::Follow`, as chat sends for a room it seats an account in) and each it
chose to follow or to hear every message of, until it is let go. It is one index read by account, so
it names no title and says nothing of what was said there. The app's Desk begins with it.

Each account saves messages for itself. `Op::Save { resource, seq, saved }` saves the
message for the sender's account, or takes it back out (`saved: false`): any account may, for
itself only. Saving one already saved, or unsaving one not saved, does nothing; a message conversations
does not hold is refused. `Query::Saved { account, page }` answers that account's saved messages, newest
saved first, each with when it was saved (`SavedMessage`); a deleted message stays as its tombstone,
and one in a direct room its reader is no peer of is left out. `Query::SavedIn { account,
resource, page }` answers the seqs of the resource's messages the account saved, in seq order, for the
marks the room shows; a direct room answers only its peers. Chat's Inbox reads `Saved` for its Saved tab.

What an account has begun to write and not sent follows it to every device of its own.
`Op::KeepDrafts { drafts }` keeps a row a place for the sender's account (`src/drafts.rs`): `place`, a
name only that account's devices make out, and `sealed`, bytes only they open, so nobody else learns
where or what one is writing, only that a row moved; `sealed: None` takes the row away. Each write says
which row it replaces (`over`, the number the row was kept as, none where none stands), and where another
stands by then the whole op is refused as `stale`: a device takes in what another kept before it writes
over it. The numbers of an account go on rising, so a row taken away and kept again is never taken for the
one before. `Query::KeptDrafts { account, places }` answers that account alone, a row or none for each
place asked. How the view names and seals a row, and joins the words of two devices, is
conversations-view's (its README).

A reader that keeps one of these answers is told when a row it was read from moves, and reads it
again whole: no helper here names what a block wrote. A client that keeps keys of its
own across a rename (harness's bindings and owed answers) keys each place by the one name
`Query::KeptAs { program }` answers: the name the program's conversations are kept under. A program that
conversations asks (its hooks, `RegisterLinking`) cannot ask it while it answers, so the rows such an
answer reads are keyed by names the program follows itself, with store's `Renamed`, as task's are.

## What is meant for a reader

`attributed.rs` says whom a posted message is meant for, and why, and tells the notifications role of
each: the accounts it mentions, a direct room's counterpart (`direct`), those already taking part in
its thread (they wrote its root, replied, or were mentioned there before it), the people a call to the
room reaches, and the accounts that listen to the place; a notice only the accounts it concerns. What
they chose for the room goes over it, one of three levels (`hearing::level`, below): All (`Listen`) is
every message; Mentions (`SetNotices` with `Mentions`, and the default) is their mentions, room mentions
that reach a room they are in, direct rooms and threads they are in; Off is nothing, save for a direct
room's agent. sidebar's notifier tells each relation. A call to the room (`@channel`, `@all`,
`@everyone`) relates each person in it under `channel`, an `@here` under `here`; a person's `@agents`
or `@here` relates each agent among its listeners and followers that its program counts as a member
(`RegisterMembers`) under `agents`.

Conversations keeps no reader's read position. The host's notice centre keeps each
conversation's unread notices as they land and are read (view-wire `host.notice_counts`), and
`Query::Newest` answers each room's newest message and whether the reader wrote it. This is a
room head, not the head of the timeline or any particular thread. The app's notification
centre keeps read positions separately for the timeline and each thread (`host.read_parts`), and
conversations-view's notifier carries them between a person's devices, sealed, in the
notifications role's record.

`Query::Unread { places }` answers, for each place with the `ReadPosition` a device read it to,
whether it holds a message from someone else past that position where the asking reader is
involved, tagged or not: the newest top-level post of a place it follows or is a direct peer of,
or the newest message of a discussion it takes part in. As each message lands, every account taking
part in its discussion (`discussion.rs`: it wrote there or was mentioned there) keeps that
discussion's newest message from someone else (`involved.rs`), newest first per place, so the
answer reads only what lies past the position's `since`. A place the reader may not read answers
false. A sealed place is judged by what the last block has, as `Newest` is, so a place that lights is
read by reading to its newest. Who is told of a message stays `attributed.rs`'s; this is what a reader
dots.

## Who hears a room

Each account chooses what a room tells it, one level of three: All, every message (`Listen`);
Mentions (`SetNotices` with `Mentions`, or `Listen` false); or Off (`SetNotices` with `Off`).
`SetNotices` with none takes the choice off, and then the default stands: the level the
resource's program states through its hearing hook for its owner, else Mentions. `hearing::hears` is that one rule, and a
post is reported to the listeners it names.
The two ops write one choice, and each takes the other off; listening in a room open to every
poster joins it, and leaving a room clears the choice. An account's manager in identity chooses for it, or for several accounts at once, with
`ChooseForMany { accounts, resource, listening, notices }`: one choice for every account named, each the sender or one it manages, all written or none; a
choice both listening and cut is refused. `Query::Chosen` reads one account's choice for a room,
and `Query::ChosenBy { resource, accounts }` several in one read, in the order asked. chat-view's
room details offer the reader's own choice, then a row for each active agent the reader manages
(and one for all of them), read with `ChosenBy` and written with `ChooseForMany`.

## Whose turn a message is

conversations decides no turn. harness owns it: conversations announces every post
(`posted`, which harness subscribes to at conversations' own path), and harness decides from it whose move the post passes and what each agent owes
(harness README). conversations keeps what the post says and who hears its place (`Hears`,
`Hearers` above), which harness reads.

Every message is said in one discussion, and the resource program's `Threads` switch alone says
which. Where the program uses threads (the default), a thread is a discussion: a reply is said in
its thread and a top-level message opens the thread it roots, while the top level itself is a
room its listeners hear. Where the program turned `Threads` off (pages, task, quickchat), the
conversation at each place (the resource's own, or one part's such as `block:5`) is one
discussion, and every message there is said in it.

The rows conversations kept while it decided the turn are retired: whom each message passed it
to (`turn/`), each place's last responder (`last-responder/`), each owed line (`owed/`,
`owed-at/` and the counter `owed-next`) and who said they answer where (`answering/`).
An upgrade removes them a page a run (the move `turns retired`, `retired.rs`). The ops `Answer`, `AnswerFor`, `Responded` and
`EndedUnanswered` and the queries `Answering`, `OwedResponses`, `Misplaced`, `OwedFor` and
`LastResponders` are retired with their tags kept.

`Query::Reached { message_id, page }` answers, a page at a time, everyone that message reaches by
itself: each person it relates to, each account it tags and each agent it calls, by the
same relations and muting `report` tells the notifications role; an agent it relates only by a thread,
listening or watching is not among them, since that relation wakes no one, and neither is an agent
harness passed a person's untagged post to, since that turn is harness's alone. A program told of a
post (`posted`) leaves them out of a notice of it, so nobody is told one post twice.
Who takes part in each discussion is one table, `TAKING_PART`: (place, the thread's root seq or
none for a place that uses no threads, account) to the first seq they wrote or were tagged at
there, noted as each message lands. The notifications role is told them as a message's thread people
(`thread`), and `Query::Followed` reads a
thread's from it. A relation addresses its recipient only as a mention, a direct room's
counterpart (`direct`), `@channel`/`@here`, or one a notice concerns (`notice`)
(`attributed::addressed`); a call reaches a person who already took part as a call too. A thread's people,
listeners, watchers and the agents a post calls are related without being addressed, and a
reader tells a person of an addressed relation alone. The upgrade fills these facts in
for the messages kept before them (the move `who takes part`, which reads every message kept) and
lets the rows it once kept them in go.

## Notices

A module's status line (a pod ended, a check failed, a change merged) is a notice: `Notify {
at, message_id, notice, by, text }` posts a message whose one block is `Block::Notice(Notice
{ kind, group, subject, link, status, detail, concerns })`, where the room lets the sender post, as
`Post` does. Only `Notify` writes one: `Post`, `PostText`,
`Edit` and `EditOver` refuse a `Notice` block, and a notice is never edited. A later state of the same thing
(a run's start, then its end) is the next notice under the same `group`.

`Notify`'s `by` and `text` say who acted and what a person wrote under the line.
`text`, when it holds anything, is markdown as `Post` takes it (`parse_message`), written as the
blocks after the notice's own, so a line whose event has words of its own (a review's body and line
comments) shows them under it. A notice is a message whose first block is the `Notice`
(`MsgRow::notice`), and a mention in its text relates no one in attribution, since a notice
relates only its `concerns` there; harness still reads the mention for the turn (Whose turn a
message is). `by`, when given, names who did what the line reports (a review, a merge), a
`Principal`, an account that exists, never `Root`: `by` follows the line's thread as if it had
replied there, so the replies under the line reach it by the thread rule (`Why::Thread`,
attribution's `THREAD`), while the line itself is told only to `concerns`, which leaves out whoever
acted. It reaches no one a mention in a reply could not, so it is allowed wherever `Notify` is.

conversations tells whichever program fills the `notifications` role (attribution, where a
founding seats it; `notifications_contract::seated`) whom each message and reaction concerns and
how strongly: alert where an account's message addresses them (a mention, a direct message, a call
to the room), present-only for a `here` call, quiet for every other relation (a thread, a listen, a
watch, `@agents`, a notice's concerns), for whatever the chain posted and for a reaction, so only
an explicit tag raises a banner or a push. One message alerts an account once: a direct message that
also names its counterpart alerts as `direct`, which stands however the message is edited, and holds
the mention quietly beside it. It relates only an account that may
read the place (`Readers::admit`): a mention of someone outside a direct or kept room relates no
one. A network that seats no program there is told nothing.

A message's notice reads in the words conversations gives it (`worded.rs`, `Words { change }`, answered
to the role alone and only while its recipient may read the place): the conversation's name, then who
said it and what it says, on one line, or what it was told for where it has no text. An account it mentions
reads as `@<name>`, and one of another network as `@<network>/<name>` (`naming_mentions`): the words
come from whom each mention's mark names, never from the text it was typed or delivered as. It opens the message by its
link here, is filed under the resource's program and item, and names the place it was said in as this
program's links spell it, so a reader that opens the place can take its notices down.

It gives the notice as what it is made of too (`Drawn { change }`, `ReportDrawn` at the role), for a reader that
draws it, such as a phone's: whose face, the text alone, the message's first picture by the blobs that hold it, and
the post a typed answer goes out as, whole but for its text: beside the message in a direct conversation, in its
thread anywhere else threads are taken. That post's id is `answer-<the notice's number>`, so an answer sent twice is
one message, and there is none once it stands, in a sealed conversation, or where the recipient may not post. The
room is left out where it was said to the recipient alone, whose name for the place is whoever wrote.
A sealed conversation's notice has no line of the message, which no one here can read: it says why it came, and
carries the message as this program holds it (`MLS_BODIES`) under the name of its form (`SealedPost::FORM`), which
the recipient's device opens (`docs/sealed-rooms.md`, Notices).

conversations tells the role each reaction as an object of its own, kind `reaction`
(`attributed::REACTION`), one for each message, emoji and reacting account (`reaction_id`, whose
root key reads as hex where it holds a `/`, as a namespaced program's does, since attribution
names no object by a `/`): it
relates the message's author for `REACTION`, with the borsh of `Reacted { message_id, emoji }` as
its detail, and taking the reaction back, or deleting the message, withdraws it. A reaction on
one's own message, or on a message no account wrote, relates no one, and a network with no
program at the role takes the reaction all the same. harness delivers it to an
agent only when it ends a message wait, as that wait's wake; otherwise the agent never hears it.

conversations tells the role a notice only for the accounts in `concerns` (`attributed::NOTICE`) and for
a wait watching the room (`WATCH`), never for the room's listeners, a mention or a thread's
participants. Those relations are what each account's notify stream reads, and they pass no turn:
harness passes a notice's turn as any post's, so a notice whose text tags no agent wakes none but a
message wait on its room (Whose turn a message is). An account it concerns is told unless they
turned the room `Off`; a cut to `Mentions` keeps it. The notice's own text (`notice_text`) is one line:
the subject, the status word, the detail and the link, and a row's `text` follows it with its
body's. conversations-view draws the notice as one quiet line: a mark in the status's tone, the subject (a
link when it has one), the status, the detail, and whom it is for, with its body under it as any
message's blocks are drawn.

A notice's `link` is either a whole link (`duck://…`, `https://…`) or a path on the reader's own
chain, `<program>/<tail…>` (`ducklink::path`), which is how a program links, since it can't name
its network's chain. A reader puts its own session's chain in front (`ducklink::on_chain`) and
never takes a chain from the path, so a path can't point at another network.

## Sealed rooms

A direct room between two people, or a members-only room of people, can be sealed, so what its readers write is ciphertext on chain and in every block. Its posts are MLS (RFC 9420) application messages to the room's group, one leaf per reader's device: conversations is the Delivery Service and checks the framing and the leaf table with `mls-check` (`crates/lib/mls-check`); each device does the crypto. Participation still shows: who posts, when, how much, reactions and thread shape. The protocol, end to end: [docs/sealed-rooms.md](../../../docs/sealed-rooms.md).

**Devices.** A device is a person's signing key in identity, and conversations reads there the entry it holds for the resource's program (chat, for a room; identity `PublishDeviceEntry`, `Device`, `Devices`): the X25519 agreement key and the Ed25519 MLS signature key that device's view of that program put there in a frame the device's key signed. Removing the key in identity, or retiring the entry, ends the device in every room: identity raises the account's `Departed` count in the removing op, and a room where that account holds a leaf reads as Behind from that block until its next commit (Commits, below). An entry counts only on a person's device (identity `kind: Person`). `PublishKeyPackages { program, key_packages, last_resort }` publishes the device's KeyPackages (suite 1, its entry's MLS key, `mls_groups::credential(chain id, account)`), kept under that key; `KeyPackages { program, devices }` answers one under each device's current key an add may take. 

**Sealing.** `SealGroup { resource }` seals a conversation for good, or gives a room sealed before MLS its group: the signing device, a reader's with a live entry for the resource's program, becomes leaf 0 at epoch 0 of the group whose id the program names in its `Discussable` answer (chat's `group_id(chain id, room)`), or of `conversations_contract::group_id(chain id, <the resource's key>)` where it names none. An open room is refused, since anyone reads it, and so is one with an agent among its readers. The readers of a resource kept to its members are those of its followers its program counts as members (`RegisterMembers`); a direct one's are its two peers. The other readers count as seated, so the room takes no post until a `Commit` adds their devices.

**It stays with its readers.** What was written there was promised to them, and an open room's group would take no commit. So a `Retell` whose `Discussable` answer opens a sealed conversation to everyone is refused `wrong_state`, and the op of the program that sent it with it; so is one that closes it and names no group any more, since it would open so later. And in a resource whose access names a group only its program says who follows it (`Follow`), closed or not, so nobody becomes a reader, or stops being one, that the program doesn't count.

**Starting again.** `RestartGroup { resource, generation }` ends a conversation's group and founds the next one in the same op, from a live device of a person who reads it: for a group no device can follow any more. `generation` names the one it starts, the current one's plus one, so of two devices that send it at once one starts it. Generation 0 keeps the group id of the place; generation n's place is `<n>//<place>` (`mls_groups::place_at`), so its commits, Welcomes and archive rows never meet an earlier one's. `Group` answers the current group; `GroupAt { resource, generation }`, `CommitsAt`, `WelcomeAt` and `ArchivedAt` answer a named one, an ended one as it ended, and `ArchiveAt { resource, room, … }` archives for generation `room`. `Restarts { resource, from, limit }` answers each generation begun with the seq of the newest message before it (`RESTARTS`, written by the restart). It takes nobody's reading away: the next commit must add every other reader who can be added.

**Device groups and history.** An account's device group for `program`'s sealed conversations, its account MLS key and the secrets its devices share are identity's (identity `FoundDeviceGroup`, `CommitDeviceGroup`, `SetAccountMlsKey`, `ShareSecret`); conversations asks identity for an account leaf's standing (`AccountLeaves`) and keeps none of it. The device groups it kept before (`devices/<program>/<account>/<generation>`) are frozen rows in `src/legacy.rs`: an account none of whose devices has founded its group in identity keeps its account leaf standing on the kept key only while identity counts no departure for it. `Archive { resource, epoch, generation, devices_epoch, sealed }` keeps a room group's state on entering `epoch`, sealed under the current device group's archive key of `devices_epoch`, from a device that holds a leaf of the room and of its account's current device group; the first row for (room, account, epoch) stays. `Archived` answers an account's rows of a room from an epoch to the room's readers; `DeviceGroup`, `DeviceCommits`, `DeviceWelcome` and `ArchiveChain` answer the kept rows, for a device that moves its account to identity and for archive rows sealed under those generations. The protocol: [docs/sealed-rooms.md](../../../docs/sealed-rooms.md).

**Account leaves.** An account may hold one leaf in a room for all its devices, its account leaf, at the device `account/<program>/<account>`. The Ed25519 key that leaf signs under is the account's MLS key identity keeps for the program. `PublishAccountKeyPackages { program, key_packages, last_resort, upload }` publishes a batch of the account leaf's KeyPackages (that key, `credential(chain id, account)`) from such a device, with `upload`, the batch's openmls KeyPackageUpload sealed under the device group's archive key of its current epoch, for the account's other devices to open Welcomes to the batch. The batch replaces every package the account leaf offered; `AccountPool { program, account }` names the device group's generation and epoch it was made under, so a device publishes again when its group has moved on, and `LeafKeys { program, accounts }` answers, for each account in order, the MLS key its account leaf stands on (identity's live one, else the one kept here while identity counts no departure for it, else null), the key a device seats each account's leaf under when it plans a commit. `PoolUploads { program, account, from, limit }` answers the uploads with the generation and epoch that seal each (`AccountUploads` answers the ones kept before identity owned the group); `KeyPackages` answers the packages under the account device like any device's. A commit for an account leaf is framed by any device holding a leaf of the account's device group, and so is its post, `PostAccountMls { at, message_id, message, in_timeline, generation_id }`: the devices share the leaf's sender ratchet, so the first post at a generation id of an epoch stays and another device hears it before it posts again (`PostMls` stays a device leaf's). A commit must add a leafless reader's account leaf once it has KeyPackages, in place of its devices. `AccountKey { program, account }` answers the key kept before identity owned it.

**Seats on an earlier key.** `src/seats.rs` keeps, for each account, the conversations it sits in by its account leaf and the key each leaf stands on, in the op that changes the leaves. `OldSeats { program, after, limit }` answers the asking account the seats that stand on another key than its current one, for its device to move by a `Commit` in each; it answers no other account's. The commit that takes an account's last seat off the key kept before identity removes that key's row and its uploads. An upgrade fills the record for groups committed before it was kept, a page a run.

**Commits.** `Commit { resource, commit, welcome }` takes a PublicMessage commit at the current epoch from the signing device's own leaf, under its current MLS key, with adds (KeyPackages published here, used up; a device whose old leaf the same commit removes may be added again) and removes by value. After it every leaf is a reader's live device and every joinable device of an account seated since the last commit is a leaf; a commit that adds carries its Welcome. A room goes Behind when its readers move, when a key or a device entry of an account holding a leaf stops acting for it (the group keeps identity's `Departed` count of each such account at its commit and reads them again, in one `Departures` read, at each post and `Group` answer), when identity keeps another account key than an account leaf's, or when a device whose Welcome doesn't open sends `Rejoin { resource }` for a leaf of its own (which the next commit must remove, and may add again; a leaf an account holds takes none); a commit clears that. `Group { resource }` answers the group (epoch, leaves with the epoch each was added at, Behind, seated), `Commits { resource, from, limit }` its commits, `Welcome { resource, epoch }` a commit's Welcome.

**A person of another network.** A direct conversation with one has two groups (`src/across.rs`): the one its posts here go to, ordered here, and the copy of theirs, which follows that network's commits in their order and is answered by `GroupThere`, `CommitsThere`, `WelcomeThere` and `ArchivedThere` (`ArchiveThere` keeps its epochs). `Across { resource }` answers the two people, the link, the id the next group takes, how the ask for the other's KeyPackage stands and whether the other network refused this group; `AskKeys { resource }` asks for that KeyPackage and lends this person's, and one asked for before it exists is lent as a device publishes it (`AnswerAsks`). What has to reach the other network goes to the resource's program as `NewsTold`; what arrives comes from it alone, as `TakeNews`, and what the other network refused as `NewsRefused`. A group whose news was refused takes no post or commit until `RestartGroup`. The whole of it: [docs/sealed-rooms.md](../../../docs/sealed-rooms.md), "A person of another network".

**What a sealed room takes.** Its own posts (`PostMls`), `SealGroup`, `Commit` and `Rejoin`, and the ops that carry no text: reactions, `Delete`, `Take`/`Release`/`Break`, `Listen`, `SetNotices`, `Watch` and `ChooseForMany`. `React` there takes only a fully-qualified emoji from Unicode's `emoji-test.txt` (`src/emoji.rs`). Every op of conversations that carries text (`Post`, `PostText`, `Edit`, `EditOver`, `Notify`) is refused `wrong_state`, and so is `ShowWebPage`, since a page named in the clear would say what a sealed message links. A `Relay`, by which chat lands a linked network's write, is taken by what it carries: a sealed post, a delete or a reaction is, a post, a notice or an edit is refused the same way. A direct conversation its program keeps to sealed posts (`RegisterSealing`) holds to all of this before its first group. Only the messages are sealed: a room's seats, name, description, rules, post policy and link are chat's and public, and chat changes any of them there, save that the room stays members-only. `sealed::in_conversation` classes every op in one exhaustive match, so an op added later has to be classed on purpose.

**Posting.** `PostMls { at, message_id, message, in_timeline }` posts a PrivateMessage at the group's current epoch, from a device holding a leaf of the group. It's refused "commit first" while the room is Behind, so nothing is sealed to a group that still holds a gone device. In a direct conversation it is refused until both hold a leaf, since a person without one would never open it: "commit first" while they offer a KeyPackage to add, else naming that they offer none, which no commit mends.

**Reading.** A sealed post is listed once a block carries it: its readers keep its words, its MLS message key and how far they have read by its seq, which only a block fixes. So whatever a reader keeps or compares that place with is as the last block has it: the rows listed, a root's `reply_count` and `last_reply_seq`, `Heads`, `Newest`, `SpokenAt`, `Parts`, `PartHeads`, `Unread`, `Speakers`, `Started` and `MlsSealed`. `MessageById` answers the post from the node's prediction, so its sender hears it is there at once (`src/carried.rs`). Every existing read shows a sealed post as one paragraph, `conversations::SEALED` ("🔒 Sealed message"), so an older reader sees that line. Its notice carries no line of it: it says who wrote and why it reached the one it is for. `MlsSealed { resource, after, limit }` answers the MLS posts past a seq, in seq order, each with its author, message id and epoch; the program whose resource it is reads them as the state stands, since it carries a post to another network in the frame that wrote it. A room sealed before MLS keeps its wraps and ciphertext: `Sealed { resource, seqs }`, `Wraps { resource, devices }` and `Sealing { resources }` answer them, and a device holding its X25519 key opens them as before. `TextSearch` and `TagSearch` leave sealed rooms out, history from before the seal included. Deleting a sealed post drops its ciphertext.

What came before the seal stays plaintext in every block anyone kept.

## Offchain typing permissions

`PrepareLive { resource }` may be submitted by anyone. It refreshes the conversation’s
wildcard grant, its owner’s grant and the caller’s grant if they are a member;
it does not join, listen, mark seen or store typing content. A waiting live view
submits it to establish permissions for an existing room or after reconnect.
Room creation, post-policy/archive changes, membership changes and sealing keep
these grants in sync. Live readers follow who may read the conversation; publishing also
requires post permission and an unsealed room. A removed member’s override is
revoked so the current wildcard policy applies. The program and its view name the live room by the
same function, the contract's `typing_room` (`contract/src/live.rs`): it
maps a resource's key to `typing/<SHA-256 hex>`, within the existing live namespace
bound without imposing a limit on the key, and one room serves the resource and every part of it.
Publishers use `typing/{account}/*`; a track's last segment begins with the part it is typed under
(`typing_part`), and readers watch `typing/*` and show the part they draw. Only generic live permission rows persist, never draft
content or presence. The view uses these tracks for human typing. `Holding::Draft` keeps its tag 1 for
bytes kept before that, and no op stores or emits it.

## Links

A conversation's link is `duck://<network>/@ducktape-industries/conversations/<program>/<kind>/<id>[/<kind:id>…][/<seq>]`:
the resource's program (two segments, `@owner` and name, when its id holds a `/`), kind and id,
each part of its anchor as `kind:id`, and a message's seq last when the link names one.
`link::path` makes the path after the program and `link::of` reads it back, `None` for a path
that names no valid address. Chat's older links put their form before the same path
(`chat/at/...` and `chat/embed/...`, always with a seq): `link::chat_path` makes them and
`link::of_chat` reads them, so the form has one owner.

## The view and its frame

conversations-view (`crates/app/conversations-view`) draws one conversation, opened by its link,
and a view that owns a place embeds it there. What the two hand each other is `frame`, in borsh:
`Given { entry }` is how far the reader had read on entry, and the unread line stands over the first
message after it that they did not write; `THREAD_OPEN` asks the embedder to
open a thread, on the reply `seq` names where one was pressed or linked
(`ThreadOpen { at, root, seq, landing, reply, root_row, unasked }`, `landing` where no press asked and the message the
route named stands in that thread, `reply` where the press asked to write one, `unasked` where the view asks of its own
accord for a topic to stand beside its list (`Given { topics }`), `root_row` the message
the thread stands under as the view draws it, with who it names and the day it is, in bytes the embedder reads nothing of and hands to that
thread's frame as `Given { root_row }`, which shows it while it reads the replies), answered
`ThreadOpened::Opened` when it did and `Below` when the view should open it under its message; `Given { visit }` numbers the visit shown,
and the view stands the reader again where they stood at it; `Given { write }` (`ToWrite { press, at }`)
names where the person last pressed to write and numbers that press, and the frame at that place gives
its composer the keyboard once for each; `SHOWN` tells what is on screen
(`Shown { at, read_to, threads }`) and is never answered; `THREAD_FOLLOWED` (`ThreadFollowed { at, root, followed }`)
tells that the reader of a frame of one thread reads each reply as it comes, or no longer does, and
`Given { followed_beside }` hands that thread to the room beside it, which lights no dot for it; `LANDED` (`Landed { at, seq }`) tells the
embedder once that the view shows the landing its route named in a room or a thread, or could not read
it, so the embedder
drops it from the address, and a route to that room or thread alone then leaves the view where it
stands; `Given { rows }` with `ROWS` lets the
embedder supply rows of its own in pages (`RowsAsk`, answered `Rows`), newest first and as far down
as the screen reaches, each whole under a key of its own, read again from the top on a new revision until a page's `reached`, the
place in the embedder's order of the oldest entry it read, meets the newest place the view read, and with
`said_to`, whom the embedder knows a message there was put to though its words name nobody;
`Given { writes_to }` names whom the words written there go to where the title does not, for the field to ask by;
`Given { hidden }` says the embedder keeps the frame in its tree out of sight, and the view stands no
question and draws nothing until it is shown again; `Given { full_width }` gives words the whole width of its pane;
`Given { topics }` (`Topics { open }`) lays a room out as the list of its topics, a row each, `open` the root of the
thread the embedder shows beside it, or none, where the view then asks for one (`ThreadOpen::unasked`);
`Given { story }` says the conversation is one agent's own work told to one reader, so the view draws
that work as a story; `Given { said_alone }` leaves out the notices nobody replied to and folds what agents say
to one another to a line, so what was said to people stands alone; a row's `Piece::Said` is words of the row's
first actor, drawn as a message, whose links, mentions and marks the row's `blocks` hold: the view never reads
markdown out of the words, since only the embedder knows how they were written. The two views ship on separate Sets, so
a field or variant is only ever appended, never moved or removed, and each side reads a body with
`frame::decode`, which takes the prefix it knows and leaves what a newer side added.

## Link previews

`LinkPreviews { paths, page }` returns `LinkPreviews(PageResponse<(Vec<String>, Option<String>)>)`,
the link_previews contract every program shares (`store::labels`).
Each path is the decoded tail of a link addressed to this program, read as in Links; a seq
names a message of the resource at whichever part it sits. A message's label is
`<place> · <author>: <first line>`, its place named as `PlaceLabel` names it (else
`<kind> <id>`) and whom it mentions named as in its notice. Paths are sorted and
deduplicated; an omitted limit returns one reference, and `next` resumes the same batch.
A notice reads as what it says, without its subject where that is the place's name already, and without its
link. One its program sent is that program's own words and names no author, `<place> · <what it says>`; one
any other account sent keeps its author as every message does (`named_author`).
A missing or unsupported target returns no label. Labels are plain text for the current
reader, not content to copy into a post. Queries are available to anyone.
The same reader checks hold as for other message reads: a deleted or unreadable message has no label.

A program whose own links name a message of a resource's conversation, by the message's number after the resource's
own path, owns that shape: its `link` hook answers it with the `seq`, and it labels the message in these same words
under the name it gives the resource (`linked_message_label` of the contract crate), so a message reads the same
from any program's link. chat (`[room, seq]`), task (`[task, seq]`) and forge (`[repo, change, n, seq]`) do. A
page's link reads a number after the page as a block, so a message of its conversation is named by conversations'
own link alone.

`LinkPreview { path, lines }` returns `LinkPreview(Option<program::preview::Preview>)`: what a
reader shows of one link to this program when it previews it, under the same reader checks. A
message gives its place (named as its label names it) and author, a program's own notice its place alone, as the title and at most
`lines` of its first lines as words, each cut at 512 characters with `…`, whom they mention named
as in its notice; a conversation its place's name; null for a missing, deleted or unreadable
target.
