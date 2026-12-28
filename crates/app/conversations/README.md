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
link to the network that crosspond calls so here (`LinkedAs`), which is how their names are shown. The network may be this one's own name (`Env.chain_id`): `@18@net` is `<@18>` here.
A name that crosspond calls no network by, a network with several links, or an account the place may not name, stays text.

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
Every op that names a thread (`Post`, `PostText`, `Notify`, `PostMls`, `PostMlsFiles`, `Take`, `Release`, `Break`) may name the root or any reply under it: a
reply's seq stands for its root, so a reply to a reply lands under the root, and the root counts
it once. The queries (`Thread`, `Busy`, `Holders`) take the root's seq.

`Post { at, message_id, blocks, in_timeline: true }` posts a reply the resource's
timeline shows too: one message, under its root in `Thread` and at its own seq in `Roots`, so an
edit, a delete or a reaction is the same in both. `PostMls`, `PostAccountMls` and `PostMlsFiles` take the same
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
for no one. A file of a sealed message is none of files' and in none of these (Sealed rooms, Files).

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
its words, nobody speaking in it, still being written down, why it has no words, or that voices are
off here (`Said::Off`): no computer of this network writes them down, so none are coming. Wherever a
message is read as text (`MsgRow::text`, a quote, a link's preview, a notice, a report, search) a
voice reads as its words once there are some, and as its file's name until then. The message's blocks
never change: a machine heard the words and may have misheard them, so the voice stays what was said.

`WriteDown { resource, seq }` has the voices of one message written down, for whoever may read it: one
posted before the network wrote voices down, or one whose words could not be written. Whether it
writes any now is the transcripts program's to say, which reads it off the computers it is placed on
as it is asked, and a network that seats none at the role reads the same (the contract's `says`).
There `WriteDown` is refused, nothing of an ask is kept, and voices read as their files' names. A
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
conversations-view's (its README). A file attached to a sealed message that is not sent yet is kept for its
writer's account beside these, by `KeepFile` (Sealed rooms, Files).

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
conversation's notices that show as new, as they land and are read (view-wire `host.notice_counts`), and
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
listeners, watchers and the agents a post calls are related without being addressed, and are told
quietly unless the person asked for more (Notices, below). The upgrade fills these facts in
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
watch, `@agents`, a notice's concerns), for whatever the chain posted and for a reaction, so unless its
person asks for more, only what calls an account directly raises a banner or a push. A person who wants
more asks the notifications role, which keeps it for them (`AlertMeOf` with this program's name and the
reasons, each `Defined`): `thread`, an answer in a thread they are in or in the discussion of a page or
a task they took part in, whoever wrote it; `listen`, a message that reaches them only because they listen
to its place; and `here`, an `@here`. A message is told as an answer or a call before it is told as
listened to, so every message of the places they listen to takes all three. conversations knows nothing
of the choice, and what a place's level turns off (Who hears a room, above) relates no one, so it
silences those too. One message alerts an account once: a direct message that also names its counterpart alerts as `direct`, which stands however the message is edited, and holds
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
A reply's notice names its thread, by its root's seq, so a reader that read the thread knows the notice read.
A sealed conversation's notice has no line of the message, which no one here can read: it says why it came, and
carries the message as this program holds it (`MLS_BODIES`) under the name of its form (`SealedPost::FORM`), which
the recipient's device opens (A sealed room's protocol, Notices, below).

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

A direct room between two people, or a members-only room of people, can be sealed, so what its readers write is ciphertext on chain and in every block. Its posts are MLS (RFC 9420) application messages to the room's group, one leaf per reader's device: conversations is the Delivery Service and checks the framing and the leaf table with `mls-check` (`crates/lib/mls-check`); each device does the crypto. Participation still shows: who posts, when, how much, reactions and thread shape. What a client does, step by step and byte by byte, is the next section, A sealed room's protocol.

**Devices.** A device is a person's signing key in identity, and conversations reads there the entry it holds for the resource's program (chat, for a room; identity `PublishDeviceEntry`, `Device`, `Devices`): the X25519 agreement key and the Ed25519 MLS signature key that device's view of that program put there in a frame the device's key signed. Removing the key in identity, or retiring the entry, ends the device in every room: identity raises the account's `Departed` count in the removing op, and a room where that account holds a leaf reads as Behind from that block until its next commit (Commits, below). An entry counts only on a person's device (identity `kind: Person`). `PublishKeyPackages { program, key_packages, last_resort }` publishes the device's KeyPackages (suite 1, its entry's MLS key, `mls_groups::credential(chain id, account)`), kept under that key; `KeyPackages { program, devices }` answers one under each device's current key an add may take. 

**Sealing.** `SealGroup { resource }` seals a conversation for good, or gives a room sealed before MLS its group: the signing device, a reader's with a live entry for the resource's program, becomes leaf 0 at epoch 0 of the group whose id the program names in its `Discussable` answer (chat's `group_id(chain id, room)`), or of `conversations_contract::group_id(chain id, <the resource's key>)` where it names none. An open room is refused, since anyone reads it, and so is one with an agent among its readers. The readers of a resource kept to its members are those of its followers its program counts as members (`RegisterMembers`); a direct one's are its two peers. The other readers count as seated, so the room takes no post until a `Commit` adds their devices.

**It stays with its readers.** What was written there was promised to them, and an open room's group would take no commit. So a `Retell` whose `Discussable` answer opens a sealed conversation to everyone is refused `wrong_state`, and the op of the program that sent it with it; so is one that closes it and names no group any more, since it would open so later. And in a resource whose access names a group only its program says who follows it (`Follow`), closed or not, so nobody becomes a reader, or stops being one, that the program doesn't count.

**Starting again.** `RestartGroup { resource, generation }` ends a conversation's group and founds the next one in the same op, from a live device of a person who reads it: for a group no device can follow any more. `generation` names the one it starts, the current one's plus one, so of two devices that send it at once one starts it. Generation 0 keeps the group id of the place; generation n's place is `<n>//<place>` (`mls_groups::place_at`), so its commits, Welcomes and archive rows never meet an earlier one's. `Group` answers the current group; `GroupAt { resource, generation }`, `CommitsAt`, `WelcomeAt` and `ArchivedAt` answer a named one, an ended one as it ended, and `ArchiveAt { resource, room, … }` archives for generation `room`. `Restarts { resource, from, limit }` answers each generation begun with the seq of the newest message before it (`RESTARTS`, written by the restart). It takes nobody's reading away: the next commit must add every other reader who can be added.

**Device groups and history.** An account's device group for `program`'s sealed conversations, its account MLS key and the secrets its devices share are identity's (identity `FoundDeviceGroup`, `CommitDeviceGroup`, `SetAccountMlsKey`, `ShareSecret`); conversations asks identity for an account leaf's standing (`AccountLeaves`) and keeps none of it. The device groups it kept before (`devices/<program>/<account>/<generation>`) are frozen rows in `src/legacy.rs`: an account none of whose devices has founded its group in identity keeps its account leaf standing on the kept key only while identity counts no departure for it. `Archive { resource, epoch, generation, devices_epoch, sealed }` keeps a room group's state on entering `epoch`, sealed under the current device group's archive key of `devices_epoch`, from a device that holds a leaf of the room and of its account's current device group; the first row for (room, account, epoch) stays. `Archived` answers an account's rows of a room from an epoch to the room's readers; `DeviceGroup`, `DeviceCommits`, `DeviceWelcome` and `ArchiveChain` answer the kept rows, for a device that moves its account to identity and for archive rows sealed under those generations.

**Account leaves.** An account may hold one leaf in a room for all its devices, its account leaf, at the device `account/<program>/<account>`. The Ed25519 key that leaf signs under is the account's MLS key identity keeps for the program. `PublishAccountKeyPackages { program, key_packages, last_resort, upload }` publishes a batch of the account leaf's KeyPackages (that key, `credential(chain id, account)`) from such a device, with `upload`, the batch's openmls KeyPackageUpload sealed under the device group's archive key of its current epoch, for the account's other devices to open Welcomes to the batch. The batch replaces every package the account leaf offered; `AccountPool { program, account }` names the device group's generation and epoch it was made under, so a device publishes again when its group has moved on, and `LeafKeys { program, accounts }` answers, for each account in order, the MLS key its account leaf stands on (identity's live one, else the one kept here while identity counts no departure for it, else null), the key a device seats each account's leaf under when it plans a commit. `PoolUploads { program, account, from, limit }` answers the uploads with the generation and epoch that seal each (`AccountUploads` answers the ones kept before identity owned the group); `KeyPackages` answers the packages under the account device like any device's. A commit for an account leaf is framed by any device holding a leaf of the account's device group, and so is its post, `PostAccountMls { at, message_id, message, in_timeline, generation_id }`: the devices share the leaf's sender ratchet, so the first post at a generation id of an epoch stays and another device hears it before it posts again (`PostMls` stays a device leaf's). A commit must add a leafless reader's account leaf once it has KeyPackages, in place of its devices. `AccountKey { program, account }` answers the key kept before identity owned it.

**Seats on an earlier key.** `src/seats.rs` keeps, for each account, the conversations it sits in by its account leaf and the key each leaf stands on, in the op that changes the leaves. `OldSeats { program, after, limit }` answers the asking account the seats that stand on another key than its current one, for its device to move by a `Commit` in each; it answers no other account's. The commit that takes an account's last seat off the key kept before identity removes that key's row and its uploads. An upgrade fills the record for groups committed before it was kept, a page a run.

**Commits.** `Commit { resource, commit, welcome }` takes a PublicMessage commit at the current epoch from the signing device's own leaf, under its current MLS key, with adds (KeyPackages published here, used up; a device whose old leaf the same commit removes may be added again) and removes by value. After it every leaf is a reader's live device and every joinable device of an account seated since the last commit is a leaf; a commit that adds carries its Welcome. A room goes Behind when its readers move, when a key or a device entry of an account holding a leaf stops acting for it (the group keeps identity's `Departed` count of each such account at its commit and reads them again, in one `Departures` read, at each post and `Group` answer), when identity keeps another account key than an account leaf's, or when a device whose Welcome doesn't open sends `Rejoin { resource }` for a leaf of its own (which the next commit must remove, and may add again; a leaf an account holds takes none); a commit clears that. `Group { resource }` answers the group (epoch, leaves with the epoch each was added at, Behind, seated), `Commits { resource, from, limit }` its commits, `Welcome { resource, epoch }` a commit's Welcome.

**A person of another network.** A direct conversation with one has two groups (`src/across.rs`): the one its posts here go to, ordered here, and the copy of theirs, which follows that network's commits in their order and is answered by `GroupThere`, `CommitsThere`, `WelcomeThere` and `ArchivedThere` (`ArchiveThere` keeps its epochs). `Across { resource }` answers the two people, the link, the id the next group takes, how the ask for the other's KeyPackage stands and whether the other network refused this group; `AskKeys { resource }` asks for that KeyPackage and lends this person's, and one asked for before it exists is lent as a device publishes it (`AnswerAsks`). What has to reach the other network goes to the resource's program as `NewsTold`; what arrives comes from it alone, as `TakeNews`, and what the other network refused as `NewsRefused`. A group whose news was refused takes no post or commit until `RestartGroup`. The whole of it: A person of another network, in the next section.

**What a sealed room takes.** Its own posts (`PostMls`, `PostAccountMls`, `PostMlsFiles`), `SealGroup`, `Commit` and `Rejoin`, and the ops that carry no text: reactions, `Delete`, `Take`/`Release`/`Break`, `Listen`, `SetNotices`, `Watch` and `ChooseForMany`. `React` there takes only a fully-qualified emoji from Unicode's `emoji-test.txt` (`src/emoji.rs`). Every op of conversations that carries text (`Post`, `PostText`, `Edit`, `EditOver`, `Notify`) is refused `wrong_state`, and so is `ShowWebPage`, since a page named in the clear would say what a sealed message links. A `Relay`, by which chat lands a linked network's write, is taken by what it carries: a sealed post, a delete or a reaction is, a post, a notice or an edit is refused the same way. A direct conversation its program keeps to sealed posts (`RegisterSealing`) holds to all of this before its first group. Only the messages are sealed: a room's seats, name, description, rules, post policy and link are chat's and public, and chat changes any of them there, save that the room stays members-only. `sealed::in_conversation` classes every op in one exhaustive match, so an op added later has to be classed on purpose.

**Posting.** `PostMls { at, message_id, message, in_timeline }` posts a PrivateMessage at the group's current epoch, from a device holding a leaf of the group. It's refused "commit first" while the room is Behind, so nothing is sealed to a group that still holds a gone device. In a direct conversation it is refused until both hold a leaf, since a person without one would never open it: "commit first" while they offer a KeyPackage to add, else naming that they offer none, which no commit mends.

**Files.** A file of a sealed post is locked on its writer's device before any of it leaves, under a key drawn for that file alone, and only the post says the key, the name, the type and what else is known of the file (Every form). files holds nothing of it: its chunks are put as blobs of kind `chunk`, and `PostMlsFiles { at, message_id, message, in_timeline, generation_id, files }` posts the message and names them in the same op, each file by its chunks and by the name it was kept under till then, if any, so a post is never there without its files. With a `generation_id` it posts as `PostAccountMls`, without one as `PostMls`, and is refused as they are. conversations holds the chunks on a line of the message's until its `Delete` (`src/sealed_files.rs`), and says that no block of its reads one. A file attached to a message that is not sent yet is kept by `KeepFile { kept_as, chunks }`, for the sender's account under a name the client chooses, so it stays while its uploader ends its own custody and the post may go from another of the account's devices. The name is the file's, not the message's: a draft joined from two devices' words goes under an id neither file was kept under, so the client carries each file's name with it, and nothing but that name lets go of the file. The post says it (`PostedFile::kept_as`) and takes the file over; `DropFile` says it where the file goes with no message. A client that posts as soon as the chunks are put needs neither. `KeepFile` and `PostMlsFiles` refuse a file past files' `FileLimit`, and a chunk that is of another kind, larger than 1 MiB or not on the network. How many files a message has, how large each is and which are the same locked bytes stays open to everyone, as who wrote it and when does. `SealedOnly { resource }` says whether the resource's program keeps the conversation to sealed posts (`RegisterSealing`) before it has a group, for a client that puts a file before the first message starts one.

**Reading.** A sealed post is listed once a block carries it: its readers keep its words, its MLS message key and how far they have read by its seq, which only a block fixes. So whatever a reader keeps or compares that place with is as the last block has it: the rows listed, a root's `reply_count` and `last_reply_seq`, `Heads`, `Newest`, `SpokenAt`, `Parts`, `PartHeads`, `Unread`, `Speakers`, `Started` and `MlsSealed`. `MessageById` answers the post from the node's prediction, so its sender hears it is there at once (`src/carried.rs`). Every existing read shows a sealed post as one paragraph, `conversations::SEALED` ("🔒 Sealed message"), so an older reader sees that line. Its notice carries no line of it: it says who wrote and why it reached the one it is for. `MlsSealed { resource, after, limit }` answers the MLS posts past a seq, in seq order, each with its author, message id and epoch; the program whose resource it is reads them as the state stands, since it carries a post to another network in the frame that wrote it. A room sealed before MLS keeps its wraps and ciphertext: `Sealed { resource, seqs }`, `Wraps { resource, devices }` and `Sealing { resources }` answer them, and a device holding its X25519 key opens them as before. `TextSearch` and `TagSearch` leave sealed rooms out, history from before the seal included. Deleting a sealed post drops its ciphertext and lets go of its files.

What came before the seal stays plaintext in every block anyone kept.

## A sealed room's protocol

This is all a client needs to read and write a sealed room, whoever wrote it: every step is a frame or
a query of a program, and what stays on the device is the keys. The app's views and the command
`ducktape-sealed` (`crates/sdk/ducktape-sealed`) are such clients, over the same libraries
(`crates/lib/mls-member`, `crates/sdk/mls-view`, `crates/sdk/conversations-sealed`,
`crates/sdk/chat-sealed`, and `crates/sdk/email-sealed` for a mailbox's), and neither has a way in that
another lacks.

conversations is the Delivery Service: it keeps the group's commits, Welcomes, KeyPackages and posts,
and checks their framing and the leaf table. chat, whose room it is, says who reads it and what its
group is called. identity is the Authentication Service: it holds each device's key-signed entry.
Every device does its own crypto; the clients named here do it with openmls 0.9.2
(`crates/vendor/openmls`).

An address of email has a sealed conversation too, whose readers email names and whose posts carry the
address's keys alone (email's guide, A client of a mailbox); what stands below of a room holds for it.

### What it guarantees

- Only a device that is a leaf of the group at a post's epoch opens it. conversations, the validators
  and anyone holding a block see ciphertext.
- A device joins at the epoch whose commit added it and reads from there on. Posts from before it
  joined open on it only through its own account's archive (Your devices and history, below);
  no other account's device opens them.
- No date shuts a device out: an offer to join ends when its device's key changes or leaves, never
  because time passed.
- A conversation none of whose devices can go on is started again and written in at once (Starting
  again, below). What came before opens on a device that already had it, on the others of its account
  once that one lets them into its device group, and by the account's recovery words.
- Whoever holds an account's recovery words opens every post its devices could open while the words
  stood on the account (The recovery words, below), and nothing sealed after they were taken off.
- A device removed by a commit opens nothing posted after that commit. A device whose key
  identity no longer holds, or whose chat entry went, is removed before the room takes another
  post.
- A room with an agent among its readers is never sealed: an agent runs on the network.
- A sealed room stays its members': it is never opened to everyone, archived or not. conversations
  refuses the change and chat's own goes with it, so a room for everyone is a new one.
- A direct room of two people takes nothing in the clear, on one network or between two. What is
  written before it can be sealed waits on the writer's device.

### Devices: identity's device record

A person's signing key (a device: `identity::Get` holds it) carries a record with one entry per
program that keeps device keys on it: `PublishDeviceEntry { kind, program, agreement_key,
mls_signature_key, signature }`. The frame that carries it is signed by the device's key, and that
is the signature the entry needs: `signature` is empty. A `signature` that is not empty, as older
clients send, must be the key's under
`ducktape/view-sign/v1` over `device_entry_statement(program, chain id, account, key,
agreement_key, mls_signature_key)`. Publishing again replaces the entry, under the program's current id
or one it was renamed from (identity's `Device::entry_for`); `DeviceEntry` and `DeviceEntries` read
the one entry that serves a program across renames. `RetireDeviceEntry` drops one; `remove_key` and
`revoke` drop the whole record. Each drop raises the account's `Departed` count in identity in the
same op, which conversations reads at every post (The group, below). `Devices { account, page }` lists an
account's records; `Device { key }` reads one.

A room's devices are entries for its program, chat. chat's entry holds the device's X25519 agreement
key (the key old wraps were sealed to, kept so pre-MLS history still opens) and its Ed25519 MLS signature key. conversations counts an entry only on a
person's device (`kind: Person`, held by a User account): KeyPackages, commits and every check
below read that one rule (mls-groups' `Admits::People`; files passes `PeopleAndNodes` for its
company folders, which also seats a `Node`-kind device).

### KeyPackages

`PublishKeyPackages { program, key_packages, last_resort }` publishes one-time KeyPackages, and a
last-resort one that replaces the device's last, for the device whose key signs the frame. Each
is of cipher suite 1, its leaf signs with the device's chat MLS key, and its basic credential is
`mls_groups::credential(chain id, account)`. An add takes a one-time one up; it takes the last-resort
one only once none is left. KeyPackages are kept under the MLS key they were made for, and
`KeyPackages { program, devices }` answers, for each device, one under its current key, so a device that
replaces its entry is never added with a stale one. A client keeps 8 one-time ones and a last-resort
one offered, and publishes 8 more when conversations offers it only its last resort.

Suite 1 (X25519) stays for every sealed room and direct room until draft-ietf-mls-pq-ciphersuites is
final: a room keeps the suite it was opened with, so one opened on the draft would keep a number that
changes. The hybrid suite then comes under the number it gives, in `mls_member::SUITE` and the check of
`mls_groups` that refuses any other, and in the same release of every client that holds the rooms' keys.

A package stands until its device's MLS key changes or its device leaves, and nobody refuses one for
its age: not the program, not the committer, not the device that joins by it. The program insists
that a commit add every reader who can be added, so were a device to refuse an old package the
program still counts, no commit could satisfy both and the room would take no post again.

### The group

Each op and query here takes the room's `resource` (chat, `room`, its id). `Group { resource }` answers
the room's group: its id, its epoch, its leaves (device key, account, MLS key, and `added`, the epoch
whose commit added the leaf, whose Welcome it joins by), whether it is Behind, and the accounts seated
since its last commit. The id is the one chat names as conversations asks it (`Discussable`):
`chat_contract::group_id(chain id, room)`, and in a direct room with a person of another network the
same over this network's id, since two networks may hold one chain name.

- `SealGroup { resource }` seals a room, for good, or gives a room sealed before MLS its group.
  The device that signs it, a reader's with a live chat entry, becomes leaf 0 at epoch 0. The
  other readers count as seated, so the room is Behind until a commit adds their devices.
- `Commit { resource, commit, welcome }` moves the group to its next epoch. `commit` is an RFC
  9420 PublicMessage at the current epoch from the signing device's own leaf, its path leaf (if
  any) under that device's current chat MLS key, its proposals by value, adds and removes only.
  A leaf belongs to its account's MLS key: a device that changed its signing key and publishes the
  same MLS key under the new one commits from the leaf it held and takes it over in that commit.
  Another device's commit takes such a leaf out and adds the device again.
  Each add is a KeyPackage a reader's device published here; a device whose old leaf the same
  commit removes may be added again in it. After it every leaf is a reader's live device that
  hasn't asked to rejoin (`Rejoin`, below), and every device of an account seated since the last commit that holds
  KeyPackages is a leaf. A commit that adds carries the Welcome. It clears Behind.
- A room goes Behind when its readers move (chat's `SetMembership`, joining or leaving a
  members-only room). A direct room's readers are its two peers, a members-only room's the
  accounts seated in it, so an owner who left reads it no more; chat says so to conversations by
  `Follow` for each seat, and again for all of them as an open room goes members-only. It also
  reads as Behind from the block a key or a device entry of an account holding a leaf stops acting
  for it. conversations keeps identity's `Departed` count of every such account at each commit and reads
  the counts again, in one `Departures` read, at each post and each `Group` answer: a count that
  moved holds the room until its next commit, which checks every staying leaf live against
  identity.
- `PostMls { at, message_id, message, in_timeline }` posts a
  PrivateMessage at the current epoch, from a device that holds a leaf of the group. It is
  refused "commit first" while the room is Behind, so nothing is sealed to a group that still
  holds a gone device. `PostMlsFiles` posts the same with the locked files the message attaches.

### Starting again

A group whose every leaf's device is gone, or that a commit no device can follow has broken, is
started again: `RestartGroup { resource, generation }`, from a live device of a person who reads the
conversation. In one op the group ends and the next one is founded with that device as leaf 0, the
other readers counting as seated, so the next commit must add each of them who can be added and
nobody loses their reading. That device commits and posts by its own leaf and adds its account's
leaf beside it, so it needs no other device of its account, let in to their device group or not. `generation` names the one being started, so of two devices that start
it at once one does and the other is refused, reads the new group and is added to it. Whether a
generation began is the chain's to say: a device cut off before it heard reads the group again, and
if it has not begun sends the op again for the MLS group it had founded, which is the right one
whichever of the two ops lands.

- The first group is generation 0, under the id its program gives. Generation n's place is
  `<n>//<place>` (`mls_groups::place_at`), so its group id, commits, Welcomes and archive rows never
  meet an earlier generation's, whose epochs also count from 0. A place never holds `//`.
- `Group` answers the current one, so a reader that knows no generations stays right. An ended one
  is kept as it ended: `GroupAt`, `CommitsAt`, `WelcomeAt` and `ArchivedAt` name the generation they
  read. A device reads the ended ones it was in first, then enters the current one.
- `ArchiveAt` keeps a row for the generation it names, since a device may still owe the last epochs
  of one that ended.
- `Restarts { resource, from, limit }` answers each generation begun with the seq of the newest
  message before it, for a client to show where a new one began.
- A device that is not in the group starts it again by itself, once for a group in each run, when
  nobody is left who could let it in (`Standing::lost`). There are two such cases. No leaf is live: no
  device of any leaf's account publishes that leaf's MLS key, and no account holds it as its key. Or
  the device's own account has its leaf there and no other device: no reader adds an account that has
  its leaf, and only another device of the account could hand on the state this one lacks. An account
  key replaced by a device that entered with the others asleep counts as gone, though a sleeping one
  may still hold it: starting again takes nothing from that device, and what it held opens on the
  others once it wakes. In any other case a room only being read waits, since the program cannot tell a
  broken group from a device that is asleep. A person's message does not: a device that sends in a
  room it has not joined reads the group once more and, if it stands where it stood, starts it again
  and posts there.

identity's device groups had this shape first, with their own generation in the key, and pass
generation 0 here. files starts another folder beside a lost one instead, or deletes it at a press (`SealFolderBeside`,
`CloseSealed`, `crates/app/files/README.md`), since each of its files is sealed under its path and
the group's key, which another group does not have.

`mls-check` (`crates/lib/mls-check`) is how conversations reads the bytes: a KeyPackage's suite, leaf key
and credential; a commit's group, epoch, committer, path leaf, adds and removes; an application
message's group and epoch. It decrypts nothing.

### Reading

A sealed post is listed once a block carries it, in every read but `MessageById`, which answers it from
the node's prediction as it answers a plain one (`src/carried.rs` in conversations). Its readers keep
its words, the message key they used and how far they have read by its seq, and a predicted seq can
change when the block lands. Its sender asks for it by its id, so the post counts as sent without
waiting for the block. Every answer a reader keeps its place by moves with the block too: what is
unread, the newest message, and a root's newest reply and how many it has. Only the notice comes with
the prediction. A press on one may open the conversation a moment before the message is listed, and a
press on a sidebar row that holds one reads it once the conversation lists it.

`MlsSealed { resource, after, limit }` answers the room's MLS posts past seq `after`, in seq
order with thread replies among them, each with its author, message id and epoch. `Commits {
resource, from, limit }` answers the commits from an epoch on, and `Welcome { resource, epoch
}` the Welcome a commit carried. A device catches up by applying commits in epoch order,
interleaved with the posts by seq, so each post opens at its epoch. Every other read shows a
sealed post as `conversations::SEALED` ("🔒 Sealed message"); `TextSearch` and `TagSearch` leave sealed
rooms out, and a sealed post's notice says who wrote it and why it reached its reader, with no line
of it.

The plaintext of a post is `SealedPost { message_id, said }` (conversations' contract), `said` its blocks
and what opens each file they attach, so a post's text is bound to its id: the one its author's network keeps it under. A post of another network is a copy
here, under chat's id for it (`chat_contract::copy_id`), and is opened as the id it was copied from
(conversations-sealed's `written_as`). The author the network names for it must be the account the
MLS sender's credential names, or the post is not theirs. A device keeps what it opened, sealed under
a key of its own, since MLS lets each message key be used once. Each post opens by itself: one that
does not open closes no other.

### Rooms sealed before MLS

A room sealed with the earlier scheme (`Seal`, `Rekey`, `Wrap`, per-epoch keys wrapped to each
device's X25519 key) keeps its wraps and its ciphertext. `Sealed { resource, seqs }`, `Wraps {
resource, devices }` and `Sealing { resources }` still answer them, and a device holding its
X25519 key opens them as before. Those ops are gone: the room takes no new post until a device
gives it a group with `SealGroup`, and from then on it is an MLS room.

### Your devices and history

An account's devices for a program form one more MLS group, its device group. identity owns it
(`crates/system/identity/README.md`, Device groups), with that account as its only reader:
`FoundDeviceGroup { program, generation, chain }` starts a generation from a device of the
account, which becomes leaf 0; any live device of the account may start the next one, in the
current one or out of it. `CommitDeviceGroup { program, commit, welcome, chain }`
commits to it and carries `chain`, the archive key of the epoch it leaves sealed under the
archive key of the epoch it makes (`DeviceGroupChain`), so a device that joins at any epoch walks
the chain back to every earlier archive key. identity also keeps the account's MLS key for the
program (`SetAccountMlsKey`) and the secrets its devices share by name (`ShareSecret`), and a key
or a device entry that leaves marks the group behind if it held a leaf of the current generation,
and retires the account key in the removing op if it held one of any generation from the key's to
the current one. conversations asks identity (`AccountLeaves`, `Departures`) and keeps none of it.

The device groups conversations kept before identity owned them (`devices/<program>/<account>/<generation>`)
stay as frozen rows (`crates/app/conversations/src/legacy.rs`). `DeviceGroup`, `DeviceCommits`,
`DeviceWelcome`, `ArchiveChain`, `AccountKey` and `AccountUploads` still answer them, for a device
that moves its account and for archive rows sealed under those generations. A device moves its
account by founding, in identity, the generation after the one kept here, with the kept
generation's last archive key, if it holds it, sealed under the new first one as `chain`, so every
archive row's (generation, epoch) stays unambiguous, and by setting a new account key there. The
account's seats then move to that key (Moving an account's seats, below), and the commit that moves
the last one lets the account's kept key and uploads go. An account none of whose devices has done
so keeps its account leaf standing on the kept key while identity counts no departure for it; its
first departure ends that, and the next commit of each room removes the leaf until a device moves
the account.

When a device enters an epoch of a room, it keeps the room group's state from before it opens any
post of that epoch. The state is written to the client's own store, sealed under a key of this device,
before the member that entered the epoch is saved: a client closed at
any moment has either not entered the epoch or has the state to send. It is sent beside the reads,
never holding a read for it, as `ArchiveAt { resource, room, epoch, generation, devices_epoch,
sealed }`, `room` being the generation of the room's group the epoch is of, sealed under the current
device group's archive key of `devices_epoch`. The device lets the state go in two cases alone: the
chain took it, or the chain refuses it and the account holds no leaf in that group, which it then
never will take. The writer holds a leaf of the room and of its account's
current device group; the first row for (room, account, epoch) stays and a later one is taken
without writing, since every device of the account enters the same epochs. `Archived` answers an
account's rows of a room from an epoch to the room's readers. Another device of the account opens
that epoch's posts from the row, its own account's posts included (openmls's virtual-clients-draft
feature decrypts a post from the snapshot's own leaf), and processes the commit that leaves it.

The archive key of the device group's epoch d is that epoch's exporter, and what is sealed under it is
under Every form, below.

### Notices

A notice of a sealed post says who wrote and why it came, for the program that words it cannot read the
post. Beside that it carries the post's MLS message and the name of the form it holds
(`notifications_contract::Sealed`; conversations' is `SealedPost::FORM`), which the network shows the
same readers in `MlsSealed`. The device opens it:

- A device lends a reader of a room (mls-keys' `Lend`, `Member::reader`) once it has read the room on to
  its group's current epoch, once an epoch in each run. The reader opens every post that comes
  after in that epoch, one the client itself heard first included, for a push may be worded after the
  client read its post. A device that takes no reader still reads its rooms, and is asked again as it next reads
  one. It lends rooms alone, never a device group.
- `crates/sdk/sealed-notice` answers the words of a sealed notice from a lent reader. It takes them only
  if the message opens to a post by the notice's author with the notice's message id, as a row is opened.
- What cannot be opened reads in the network's words: a room not opened since the device kept readers, one
  whose group moved on while its client was closed, a form the build does not know, or a post of another
  network, whose notice gives its author and its id only as they are here.

Where a device keeps its readers, and when the system lets them be read, is its client's. One that words a
notice on a locked phone keeps them readable while it is locked, so whoever takes them from such a phone
reads what those rooms said since the readers were lent, in that epoch, and can write nothing.

### Account leaves

An account may hold one leaf in a room for all its devices instead of one per device. The leaf is
the device `account/<program>/<account>`, and its Ed25519 signature key is the account's MLS key
for the program, which identity keeps with the device group.

- identity's `SetAccountMlsKey { program, generation, epoch, mls_signature_key, sealed }` sets
  that key, from a device holding a live leaf of the device group at its current epoch, while the
  group is not behind. `sealed` is the signing key sealed under the device group's archive key of
  that epoch, so every device of the group, and one that joins later through the archive chain,
  signs the account leaf. A new key replaces the old one.
- `PublishAccountKeyPackages` publishes a batch of the account leaf's KeyPackages from such a
  device, with its KeyPackageUpload sealed under the device group's archive key of the current
  epoch. The batch replaces every package the account leaf offered and is kept with the group's
  generation and epoch (`AccountPool`), so a device publishes again when its group has moved on
  and no package made for an earlier state of the group is handed out. `PoolUploads` answers the
  uploads in order with the generation and epoch that seal each, so every other device of the
  account retains each package's seed and opens a Welcome to it.
- A commit of the account leaf is framed by any device holding a leaf of the account's device
  group (`mls_groups::acts_for`); a commit must add a leafless reader's account leaf once it has
  KeyPackages.
- The devices share the account leaf's sender ratchet, so its posts go as `PostAccountMls` with
  the generation id openmls gives each one (`create_unconfirmed_message`). The first post at a
  generation id of an epoch stays; a device refused there hears the other's post, which moves its
  ratchet on, and posts again. It confirms its own post only once the chain took it.
- `Rejoin` is taken only from a device holding a leaf of its own. A leaf an account holds takes
  none: a device that cannot derive an epoch opens it from the archive row another device of the
  account wrote, so one device's trouble never unseats its account.
- Removing a device that could open the account key, one holding a leaf of the generation the key was
  set at or a later one, retires it (identity, in the removing op). The account
  leaf is then no live device: a commit removes it, or adds it again by KeyPackages under a new
  key, and no post lands in a room that holds it. A device of the group sets the new key only once
  the group has committed the removed device out, and rotates the account leaf in place: a commit
  of the account leaf whose path carries the new key (openmls `build_with_new_signer`), under the
  device group's new emulation epoch, which the removed device never held.
- The key signs only MLS content, never a chain frame: each device's own signing key frames.

### Handing the account to a new device

An approved device sends and reads what comes next by itself, with every other device of the account
asleep. Only what was sealed before it came can wait for a device that holds it, since a secret
reaches a device only from one that has it.

- Every device offers its KeyPackages in identity whenever its client runs, in the group or out of it,
  so whichever device commits next can add it.
- A device outside its account's group is added by a device of the group whose client runs. At its
  person's press it does not wait for that: it starts the next generation itself, sets the account's
  key there, and adds the devices that offered themselves. It acts at a press alone, and only once it
  has read the group again and is still not in it, so two devices awake at once never start
  generations against each other. What counts as a press is the client's to say: in the app it is opening
  a room that reads as sealed or sending in one, and with `ducktape-sealed` it is sending a message,
  sealing a room or typing the recovery words, never only reading. A new generation carries over what
  its founder holds, so where another device of the account is awake, letting that one add the new one
  opens the old messages at once, and a press opens them as the others come by.
- The rooms it holds the state of it goes on in at once, moving the account's seat (below). In a room
  it does not hold, any member's next commit seats the account's new key, and its own person's first
  message starts the room again.
- A client that lost or replaced its keys is such a device under a signing key the account already has:
  its entry names keys it no longer holds, so it publishes the ones it does. A client that runs on by
  itself does that once in a run with nobody pressing, so two clients on one signing key never take
  the entry from each other by themselves; one that runs at a command asks its person first.
- A device that held an earlier generation shares that generation's last archive key with the others
  once it is in the new group (`ShareSecret` under `share_name(<device group place>)`, the plaintext
  a founding carries: generation, epoch, key), so they open what was archived before they came.

### The recovery words

A person who has lost every device has no device to be handed the account by. Their recovery words
stand in for one: 12 words that hold 16 random bytes, from which a 32-byte secret is derived, or on
an older paper 24 words that are that secret's own bytes. The secret is a signing key of the account
and derives, under a label of its own, an X-Wing key (X25519 and ML-KEM-768 together, since what is
sealed to it stays on a public chain). Whoever makes the words publishes the public half, in a frame
the words' own key signs (identity's `PublishRecoveryKey`).

- Once a device is in its account's group and before it archives anything, it leaves the group's archive
  key of that epoch to every recovery key that holds none (`RecoveryKeysToSeal`, `SealToRecoveryKey`;
  HPKE base mode, its info naming the network, the account, the program, the generation and the epoch).
  So nothing is archived under an epoch the
  words cannot reach, and a seal one device missed the next one leaves. Words made while no client of
  the account runs are covered the next time one does, and a device lost before then leaves nothing for
  them.
- As the words are typed on a new device, its client adds the device's key to the account by the words'
  consent where it isn't on it yet, reads the rows left for the words' key (`RecoverySeals`) and opens
  them, a program's under the id `KeptAs` answers. It keeps neither the words nor their secret.
- The new device takes an opened archive key as one of a group it held: its press starts the next
  generation, which carries the newest over, and it shares the others with the account's later devices as
  any device that held them does. The lost devices still count as live until the person removes them,
  which is why it takes the press.
- Taking the recovery key off the account counts as a device leaving: the next commit moves the group
  to an epoch the words never held, the account's key is replaced and every seat moves to it. So does
  a recovery key that publishes another sealing key.
- A device the words let in holds what they opened before it holds a leaf. So while words stand on
  the account, any key taken off it moves the group on, whether or not it held a leaf.
- A recovery key that takes no seal (its sealing key is not one of the scheme it names, or the scheme
  is unknown here) is logged and passed over, and the account's others are sealed to.

### Moving an account's seats

An account leaf in a room stands on one account key, and no post lands in a room whose leaf stands
on another key than the current one. So a device that sets a key also moves every seat.

- A device of the group sets a new key when identity holds none, when a departure retired the last
  one, and when the one there cannot be opened from this device's chain. Before it replaces a key it
  can open, it shares that key's secret with the account's devices (`ShareSecret` under
  `share_name(key)`), so any of them can finish the moves.
- conversations keeps which rooms each account sits in by its account leaf, and the key each leaf
  stands on (`crates/app/conversations/src/seats.rs`), in the op that changes the leaf. `OldSeats { program,
  after, limit }` answers the asking account's seats that stand on another key than its current one,
  a page at a time, and answers no one else.
- A device walks `OldSeats` each time its client starts and each time the group moves. For each seat it
  takes the key it stands on from this device's store, the shared secrets or the row kept before
  identity, and commits the room, which rotates the leaf in place. A
  seat whose key it cannot open it leaves, for another device of the account or for the peer: every
  member's next commit in the room adds the account's current leaf and removes the old one.
- An upgrade fills that record for the groups committed before it was kept, a page a run.

### A person of another network

A direct room with a person of another network is sealed like one between two people here, and each
writes and reads from any device they approved, with all of the other's asleep. MLS needs one order of
commits, and two networks have none in common, so the room has two groups, each ordered by the
network whose person posts to it. Neither person waits for the other network to order anything.

- **Ours** is the room's group here, as above. **The copy** is theirs: its commits arrive in their
  order and conversations keeps them under the key `there/<root key>`, answered by `GroupThere`,
  `CommitsThere`, `WelcomeThere` and `ArchivedThere` (`conversations/src/across.rs`). A post is of its
  author's group. A device reads both, each on its own, and archives the epochs of both for its
  account (`ArchiveThere`).
- **The other person sits in our group by their account leaf alone**, whose key their account's card
  carries (identity's `Crossing.keys`, named by the protocol a program fills, since program ids
  differ between networks). A device removed there retires that key, and identity has the changed card
  brought to every linked network. Our group reads as Behind from the block the card lands, so the
  next post waits for a commit that takes the old leaf out.
- **The key to invite by** is asked of the other network's program, not of a device: `AskKeys` lends
  this person's reusable account KeyPackage and asks for the other's. A person who has none yet is
  answered for as a device of theirs publishes one (`AnswerAsks`). Only the reusable package
  crosses, so `account_packages` publishes one in each batch beside the one-time ones, and a device keeps
  its keys past the first Welcome (`join_added`), where openmls would let them go. The other network
  goes on inviting by the one it was lent after this account published others, so a device approved
  since must open it with every older one asleep: the device that makes a reusable package first leaves
  its keys for the account's devices (identity `ShareSecret`, named by the SHA-256 of the package), and a
  device whose Welcome does not open, and which no archive recovers, holds the keys left for the package
  the commit adds its account by (`hold_added`, mls-keys `hold_package`) and joins by the Welcome again.
- **What crosses** is news of a group (`News`: `Asked`, `Lent`, `Committed`, the commit at epoch 0
  starting the copy) and each post's MLS message. chat carries them as the `news` and `sealed`
  messages of `crosspond/messaging`, and takes them only from the program filling that role there,
  since a packet an account sends by itself is not in its network's order.
- **The copy's keeper judges order alone**: the group, its epoch and that the bytes read. Who may sit
  in it is judged by the network that orders it, and by the devices that open it. A post sealed just before its
  reader's device was removed is kept, since its ciphertext is public already and refusing it would only
  lose it.
- **A group whose news the other network refused** takes no more: `PostMls` and `Commit` are refused
  there naming `RestartGroup`, and the device that posts next starts the next generation, which the
  copy follows whatever state it is in.
- **No file crosses.** `PostMlsFiles` is refused `wrong_state` in such a room, and nothing is posted: a
  sealed post crosses as its MLS message, which `crosspond/messaging` carries with no blob beside it, and
  a post held there until its chunks came would meet a group that has moved on. The words alone go.
- **While it cannot cross** a post waits with its writer, with the reason. The app keeps it and sends it
  by itself while Chat is open (chat-view's README, Posting); a client that does not run on says why and
  sends nothing. Nobody asks first what the other network runs: the ask for a key goes, and a network
  that cannot take it refuses it, as it refuses any message it does not know. chat holds back one ask alone, from a network
  that takes no changed cards, since it would never hear of a removed device, and a network asked by such a
  one refuses it. An ask refused before the other network had told that it takes them stands as
  `KeysAsked::Untaken`, and is made again by itself once chat's `SealsAcross` says it has. One refused
  after that is `Refused`, with why, and the post is refused with it, since that may never end; sending
  it again asks once more. Over a closed link the post is refused too.
- **An account of another network is a person** unless its card says it is an agent or a program. A
  network too old to say so leaves it a person, and the post waits.
- A room of several people linked to another network is not sealed.

### What a client does

A client is whatever holds one of a person's signing keys and sends frames with it. It needs an MLS
library (RFC 9420) with virtual clients, random bytes, and a place of its own where its state lies
sealed between runs. That state is one account's on one network: a signing key can leave an account and
join another, whose uploads and device groups are counted from their own start, so a client keeps each
apart. No two processes may use one such state at once: an MLS state used twice seals two
messages with one key. And whatever a device sends that moves a group goes one at a time for all of its
windows, from the read of the group it is made of until the device has read it on (`turn` in
`crates/sdk/conversations-sealed/src/room.rs`): a second commit takes the first one's place in the state,
and when the first lands the device can't follow its own commit. `keep_account`, `room_plan` and `post`
in `crates/sdk/conversations-sealed` are these steps in code.

A program may have run under another id before. Its conversations stay under the first one, which
`KeptAs { program }` answers, and so does all that belongs to its sealed rooms. Name it by that id in whatever
you ask or send identity of a device group, its shared secrets and its recovery keys, and wherever the forms
below say `<program>`. identity knows the group under that id alone: asked by the one the program runs under
now it answers that the account has none, and a client that then founds one parts the account from its other
devices. Only the device's entry (step 1) goes by the id the program runs under now. conversations takes either.

1. **Be a device.** Make an X25519 and an Ed25519 key pair, keep both, and publish the public halves as
   the signing key's entry for the program (identity `PublishDeviceEntry`). A signing key has one entry a
   program, so where another client on the same key already published one, publishing takes its place
   and shuts it out of every room: ask the person first, or join the account with a signing key of this
   client's own (identity's guide, A device that asks to join).
2. **Offer KeyPackages**, for the rooms here (`PublishKeyPackages`) and for the account's device group in
   identity (`PublishDeviceKeyPackages`), in the group or out of it.
3. **Enter the account's device group** (identity `DeviceGroup`). A device whose leaf is there joins by
   the Welcome of the commit that added it and applies every commit since. One whose leaf is not there,
   or that cannot follow a commit and recovers it from nothing, starts the next generation: at once where
   no other device of the group is live, else at its person's press (Handing the account to a new device,
   above). A question that got no answer is never a reason to start one. The founder seals the archive key
   of the newest earlier generation it holds under the new group's first key, the chain's link at epoch 0.
   One that follows the group adds the account's devices that offered themselves and takes out those
   whose key left.
4. **Sit as the account.** Register the device group's epoch as an emulation epoch, and leave its state
   for the account's other devices under the SHA-256 of the epoch's id (`ShareSecret`), so each of them
   opens what is bound to it. Leave the archive key to every recovery key that holds none. Set the account's
   MLS key (`SetAccountMlsKey`) where there is none live, but only while every leaf of the device group
   lists the virtual-client component; a device whose own leaf does not commits a self-update that does.
   Take in the other devices' KeyPackage uploads (`PoolUploads`), and publish the account's KeyPackages
   again whenever `AccountPool` names another generation or epoch of the group than the current one, or
   `LastResort` answers that the account offers no reusable one. Then move the seats that stand on an
   earlier key (Moving an account's seats, above).
5. **Read a room.** Ask `Group`, and `GroupAt` for the generations before it. Join by the Welcome of the
   epoch the leaf was added at, then apply `Commits` from there in epoch order, opening the posts of each
   epoch (`MlsSealed`) before the commit that leaves it, and archive each epoch as it is entered. What
   lies before the device joined opens from the account's rows (`Archived`), and what lies before MLS from
   `Sealed` and `Wraps`. A device that cannot open a Welcome or hear a commit adopts the newest state its
   account archived at or below the room's epoch, and reads on from it. The leaf in that state is bound to an
   emulation epoch such a device never registered, so MLS opens it no post there until a commit of its own binds
   the leaf anew. It opens those posts as it opens what lies before it joined, from the state an epoch was entered
   with and the emulation epoch's shared state beside it. An epoch it entered itself it opens from the state it keeps,
   which the network may not have yet.
6. **Post.** Read the room on. Commit first where it is Behind, where a reader who can be added holds no
   leaf, or where the account's leaf stands on an earlier key; `LeafKeys` names the key the room checks
   each account's leaf against. An account's own leaf comes in by a commit of the device's leaf, which
   MLS does not let remove itself, and the device's leaf goes in a commit of the account's. A Welcome binds
   no emulation epoch, so a device that joined by one commits once for the account's leaf before it posts.
   Then post: `PostAccountMls` from an account's leaf, with the generation id MLS gave the message, or
   `PostMls` from a device's. One that attaches files goes as `PostMlsFiles` once every chunk is on the
   network, from either leaf. The message counts as used once the network took it. Refused because another
   device of the account posted at that generation, read the room on, which moves the ratchet, and post
   again under the same message id. Where no answer came at all, the post may stand: ask `MessageById`
   for its id before you say that it did not go or send the words under another. A room nobody has sealed yet is sealed first (`SealGroup`), and one
   whose other person cannot be added yet takes no post: say so, and never send it in the clear.
7. **Keep before you send.** Write the state whole before the op it belongs to goes out, a commit still
   pending in it. A client cut off there asks `Commits` for that epoch: where the commit is its own it
   merges it, and else it drops it and applies the one that stands. An archive row is likewise kept until
   the network has it.

### Every form

Integers are little-endian. `text` and `bytes` are a u32 length and then the bytes, and a list is a u32
count and then its items (borsh). `net` is the network's name, the part of its chain id before the salt:
`pond` of `pond-1a2b3c4d`. *Sealed under a key as a label* is a random 24-byte nonce, then
XChaCha20-Poly1305 of the plaintext under the 32-byte key, the label's UTF-8 its associated data.

MLS as every client here speaks it:

- The cipher suite is 1, `MLS_128_DHKEMX25519_AES128GCM_SHA256_Ed25519`. Commits are PublicMessages with
  their proposals by value, posts PrivateMessages with no padding and no authenticated data, and a Welcome
  carries the ratchet tree in its GroupInfo. All three travel as an `MLSMessage`, a KeyPackage bare.
- A credential is basic, and its identity is `bytes net, u64 account`. A device's leaf signs with the MLS
  key of its entry, an account's with the account's MLS key.
- A group's id is `bytes net, text place`. A room's place is its channel's id, and another conversation's is
  its resource key, `<program> <kind> <id>`; a device group's is `devices/<program>/<account>/<generation>`.
  Generation n of a room, n above 0, has the place `<n>//<place>`. `Group` answers the id a room's group has.
- A leaf's capabilities list the extensions `last_resort` (10) and `app_data_dictionary` (6). It carries an
  `app_data_dictionary` whose `app_components` entry lists component `0x667a`, openmls's virtual clients:
  one MLS client that several devices act as, each deriving its keys from their own group's epoch.
- In a leaf table and in `KeyPackages`, an account's leaf is the device `account/<program>/<account>`.

A post's plaintext is `text message_id` and then its blocks, in the bytes the op `Post` carries them in
(`SealedPost`; a notice calls the form `conversations/sealed-post/1`). It opens as a post only if the id is
the message's and the sender's credential is its author's.

Where the blocks attach files, a list of them follows, and where they attach none nothing does. Each is
`32 bytes key`, a list of the SHA-256 ids of its chunks, 32 bytes each, and a list of `text name, text value`
in the order of the names, which says of the file what files' meta would (`sound.ms`, a recording's length).
Its `Attachment` block gives its name, the size of the file itself and its type, with `sealed` for the path and, for the
snapshot, the SHA-256 of those bytes, which is how the block and the file are told to belong together. The
key is never in the block. A file is cut and sealed as one of a sealed folder is (files' guide, A sealed
folder, byte by byte): pieces of 1,048,560 bytes, each a chunk under the file's own key. A key seals one
file's bytes and no other's: a message that attaches again what one before it did names the same key and chunks.

The archive key of a device group's epoch is `MLS-Exporter("conversations archive", "", 32)` there. What a
device leaves on chain is sealed under one, as these labels, where `<devices>` is the device group's place
and `<epoch>` that group's epoch, save in an archive row's, whose last two are the account and the room's
epoch:

| Label | Where it stands | Plaintext |
|---|---|---|
| `archive chain <devices> <epoch>` | `DeviceGroupChain`, from epoch 1 | the archive key of the epoch before, 32 bytes |
| `archive chain <devices> 0` | `DeviceGroupChain` at epoch 0 | an earlier generation carried over: `u64 generation, u64 epoch`, its archive key |
| `archive <room> <account> <epoch>` | `Archived` | a room group's state as that epoch was entered, versioned |
| `account key <devices> <epoch>` | `DeviceGroup`'s account key | the account's MLS signing key, versioned |
| `account upload <devices> <epoch>` | `PoolUploads` | the batch's `KeyPackageUpload`, in TLS presentation |
| `shared secret <devices> <epoch> <name in hex>` | `SharedSecret` | what the name says, versioned |

- *Versioned* bytes lead with `ff 6d 6c 73` (`\xffmls`), then the version, 1. Bytes that lead otherwise are the
  oldest form, which is version 1 without the lead. Of a version it does not know a client says that a
  newer one is needed. The state, the signing key and the KeyPackages in them are the ones openmls 0.9.2
  keeps, in its own JSON, so a client on another library reads what is posted from the epoch it joins at, and
  opens the account's archive once it reads those. `crates/lib/mls-member/src/kept` holds one of each form
  ever written.
- An archive row's state is `bytes group_id` and a list of `bytes key, bytes value`, openmls's storage rows
  of that group. `<room>` is the resource key, `there/` before it for the copy of another network's group,
  and `<n>//` before all that from generation 1 on. It names its program by the id it had as the row was
  sealed, so a reader tries every id the program has had.
- A shared secret's name is the SHA-256 of what it is of: an emulation epoch's id for its state, a reusable
  KeyPackage for its private keys, an account's earlier MLS key for its signing key, and an earlier device
  group's place for that generation's last archive key, as it is carried over.

A room sealed before MLS keeps a key an epoch, wrapped to each device's agreement key by HPKE (RFC 9180, base
mode, DHKEM(X25519, HKDF-SHA256), HKDF-SHA256, ChaCha20-Poly1305): the 32-byte encapsulation, then the
ciphertext, the info `text "ducktape-seal/wrap/v1", text channel, u64 epoch` and no associated data. A post is
XChaCha20-Poly1305 under that key and the nonce beside it, its associated data
`text "ducktape-seal/body/v1", text channel, text message_id, u64 epoch, u64 author`; its plaintext is the
blocks alone.

How a recovery key is sealed to is identity's guide, Recovery keys.

### A worked example

A client can check itself against these bytes, all in hex. On the network `pond`, account 1 and account 2
have the direct room `dm-1-2`.

- The room's group id: `04000000706f6e6406000000646d2d312d32`
- Account 1's credential: `04000000706f6e640100000000000000`
- The plaintext of its post `m1`, one paragraph that reads "See you at 9":
  `020000006d310100000000010000000c00000053656520796f75206174203900000000`

Its first device group stands at epoch 4, whose archive key is 32 bytes of `08`; that of epoch 3 was 32 bytes
of `07`. With 24 bytes of `09` as the nonce, the chain's link at epoch 4, whose label is
`archive chain devices/ducktape-industries/chat/1/0 4`, is

```
090909090909090909090909090909090909090909090909cc6162c97e5e785993790a8dfe26c25ed3b1d8a0e395c746f155d0ba414093a7acfa9e95bfea383e1ed5bccda914e8b5
```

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
`Given { hidden }` says the embedder puts the frame away and keeps it in its tree: the view stands as it was for as
long as the host has it on the screen, as in a page that slides off, and once `host.visible` says that it is off, it
stands no question and draws nothing until it is shown again. So the embedder keeps such a frame laid out at its size
where the host finds it off the screen, as past the edge of a box that clips it. In a box of no display the host never
lays it out and tells it nothing, and the conversation stays live there; `Given { full_width }` gives words the whole width of its pane;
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
