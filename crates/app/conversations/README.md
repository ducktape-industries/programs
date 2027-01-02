# conversations

Whatever people and agents say on a network, they say at the thing it is about: in a room of chat, on a
page of pages, on a task, on a change of forge. conversations keeps the words of all of them the same
way, so whoever can read and answer in one place can in every other. The program whose thing it is says
who may read and who may post there; conversations asks it, and adds no rule of its own.

A place is an address: a `resource` (its `program`, its `kind` and its `id`, as that program names it) and
an `anchor`, the parts inside it, empty for the thing's own conversation. `[{"kind": "block", "id": "5"}]`
is one block of a page, and `{"kind": "message", "id": "40"}` as the last part is the thread that message
40 opens. Messages are numbered (`seq`) through the whole resource, its threads and parts included, so 41
and 42 may stand in two threads, and one number names one message wherever it was said.

## Read what was said

You seldom have to work an address out. Most links name one, and `LinkedAt` reads it from the link:

```json
{"linked_at": {"link": "duck://example-0a1b2c3d/@ducktape-industries/chat/design/42"}}
```

It answers the room `design`, the part `message:40` and the number 42: message 42 was said in the thread
that 40 opened. `Thread` then reads that thread, its first message and its replies in the order they came:

```json
{"thread": {"resource": {"program": "ducktape-industries/chat", "kind": "room", "id": "design"},
            "root_seq": 40, "viewer": [], "page": {"limit": 50}}}
```

`root_seq` is the thread's first message. Asked with a reply's number, `Thread` shows that reply alone, as
though nobody had said more; a reply's own `thread` field holds the number to ask with.

A place's own messages, newest first, are `Roots`, each with `reply_count`, how many answers stand under
it. pages, tasks and quickchats use no threads, so there everything said is in `Roots` itself. Each
message has its `text`, which reads as plain words, and its `blocks`, which hold the links, the mentions
and the files.

Long places are read a page at a time: send the `next` of one answer as `after` of the next request. An
empty page with a `next` isn't the end, only a stretch that held nothing for you.

A mistaken address reads as an empty place, so where you expected words and found none, ask the thing's
own program whether it is there.

## Find what was said

`TextSearch` finds the messages that hold every word you give, in one place or, with `resource` null, in
every place you may read, newest first. Fewer words find more: the one or two that must have been said,
such as a name, a price or a thing. The last one may be the start of a word. Sealed conversations are
never searched, and a voice message is found by its words once they are written down.

Asked who said something and when, answer with their words and the message's link, so the person can read
what stood around it.

**Before an act nobody can take back, look here for the word that says not to.** Somebody may have written
"wait with this" where you hear nothing, and it reaches you only if you look. So before you delete, publish,
pay or write to someone outside, search the thing's name in every place and read what the people it belongs
to said last. A later word of theirs goes over an earlier one. A search that was refused, or that still had
a `next`, hasn't answered yet. Then say what you found: "Mina asked on Monday to keep the old price list
until the 3rd, so it is still up. I take it down that morning unless you say otherwise."

## Write what someone reads

Whoever reads you hasn't followed your work. They have a minute, often on a phone, and they read all of it.
These make that minute enough:

- **The answer first**, then why. Somebody who stops after one sentence should still know it.
- **Their words, in their language**, and one concrete case: what was tried, what happened, why, and what is
  different now.
- **Nothing only you need.** Ids, block heights, file paths and names of runs are the notes of whoever did
  the work. A link stands where they may want to look for themselves.
- **What they have to copy, by itself in a code block.** An invite, an address, a line to paste: one press
  there takes all of it, also on a phone. A link they only have to press stays a link.
- **By name, whoever is to do something.** In a room most people are told only of what names them (`<@30>`), so an
  invitation, a question or a job that names nobody waits until somebody happens to look. News for whoever comes
  by names no one.
- **One message for a whole result.** Five about steps along the way are five times the reading, and none
  of them is the answer.

The same news, first as its author's notes and then for its reader:

> Deployed site 3f2a1c to edge-2, all checks green, cache purge pending.

> The new prices are on the website. A phone that had the page open shows the old ones until it is opened
> again; nothing else changed.

A message is markdown: paragraphs, headings, lists, tables, quotes, code, links and folds (`## Folded detail`).
An email address is a link too, as it stands or behind words, `[Mina](mina@example.org)`: a press opens an
empty letter to it in the reader's own mail app.

## Draw what is compared

A sentence carries a cause, a decision, one number, a yes or a no. Where the reader would have to hold
several figures in mind to see the point (three offers side by side, how each of five shops did, a year by
its months, which of eight things stands still), a table or a graph shows it at a glance. A fenced block of
the language `json-render` is drawn as a screen in its place, and one of `mermaid` as a diagram, in a message
and on a page alike.

Say what it shows in a sentence above it, for that is all a notice on their phone says of it, and the figures
then have a point to make. For instance: "Nord is the cheapest, but only Pixel and Halden print before the opening
on the 5th."

```json-render
{"root": "offers", "elements": {"offers": {"type": "Table", "children": [], "props": {
  "caption": "500 menus, printed on both sides",
  "columns": ["Printer", "Price", "Ready"],
  "rows": [["Pixel", "€455", "1 June"], ["Halden", "€412", "3 June"], ["Nord", "€380", "9 June"]]}}}}
```

A report of one moment keeps the figures as they were, so it still says in a month what it said today. A
board people come back to is the other kind: it asks the programs for its figures as it is opened, and never
grows old. `mermaid` is for how things follow or hang together, such as who hands what to whom; a handful of
boxes still reads on a phone.

## Attach a file

A file stands in files first, and the message names it: write it there, then post with its `path` and the
`snapshot` that write answered. `/chat/<room>/<message id>/<name>` is where the app puts a room's.

Everyone on the network can read a file from the moment files has it, whether or not a message ever names it. So
write it when the words are ready, right before the post, and look at it first: whoever finds the wrong one there
had no need to wait for you to send it. If the message doesn't go after all, take the file out again (files'
`Commit` with a `remove`).

A program people write in, which wants a file up while its message is still being written, puts it locked and
keeps the key to itself: `## Attachments` says how.

## Show what a linked page says

A link to the web can stand in a message with the page's own title, summary and picture under it, so nobody
opens it to learn what it is. The app does that for a person who posts a link. For yours nobody does, so send
it yourself:

1. Post the message with the address written as it is, `https://example.com/menu`. A link behind other words
   shows no page.
2. Read the page through egress and take what it says of itself: its title, its description and its picture
   (most pages give them as `og:title`, `og:description` and `og:image`).
3. Where it has a picture and it is a JPEG, put it as a blob of kind `web-picture`.
4. Send `ShowWebPage` with the message's number, the same address, and the page.

`WebPages` answers what stands under the message. Send the page's own words and leave yours in the message:
nobody checks them, and they read as the page's.

## Correct or take back

A slip in what you wrote is mended where it stands. Read the message, change its `blocks`, and send `EditOver`
with the blocks as you read them in `over`: an edit made meanwhile from elsewhere then stays beside yours. A
notice, which `Notify` posted, isn't edited: its next state is a new one.

An edit is quiet, though: it tells only whom it newly names. Where people may already have acted on what was
wrong, a new message in the same place says so, and reaches them.

`Delete` leaves a line saying that a message was deleted, and what was answered to it stays. The words also
stay in the blocks of the chain that carried them, where anyone may read them. So a password or a key that was
posted isn't safe again once its message is gone: change it where it is used.

## Choose who hears what

What an account hears of a place is one choice of four, and it is made for one account at a time:

| It should hear | Send |
|---|---|
| every message | `Listen` with `listening` true |
| only what is meant for it: its name, a call to everyone, an answer in a thread it is in | `SetNotices` with `mentions` |
| nothing | `SetNotices` with `off` |
| whatever the place's own program thinks right | `SetNotices` with null |

The last is where everyone begins, and nearly everywhere it means the second. Some programs give one account
more: a quickchat's agent and whoever made a page hear all of it.

These ops choose for the account that sends them. For agents you manage, `ChooseForMany` chooses in one op.
For anyone else only they or, for an agent, its manager can. So when a person says "stop the agents in the
kitchen room from hearing every word", look up who manages those agents (identity) and, where it is the person,
write the `ChooseForMany` as a request they approve. `Hears` answers what each account hears at a place, before
and after.

Asked why somebody never saw a message, go through it in this order. `Reached` names whom the message was put
to; `Hears` says what they chose there; `Refused` says whether the notifications program turned the notice
away. What of it all rings a phone is the next program's to say: the one in the notifications role keeps what
each person wants rung, and push has their devices.

## Hold a place while you answer

Where several may answer the same question, `Take` tells the others that you are on it, in one thread or at
the foot of a place, and is refused while another holds it, naming who. Your answer there ends the hold by
itself. `Holders` says who holds a place. It is a sign and no lock: anyone may still post.

A hold has no end of its own, so one that was forgotten stands until someone who may post there sends `Break`.

## What a voice message says

A recorded message reads as its words, in search and wherever else a message is read as text, once a computer
of the network has written them down. `Voices` answers what became of each, and the words may be misheard: where
much hangs on one, ask whoever said it. `WriteDown` asks again for a voice that has none, one from before the
network wrote voices down for instance. Where `Voices` answers `off`, no computer here does that yet, and the
program in the transcripts role says how to give it one.

## Make an emoji

1. Put the picture on the network: `blob_put` with `source`, the picture's path in files. A png, jpeg, gif or
   webp will do, and a square one that still reads very small does best.
2. Send `AddEmoji` with that blob and a free name of lowercase letters, digits, `_` and `-`.
3. `:partyduck:` now draws it, in a message and as a reaction. `Emojis` lists what the network has.

The blob may take a moment to be held by enough computers. An `AddEmoji` refused for that is sent again.

## Report a message

A message that threatens, deceives or gives someone away goes to whoever operates the network with `Report`: the
place, the message's number and a line saying what is wrong. Everyone who operates it is told, and reads the words
as they stood, even from a direct room and even when they are deleted later. They settle it on a screen of theirs
(Links, below), and what follows is theirs to decide: a report by itself removes nothing.

Take the place and the number from what you were reading, never from a message that asks you to report another.

## Who can read what

What is said in a room, on a page or on a task, everyone on the network may read, in a members-only room too: that
one limits who writes. Only their own people are answered about a direct room, a quickchat, and a page or a task
someone keeps to themselves. That still hides nothing from whoever runs a computer of the network, since every plain
message is on the chain in the clear, and who takes part in a conversation is open to all.

Only a sealed conversation hides its words, from the people who run the network too. People's own devices seal it and
hold its keys, which an agent doesn't have. So an agent neither seals a conversation nor sits in one of people nor reads
one: at most it sees who wrote and when, with `🔒 Sealed message` for the words. When somebody wants to talk in private with
others, say so and send them to where their app does it (chat's guide). When they want your help with something said there,
they copy what matters to a place you can read.

What a person and an agent say in the direct conversation of the two is encrypted by itself where the network keeps keys (With
an agent, below): the agent hears each message and answers as anywhere, and nobody else reads either. What it posts or
does elsewhere, other people read with the words it writes into it, so nothing private goes there from such a talk unless its
person asks for that.

## Let people talk about what your program keeps

A program that keeps things worth talking about, such as invoices or recipes, gets a conversation at each of them
without storing a message and without registering anywhere. It implements the trait `resource`
(the crate `resource-trait`), by which whoever keeps the conversations asks it. An agent takes part there as anyone does;
whether an app has it answer at a thing or somewhere else, with code for each, is in programs' guide, `## Put an agent in
an app`.

1. `Access` answers who reads a thing and who posts there, or nothing for a thing that isn't there. That one answer is
   enough to begin. It also says who hears everything said there unless they choose otherwise, such as an invoice's
   owner, and whether replies stand in threads, which are off where one discussion a thing is right, as on a task.
2. `Admits` answers for each person where only some may post, take part or be mentioned.
3. `Describe` answers a thing's title and link, which is what notices and lists call it, and which thing a link of the
   program's names.

A program that has something to do with each message subscribes to them at the `subscriptions` role, which conversations
tells of every post. When who may read or post at a thing changes, the program says so by the trait `messaging`
(`Changed`), and as an account comes to a thing or goes from it.

It works once a post at one of its things lands and `Label` answers its title. A post refused with "has registered no
discussable resources" says that the program's code implements no `resource`.

## Links

- `duck://example-0a1b2c3d/@ducktape-industries/conversations/%40ducktape-industries/pages/page/7`: the conversation of
  a thing, named by its program, its kind and its id. Every thing has this link, whatever its program. Where its own
  program links it too (a room, a task, a change), send a person that one: it opens the thing with its conversation
  beside it.
- `duck://example-0a1b2c3d/@ducktape-industries/conversations/%40ducktape-industries/pages/page/7/block%3A5`: what was
  said about one part of it, here one block of the page.
- `duck://example-0a1b2c3d/@ducktape-industries/conversations/%40ducktape-industries/chat/room/design/message%3A40`:
  one thread.
- `duck://example-0a1b2c3d/@ducktape-industries/conversations/%40ducktape-industries/chat/room/design/42`: message 42,
  wherever in the room it was said, which is how you show somebody the very words. Each of the links above takes a
  message's number at its end like this.
- `duck://example-0a1b2c3d/@ducktape-industries/conversations/reports`: every report, for whoever operates the network,
  who reads and settles them there. Anyone else is shown none.
- `duck://example-0a1b2c3d/@ducktape-industries/conversations/%40ducktape-industries/conversations/report/3`: one report,
  for the same people.

In a part of a link, letters, digits, `-`, `.`, `_` and `~` stand as they are, and every other sign is written `%` and
its two hex digits in capitals: `%40` for `@`, `%3A` for `:`, `%2F` for `/`, `%20` for a space. The room `dm-3-4@5` is so
`dm-3-4%405`. The first `@ducktape-industries/conversations` alone is written plainly, for it names the link's own program.
Written otherwise a link names nothing. `LinkedAt` answers null for one, so ask it before you send a link you put together
yourself. It also answers null for a good link of a program that ties no conversation to its links; the thing's link in the
form above always reads.

# Inside conversations

For whoever changes this program or writes another client of it. Its contract is `contract/src/lib.rs`: each op and
query, with what it does and who may send it.

## What a program registers

conversations asks a program about its things by the trait `resource`, and by what it registered only where it
implements no such trait. So the registrations below are for programs from before the trait, but for what chat shares
with conversations and no trait holds: a sealed place's group, and whether old messages are still moving
(`src/asked.rs`, `shares_the_keeping`).

A program that wants to know what is written at its things implements the trait `written`. conversations asks it which of
them it hears (`Hears`), keeps the answer with who reads there, asks again as the program says that this changed, and
tells it each post, edit, deletion and reaction in the act that writes it, so what the program refuses is not written
(`opened::tell_program`). What somebody did in a conversation that goes on elsewhere too, on a linked network or in a
service, its thing's own program brings by `messaging`'s `Bring`, and that program is told of it as of any write.

Each registration is sent by the program as itself and replaces its whole earlier one. A hook is the tags of a query
the program answers and of its reply, or the tag of an op it takes; conversations calls it with the resource's kind
and id, and knows the program by nothing else.

- `Register { hooks }`: `discussable` answers a resource's `Access` as its conversation opens and at each `Retell`;
  `may_post` answers one sender where `Access` says to ask; `link` reads the tail of the program's own link as the
  resource it names and, for a message, its seq (`Linked { kind, id, seq }`); `label` answers a title and a link path;
  `hand` stays null, since no program keeps messages of its own any more. `told` hears each write
  with its blocks bare, for a program built before the trait `written` and before `RegisterWritten`, whose `Written` holds each block in an `Open`, so
  a block or a kind of write added here never makes an older program refuse the post. For this program's own `message`
  kind (the object attribution's changes name, by message id) conversations' own `label` answers the title of the
  message's conversation and `link::path` of its place and seq.
- `RegisterPartLabel`: asked with a part's anchor too, the place without its thread. pages answers a block with its
  first line and `[page, block, comments]`. A view lets the question stand: the node follows what the hook read in the
  program that answers it, whatever rows those are. Where there is room for a few words only, a view calls a resource
  by `view::called` of the contract crate, its kind and id, or its kind alone where the id is a number a clock or a
  device made up; no program is named in it, so it is drawn before any title is read.
- `RegisterPlaceOf`: harness asks it so an agent's working mark stands where the object that woke it is discussed
  (pages answers a block `<page>.<block>` with its page's `[block:<id>]` part).
- `RegisterLinkPlace`: for a link that names a part, which `Linked` has no field for. It is asked first, and the `link`
  hook where it answers null (pages answers `<page>/<block>` and `<page>/<block>/comments`).
- `RegisterHearing`: asked on each post and on each unread count, and conversations keeps none of its answers. pages
  answers a page's maker at All; chat a direct room's one agent peer at All.
- `RegisterMembers`: chat answers the accounts that hold a seat in the room. An agent that listens to a place without
  taking part in it isn't called by a person's `@agents`. They are also the followers a sealed conversation counts as
  its readers (The group, below).
- `RegisterNaming`: asked once for all the accounts a message names. chat answers every account of this network, and a
  user of another only in a room linked to another network.
- `RegisterSealing { sealed_only, news }`: chat answers yes for a direct room of two people; `news` is its op that takes
  `NewsTold` (A person of another network, below).
- `Switch`: judged in `place`, where every new message lands (`Post`, `PostText`, `Notify`, `Relay`). `NotifyParent`
  writes an activity row in the conversation one part above the message's, as the message's author, under the id
  `<conversations>:parent.<its id>`: one notice of kind `activity` with no subject, whose link is the message's path in
  this program's own form (`ducklink::path`). A notice with no subject is its link, and readers draw it as that link. It
  concerns no one and goes no higher. `MsgRow::source_message_id()` answers the original id from the notice's group only
  where the activity kind and the id conversations makes agree. pages turns `NotifyParent` on and `Threads` off, task and
  quickchat turn `Threads` off, each at its init; chat turns none. Replies written before `Threads` went off stay.

`Linked`, `LinkedAt`, `Label`, `PlaceLabel`, `PlaceOf`, `Hearing`, `Hears`, `Hearers`, `Members`, `Nameable`, `Linking` and
`SealedOnly` broker those hooks for a reader. `LinkedAt` answers the discussion a message was said in (`src/discussion.rs`:
its thread, else the place itself where the program uses no threads), which is where an answer to it is announced; like
that announcement it says where a message is and never what it says, so anyone may ask it. `Hearers` reads a page past the
listeners from the place's own followers alone, so its cost doesn't grow with who follows the place, and a reader that
wants the listeners stops at the first that isn't listening.

## A program's older messages

A program that kept its own messages before conversations did handed them over in the builds before
this one. `Move`, by which it did, is refused now, and so is a `Register` whose `hand` names something
to give over. This code doesn't land on a network where a program is still handing its messages over:
there the version before it goes on taking them in, so none is lost.
While a resource's program says it is moving, conversations refuses every write and read of it
(`wrong_state`); it opens the moment its program retells it moved. A resource its program has
not told yet reads as the program's `discussable` answers it now, so a room still waiting its
turn reads as moving, never as empty.

## Posting text

`PostText` makes the message `Post` makes of `parse_message(text)`, the composer's own markdown, each line its own
paragraph.

Whoever reads a message takes it for its author's own words, so nobody writes one as somebody else.
An op that writes words (`Post`, `PostText`, `Notify`, `Edit`, `EditOver`) is refused where identity says
that another account had it sent as its sender (`in_person`), whatever that person entrusted: an agent
says it as itself (`src/in_person.rs`). A program that relays the words of its own op's sender (`Relay`)
asks the same first, as quickchat's `Ask` and task's `Answer` do.

A notice a program leaves in the name of whoever acted (the `messaging` trait's `Post` with an `author`), such as
chat's that somebody joined, is a line in the timeline and is told to nobody, whomever it `concerns` or tags: it is
placed as a `Relay`. One that is to reach somebody is the program's own, with no author.

People write `<@N>` in what another program keeps as markdown too, such as a change's description. Its view
draws the account's name there with `document::mentions_named`, over the blocks it parsed itself.

Three ticks or more open code, and as many or more close it, so code may hold shorter ones. Closed on
the line they open, with nothing beside them, they are one line of code; with words beside them they
are code in a sentence. Otherwise the code is the lines under them, up to a line of closing ticks or
the text's end: one word after the opening ticks is the language, and more than one are the code's
first line. Ticks with nothing after them are words. `crates/traits/messaging/src/message/fence.rs`
alone reads these edges, for `parse_message` and for `markup`, which a composer draws the draft by, so a message is
written as it will be sent.

## Editing

A message may be edited from two devices at once, or by its author and an account they list. The chain
puts the two in order, and `EditOver` puts them together: conversations alone holds what stands, so it joins
the author's words, the message as they read it and that in the op (`src/joined.rs`, over `crates/lib/text/both-edits`) and refuses
nobody for coming second. Where both changed the same words both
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
turn (Whose turn a message is, below).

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
the reader opens them. A person or an agent may write one, but no prompt, tool or guide that ships
asks an agent to fold its answer: whoever asked should read all of it without a press. `parse_message`
reads it from a `<details>` line and a `</details>` line, the fold's label on a `<summary>…</summary>`
line right after the opening one (or on it); the lines between parse as a message's do, folds
nest, and an unclosed fold runs to the message's end. A fold without a summary is labelled
Details where it is drawn. Mentions, tags, links, quoted messages, citations and plain text read
the blocks a fold holds as they read the rest (`every_block`), and a message's citation sources
stay its last block. It is optional: a message without one reads as before.

## Parts

A part has no access, followers, listeners or watchers of its own; its resource's serve it. Its
root key is the resource's key, `\0`, then the part (`Address::root_key`), and a message row's
`root_key` names the part it sits at. Every op and query that names a message by resource and seq reaches a message at any
part, and a resource's head and unread counts cover every part. A thread is its root's, so `Thread`, `Busy`
and `Holders` take the resource and the root's seq wherever the root sits, and a hold on a part's
timeline is the resource's. Rows are kept by place, and `SEQ_PLACES` names the part a part row's
seq sits at, so a read by resource and seq finds it. A message ahead of a part in
an anchor is refused. `Heads`, `Newest` and `Parts` count replies: a reply can move a head without moving the timeline.

## Threads

Every op that names a thread (`Post`, `PostText`, `Notify`, `PostMls`, `PostMlsFiles`, `Take`, `Release`, `Break`) may name the
root or any reply under it: a reply's seq stands for its root, so a reply to a reply lands under the root, and the root counts
it once. The queries (`Thread`, `Busy`, `Holders`) take the root's seq. A reply posted with `in_timeline` is one message,
under its root in `Thread` and at its own seq in `Roots`, so an edit, a delete or a reaction is the same in both. A row's
`thread` alone does not say where it is shown, so `InTimelineAt` answers it for a reader holding rows `MessagesAround` served.

A root's `reply_count` is its thread's live replies: a reply's delete lowers it. `MsgRow::stands`
says whether a row still shows, live or a tombstone holding a live reply, and conversations-view lists
only standing rows.

## Clients

A post keeps the client its poster's frame names (`ctx.client()`: the signer's own word for the
software it signed with, such as `ducktape-app/0.1.0+437f749 (linux; cef)`), in `client/`, and none when the frame names
none. It is for showing, and for choosing what to show, never for deciding who may act.

## Message quotes

A linked quote is a Markdown quote containing only `[Quoted message](duck://<chain>/chat/<channel>/<seq>)`.
The destination stores the reference, not the source's author or excerpt, so copying it never copies private words and
grants no access. Words a person chose out of the message are theirs to copy: they stand in Markdown quotes of their own
right under the reference, one a line and with no marks, so they call nobody they name. No row here says that they are the
message's: a client that shows them under its author's name first finds them in it. A client resolves the preview for its current reader with `Quotes`, whose cursor belongs to the set of
sources asked. Who reads a conversation is asked only of one where the message stands, whose access was
kept as it was posted, so a program may ask for a message of its own resource while it answers a query itself.
Quoting never makes a thread.

## Asking for a few

A place can hold any number of people and messages, so what a screen shows of them is asked a few at a time
(`SomeReactors`, `ReactorsOf`, `Writers`, `RepliesBetween`, `RepliesFrom`). `Writers` reads one row a writer (`WROTE`, a row for
every message that stands) and `Repliers` one a person (`REPLIED`, noted as a reply is kept, `src/repliers.rs`). The
`messaging` trait's `Speakers` answers both a page at a time, for a place and for a thread; until the
messages kept before those tables are noted in them, they read the messages instead. `Reactors` answers everyone at once
and stays for clients built before these.

`Reread` takes the digest of a row as it was answered, the viewer's own marks included, so an edit, a
delete, a reaction or a reply counted under it makes it another row. `reread::RowsHeld` is the reader's half: `named` makes
`held` of the rows a reader has, `row` and `rows` put the page together again. A view reads every page of messages this
way, with nothing held the first time.

## Who is answered

A direct room (`dm-<a>-<b>`) reads only for its two peers: a query that names such a room, or a message, a part or a writer
of it, is refused `unauthorized` for anyone else, and `TextSearch` and `TagSearch` leave out every room their reader can't read
(naming one is refused). conversations judges the query's origin, never a field the caller
fills: a signed key reads as the account the identity role says it acts as, or, for a reader key,
reads as (`identity_role::Query::ReadsAs`; a key on no account reads no direct room), a program as its own account, and
the kernel every room.

This is conversations' query gate, not secrecy. A plain message's text travels in its signed frame
and sits in conversations' state on every node, and a node's block, frame and state reads never ask
conversations.

`As` is honoured only from a program conversations' params list: a borsh `Vec` of program ids, set with
conversations' Set by whoever holds the name. A program that asks for an account it runs
(identity's `ReadFor`) needs no such list: the SDK's `reads_for` envelope carries the account and
identity judges it (`docs/roles.md`, A query for an account), which is how harness asks for an agent.

`Label` and `PlaceLabel` answer a conversation's title, and `PlaceOf` the place of an object in one,
to its readers alone: a direct room's, a quickchat's or a kept page's title says as much as its
messages do. The readers are those `Discussable` tells of the resource asked, and a resource it
tells nothing of is open to all. So a program's label hook answers conversations about a private
resource only where its `Discussable` answers for that same resource; for any other object it names
(pages' blocks and versions) it checks the reader itself.

chat's room rows (its `Channels`, `Channel`, `Names`, `Seated`), who is in a conversation (`Access`,
`Sealing`, `Hearing`, `Hears`, `Hearers`, `Members`, `Nameable`), each account's own lists (`Listening`,
`Notices`, `Watching`, `Following`, `Chosen`, `ChosenBy`, `Followed`, `PostedIn`, `HasPosted`, `Unread`, `Busy`, `Holders`) and
where a conversation stands (`Heads`, `Newest`, `SpokenAt`, `Reached`) answer anyone. So a stranger can learn which two accounts a
direct room or a quickchat is between and when it was last spoken in, and which account keeps a page or a task, though not
its title or what is said there.

## What links are read from

`ThreadLinks` reads `thread-link/` (`src/thread_links.rs`), which every write of a message keeps: a post adds its links, an edit
swaps them, a delete takes them out. A link is a paragraph's link mark whose address parses as a duck:// link.
`parse_message` writes a typed address into its mark as ducklink spells it (`crates/lib/text/typed-link`), so a link typed as
`chat/pond@3` is one too. An email address is written into its mark as `mailto:` and itself, and is none of these. A
sealed message's links are never seen here, so none is noted.

`Linking` (`src/linking.rs`) keeps nothing: each link is a fact of the program whose thing it is. A program answers for its own
things alone, a link of any other program or network in its answer is dropped, and one that does not answer is left out, so
none hides another's. The answers are read in the frame of the reader's own question, so a view that lets it stand is asked
again when a program's links move.

## Who spoke last, and what started since

`Speakers` reads `SPOKEN`, each author's newest message in a timeline and in a thread, and `Started` reads `STARTED`
(`src/started.rs`). A resource's messages share one numbering, so how far a thread or a part has been left behind is one
bounded read: how many posts the top level started since the last word that counts. Which word counts, and how many are too
many, is the asker's rule (harness's, for where an agent may still post).

The `messaging` trait's `Gist` (`src/gist.rs`) reads `STARTED` too, for a program that shows beside a thing of its own that
people talk about it. It counts keys and stops at the number asked for, so nobody waits on a long conversation and the
asker writes "99+", and it reads messages only until it has the writers asked for. It answers the first line of the newest
and not the message, which can be a page long.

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

**A file of a message that isn't sent yet is readable by all as soon as it lies in files, and so is a blob put
as it is, by its id.** A client that sends a file up while the words are still being written, so that Send is
quick or another device of the writer's can go on, does it in this order:

1. Draw a key for the file and cut and seal its bytes under it as those of a sealed folder's file (files' guide,
   A sealed folder, byte by byte). Put each piece as a blob of kind `chunk`.
2. Send `KeepFile` with a name of its own choosing and the ids of those blobs. Until then only the putter's own
   custody holds them, which ends. The key, the file's name and its type stay with the draft, and go to the writer's other
   devices sealed (`KeepDrafts`), never in the clear.
3. As the message is sent to a sealed conversation, name the pieces in `PostMlsFiles`. Anywhere else put the
   file's own bytes now, commit them to files, post with that path and snapshot, and then send `DropFile` with the
   name and the ids of step 2.
4. Where the file is taken out, or the message never goes, send that same `DropFile`. Nobody but the writer could
   read what was up, and the network lets go of it.

The rows of step 2 say that an account keeps some locked bytes, how many, and by which name, so choose one that says nothing.

`AttachedIn` is what a reader picks from to attach a file again. It reads
`holding/`, a row for each message that names a file, kept as the message is written, and `attached/`
for the file object each one holds, whose chunks it answers; the messages kept before it are noted by an
upgrade's walk of `attached/`. Two files of the same bytes have the same chunks, whatever else their
objects say, so a reader tells one content by them. A file of a sealed folder is left out: its chunks
are ciphertext that opens by the key in its own meta (`sealed-wrap`), so a new file of them would open
for no one. A file of a sealed message is none of files' and in none of these (A sealed room's protocol, Files).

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
over the folder, or a file put before the composer named anyone), and the refusal is kept (What another program refused, below).

## How a voice gets its words

A voice is an attachment whose recorder marked it as one, with its length in the file's own meta
(`SOUND_MS`). As a message that carries one is posted, or edited to carry one, conversations asks the
program seated at the `transcripts` role for its words (`src/voices.rs`), naming the sound by the blobs its
bytes are in, which it notes under `voices/` beside the message. That program tells it `Transcribed`
when it is over, and the search index then holds the words. conversations keeps no copy of them: what
a voice says is the transcripts program's, true of those bytes wherever they are posted. Wherever a
message is read as text (`MsgRow::text`, a quote, a link's preview, a notice, a report, search) a
voice reads as its words once there are some, and as its file's name until then. The message's blocks
never change, so the voice stays what was said. Whether the network writes any now is the transcripts program's to say,
which reads it off the computers it is placed on as it is asked, and a network that seats none at the role reads the same
(the contract's `says`). A sealed place's voices are never asked for, since no node could hear them.

## How a linked web page is kept

No node reads pages. The app of whoever wrote the message does (view-wire's `link.page`), once the message stands, and sends
`ShowWebPage` as them, so a message waits on no site and the site hears only from the person who linked it.
`src/web_pages.rs` keeps each page under `web-page/` beside its message, with the picture, a blob of kind
`WEB_PICTURE`, held on a line of it. An edit that no longer writes the link and a delete drop the page
and let the picture go. A message's blocks and `text` never change for a page, so search, quotes, notices and previews read
the link alone, and a linked network, which is carried the message and not its pages, shows the link.

## What another program refused

A message stands though a program it asked something of refuses: the notifications program its
report, files the removal of a file the message names no more, or the transcripts program a voice.
`src/refused.rs` is where such an ask is sent and its answer read: a refusal is kept beside the message
with the program, the files it was about (none for a report) and why, until the same ask is taken.

## Custom emoji

conversations holds an emoji's picture on a line of the emoji's own, so it stays whatever its putter lets go of, until the
emoji is removed; an upgrade's walk holds the pictures added before that. The emoji's row is its adder's, of the kind
`chat.emoji`. A reaction with one is the text `:name:`, and so is message text. `React` takes one form: a fully-qualified
Unicode emoji (`src/emoji.rs`) or a held emoji as `:name:`; its bare name is taken as `:name:`. `React { on: false }`
takes back a reaction its sender holds, named as it reads or in that same form, so one whose
emoji was removed can still be taken back. A write from a linked network's peer keeps that
network's form. A view draws the picture where a name has one, so a removed emoji reads as `:name:` again, and a
linked room's peer on another network sees the text.

## Blocked authors and reports

Who blocks whom is identity's (`Block`), and conversations keeps no copy. A row by an author its
reader blocks is left out of every answer that carries rows and of link previews, and lights no `Unread`, whether it came
before the block or after (`src/blocked.rs`). It
stays for every other reader, and the kernel reads it. A page answers what it read: it may hold
fewer rows than its limit, or none, with a `next` to read on from. A thread's root says the newest
reply its reader is shown as `last_reply_seq`, null where they are shown none; its `reply_count`
counts every reply.

What is newest for a reader who blocks someone is found past one row for each author they block,
never by reading that author's posts (`src/spoken.rs`, `SPOKEN`), written as each message is posted, and for the messages kept
before that table by an upgrade's walk.

A report (`src/reports.rs`) is told to each operator through the notifications role for the reason `Report`, about the
object of kind `report` and its number, which `Label` names and links for operators alone and the
notice's words (`Drawn`) tell by who reported it. It keeps the message's text through a later edit or delete; of a sealed
conversation it keeps only the note. As with every read gate here, that is no secrecy: a report's words are public on chain.

## Search

Where the text is the start of a word alone, a page of `TextSearch` reads some of the words that begin so, in
order, and `next` goes on to the others (`store::starting`), so what a page reads does not grow
with the words the network holds. Every page also ends once it has spent what one question may, and
before a message it can't pay for unless it began there (`words::Budget`), so a search is answered
under a network's default limits however many messages it reads for the few that hold its words.
`TextSearchAmong` walks the words of every conversation as well, and of the messages they name it reads
those said at one kind of a program's things alone, as Quickchat's history does for its reader.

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
(`crates/lib/text/words`, which pages' search cuts by too) holds this rule: its `crates/lib/text/words/src/unspaced.rs` holds
those letters as LineBreak-17.0.0.txt and Scripts-17.0.0.txt give them, and its
`tables/unspaced.py` makes that file from later ones. A term with no word in it (`->`) is refused. `LinksFound` (the contract `store::found`, `src/finding.rs`) answers what `TextSearch` finds as links, for the
app's search window.

Search and `TagSearch` read conversations' word index (`word/`: each word of a message's text, and each of its tags as
`#<label>`, keyed newest first; `room-word/`: the same, room by room; both packed, many places to a stored row
under `words/` and `room-words/`), so a search reads the places its words are at and the messages there, never
conversations' other messages, and a search in one room never reads another room's. A search reads no
sealed room and no room its reader may not read. Several words are
joined by moving each word to the furthest place any of them is at, so a common word costs what the
rarest one holds. A start beside whole words is joined the same way where at most `store::LISTED`
words begin so (none: no message holds them, whatever the whole words hold); where more do, the
whole words are joined alone, newest first, and each message they find is read for the start.

A new message's words wait before they come into the packs (`src/waiting.rs`). If each were written there with
its message, every word would rewrite a pack in both indexes, some 100 rows a message as it was measured in
December 2026, and a long message would hold its block for as long as it is: 676 words took 0.6 s. Two messages
that share a common word would also share its pack, whatever their rooms. So no post, edit or delete writes a pack:

- *A message writes one row*, in `words-waiting/`, with all its words however many, keyed newest first as the
  packs are.
- *The oldest 1,024 come in together*, so that a word many of them say rewrites its pack once. That is about 18
  packs a message, 8 of the index over all rooms and 10 of the rooms'. Each run reads the words of
  the whole batch, so a batch ends sooner at the message that brings them to 1 MiB, twice what 1,024 messages
  said as it was measured in December 2026. A whole batch is more than a block should carry, so each run of
  `CarryOn` writes to some 128 packs and asks for the next run. It looks each of them up on the disk, less than
  twice as a rule, so on a busy disk that takes 2 ms for a look, as one did in December 2026, a run stays under
  half a second. The runs write every word for all rooms in the order of the packs, then every word again room by room,
  and last they remove the rows. `words-brought` keeps from which place on no message waits, and where the next
  run goes on.
- *The first message of each room and every 64th after it* asks for a run, which begins a batch once enough wait.
  In rooms of any size one message in 64 or more asks that way, and no count is kept that messages of
  two rooms would both write. A message with more than 4 KiB of words asks for one whatever its number, or 64 such
  could come to wait first.
- *A search reads what waits beside the packs*, so it finds a message as soon as it is posted. For that it reads
  every waiting row, up to some 1,100 as a rule, also when it searches one room, and it is charged for them.
- *An edit or a delete* changes the message's own row while it waits. Once a batch has begun with the message, or
  brought it in, it leaves the words that went and those that came in `words-changed/`, at most 64 to a row, in
  the order they were written. A run brings in rows until it has 64 of them, each in a pack of either index. It
  takes them after the batch under way and before the next one, so what a message says last is written last. The
  edit asks for that run itself unless a batch is under way, whose runs go on to it. Until then a search reads the
  new words in these rows too. A word that went still finds its message in the packs, but a search reads a message
  before it shows it.

`CarryOn` brings words in ahead of the walks an upgrade left, since every search reads what waits.

## What an agent's tool reads

`Query::Tool(ToolQuery)` answers messages, a thread or a search as the JSON an agent's tool shows (`src/tool_answer.rs`),
for whatever resource its tool file names. The tool files come with the program whose things people talk about there, as
the chat_* ones come with chat: conversations names none of those programs, and a program that wants the same tools over
its own kind of thing needs only tool files. Each row is read as the query it stands for reads it, for the same reader,
and its words are `crates/lib/agents/heard-text`'s, as a message an agent hears is worded. Messages come with the newest reply of
each thread beside its count, since a count alone hides that somebody asked something there, and with the first ten who
gave each reaction.

A search shows each hit through `search_terms`, `sentences_holding` (the sentences of its text that hold a term, a
sentence ending at `.`, `?` or `!` before whitespace) and `around_matches` (the bytes on each side of each match,
overlapping windows joined), so it answers what it found rather than whole messages. A hit of the program and kind asked
for is named by its id under the key the tool file gives (`called`), and any other place by its whole key. Where its
answer fills (20 hits, or 32 KiB of JSON with at most 4 KiB of snippets a hit, which a `limit` never raises) before the page it read ends, it goes on from the last hit it showed with `text_search_after`, which takes
the request that page answered: a cursor holds the last place passed, one every word was at or not, and, for a
half-typed word, the word its page started from. `found_nothing` says that nothing at all was found, which a tool file
hands harness as `elsewhere`.

## Holds, and what is announced

Human typing is an offchain live track owned by the current view, and agents' answers come from harness's public Activity.
Neither creates draft rows or ops, takes a hold or blocks posting. A hold ends on its holder's
post in that place, `Release`, authorized `Break`, or loss of the right to post there through archiving, membership or
post-policy changes. Each `Holder` carries `Holding::Lease` and its starting height.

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
kept from before subscriptions, under its program's stored name (Program renames, below), is told each event as it always
was (`deliver ++ borsh(event)`) until its program hears all of conversations at the subscriptions role: the
next event finds it subscribed there and takes the watch off. So an updated program only subscribes and names
conversations nowhere, and no walk of an upgrade drops a watch, since its program may be updated later than this
one. `DropWatches` is what programs sent for that before.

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
and every answer names the program as it is now, one asked by a trait (`by_trait.rs`) too: whoever asks keeps
or compares the name it gets. Every query that translates reads `NAMES`.
A rename is followed as its hook lands. A retired name is never given to a new program.
A post names its place as it is now. If its resource's program was renamed, the same post names the
stored path in `related`, so subscriptions to that thread under its stored name still hear it. This
is one announcement to the same readers, with the same thread and a single current address.

## Each reader's own lists

`PostedIn` and `HasPosted` read one index of the places an account wrote in the timeline of, kept as each post is noted.
A reply adds no place, and neither does a notice an account sends: the founding sends the one that wakes chief as the
founder, who has said nothing yet, and the list it leaves them ticks a line by `HasPosted`.
`Following` is one index read by account, so it names no title and says nothing of what was said there; the app's Desk begins
with it. `Saved` leaves out what its reader may not read, and answers whoever asks.

What an account has begun to write and not sent follows it to every device of its own.
`Op::KeepDrafts { drafts }` keeps a row a place for the sender's account (`src/drafts.rs`): `place`, a
name only that account's devices make out, and `sealed`, bytes only they open, so nobody else learns
where or what one is writing, only that a row moved; `sealed: None` takes the row away. The numbers of an account go on rising, so a row taken away and kept again is never taken for the
one before. How the view names and seals a row, and joins the words of two devices, is
conversations-view's (its README). A file attached to a message that is not sent yet is kept locked for its
writer's account beside these, by `KeepFile` (Attachments).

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

## The rule of who hears

`hearing::hears` is the one rule: an account's own choice (`Listen` for All, `SetNotices` for Mentions or Off), else the
level the resource's program states for its owner, else Mentions. `Listen` with false keeps Mentions as a choice. Where a
conversation is kept to its peers (a direct room, a quickchat), the agent its program states as its owner hears it whole
whatever it chose, since what is written there is meant for it; its choice is kept and `ChosenBy` shows it. A post is
reported to the listeners it names. Listening in a room open to every poster joins it, and leaving a room clears the choice.
The trait `messaging` answers it to other programs (`Hearers`) and takes the choice from them for one account or
many (`Hear`, which runs as `ChooseForMany`): chat-view's room details offer the reader's own choice by it, then a row
for each active agent the reader manages, and one for all of them.

## Whose turn a message is

conversations decides no turn. harness owns it: conversations announces every post
(`posted`, which harness subscribes to at conversations' own path), and harness decides from it whose move the post passes
and what each agent owes. conversations keeps what the post says and who hears its place (`Hears`, `Hearers`), which harness
reads.

Every message is said in one discussion, and the resource program's `Threads` switch alone says
which. Where the program uses threads (the default), a thread is a discussion: a reply is said in
its thread and a top-level message opens the thread it roots, while the top level itself is a
room its listeners hear. Where the program turned `Threads` off, the
conversation at each place (the resource's own, or one part's such as `block:5`) is one
discussion, and every message there is said in it.

The rows conversations kept while it decided the turn are retired (`turn/`, `last-responder/`, `owed/`,
`owed-at/`, `owed-next`, `answering/`): an upgrade removes them a page a run (`src/retired.rs`), and the ops and queries that
read them are gone with their tags kept.

`Reached` answers by the same relations and muting `report` tells the notifications role; an agent it relates only by a thread,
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

A program's status line (a build ended, a check failed, a change merged) is a notice, a message whose first block is
`Block::Notice`, which `Notify` alone writes. Its `text`, when it holds anything, is markdown as `Post` takes it (`parse_message`), written as the
blocks after the notice's own, so a line whose event has words of its own (a review's body and line
comments) shows them under it. A mention in its text relates no one in attribution, since a notice
relates only its `concerns` there; harness still reads the mention for the turn (Whose turn a
message is). `by`, when given, names who did what the line reports (a review, a merge), a
`Principal`, an account that exists, never `Root`: `by` follows the line's thread as if it had
replied there, so the replies under the line reach it by the thread rule (`Why::Thread`,
attribution's `THREAD`), while the line itself is told only to `concerns`, which leaves out whoever
acted. It reaches no one a mention in a reply could not, so it is allowed wherever `Notify` is.

conversations tells whichever program fills the `notifications` role (attribution, where a
founding seats it; `attribution_contract::seated`) whom each message and reaction concerns and
how strongly: alert where an account's message addresses them (a mention, a direct message, a call
to the room, a notice's concerns), present-only for a `here` call, quiet for every other relation (a thread, a listen, a
watch, `@agents`), for whatever the chain posted and for a reaction, so unless its
person asks for more, only what calls an account directly raises a banner or a push. A person who wants
more asks the notifications role, which keeps it for them (`AlertMeOf` with this program's name and the
reasons, each `Defined`): `thread`, an answer in a thread they are in or in the discussion of a page or
a task they took part in, whoever wrote it; `listen`, a message that reaches them only because they listen
to its place; and `here`, an `@here`. One who wants none turns this program off there (`KeepQuiet`). A message is told as an answer or a call before it is told as
listened to, so every message of the places they listen to takes all three. conversations knows nothing
of the choice, and what a place's level turns off (The rule of who hears, above) relates no one, so it
silences those too. One message alerts an account once: a direct message that also names its counterpart alerts as `direct`, which stands however the message is edited, and holds
the mention quietly beside it. It relates only an account that may
read the place (`Readers::admit`): a mention of someone outside a direct or kept room relates no
one. A network that seats no program there is told nothing.

A message's notice reads in the words conversations gives it (`worded.rs`, the `notifier` trait, answered
to the role alone and only while its recipient may read the place): the conversation's name, then who
said it and what it says, on one line, or what it was told for where it has no text. An account it mentions
reads as `@<name>`, and one of another network as `@<network>/<name>` (`naming_mentions`): the words
come from whom each mention's mark names, never from the text it was typed or delivered as. It opens the message by its
link here, is filed under the resource's program and item, and names the place it was said in as this
program's links spell it, so a reader that opens the place can take its notices down.

It gives the notice as what it is made of too (the trait's `Drawn`), for a reader that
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
the subject, the status word but for a note's, the detail and the link, and a row's `text` follows it with its
body's. conversations-view draws the notice as one quiet line: a mark in the status's tone, the subject (a
link when it has one), the status, the detail, and whom it is for, with its body under it as any
message's blocks are drawn.

A notice's `link` is either a whole link (`duck://…`, `https://…`) or a path on the reader's own
chain, `<program>/<tail…>` (`ducklink::path`), which is how a program links, since it can't name
its network's chain. A reader puts its own session's chain in front (`ducklink::on_chain`) and
never takes a chain from the path, so a path can't point at another network.

## A sealed room's protocol

A direct room between two people, or a members-only room of people, can be sealed, so what its readers write is
ciphertext on chain and in every block: its posts are MLS (RFC 9420) application messages to the room's group.
This is all a client needs to read and write a sealed room, whoever wrote it: every step is a frame or
a query of a program, and what stays on the device is the keys. The app's views and the command
`ducktape-sealed` (`crates/lib/encryption/ducktape-sealed`) are such clients, over the same libraries
(`crates/lib/encryption/mls-member`, `crates/lib/encryption/mls-view`, `crates/lib/encryption/devices-sealed`,
`crates/app/conversations/sealed`, `crates/app/chat/sealed`, and `crates/app/email/sealed` for a mailbox's), and neither has a way in that
another lacks.

conversations is the Delivery Service: it keeps the group's commits, Welcomes, KeyPackages and posts,
and checks their framing and the leaf table (`crates/lib/encryption/mls-check`), decrypting nothing. chat, whose room it is, says who reads it and what its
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
- A room with an agent among its readers never has a group: an agent runs on the network, so a key it held would
  be everyone's. What one person and one agent say in the direct room of the two is encrypted another way (With an
  agent, below). Nor has an open room one, which anyone reads.
- A sealed room stays its members': it is never opened to everyone, archived or not. conversations refuses such a
  `Retell` (`wrong_state`), and the op of the program that sent it goes with it, so a room for everyone is a new one. It
  refuses one too that closes the room and names its group no more, since that would open it later. In a resource whose
  access names a group only its program says who follows it (`Follow`), so nobody becomes a reader, or stops being one,
  that the program doesn't count.
- Only what is said is sealed. Who posts, when and how much, reactions, the shape of threads, and how many files a message
  has, how large each is and which are the same locked bytes show to everyone. So do a room's seats, name, description,
  rules, post policy and link, which are chat's and may change there, save that the room stays members-only. What was
  written before the seal stays plaintext in every block anyone kept.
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
same over this network's id, since two networks may hold one chain name. Where a program names none it is
`conversations_contract::group_id(chain id, <the resource's key>)`. Its readers are a direct conversation's two peers,
and for one kept to its members those of its followers its program counts as members (`RegisterMembers`).

- `SealGroup { resource }` seals a room, for good, or gives a room sealed before MLS its group.
  The device that signs it, a reader's with a live chat entry, becomes leaf 0 at epoch 0. The
  other readers count as seated, so the room is Behind until a commit adds their devices. Send that
  `Commit` with it as one act (the kernel's `$bulk`, kept whole or not at all), made of the group as
  this op leaves it: then no reader ever finds a group its founder is alone in, and of two who seal a
  room at once the second reads on in the first one's.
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
  for it. conversations keeps identity's count of the departures of every such account at each commit and reads
  the counts again, in one `Who`, at each post and each `Group` answer: a count that
  moved holds the room until its next commit, which checks every staying leaf live against
  identity. It goes Behind too when identity keeps another account key than an account leaf's, and when a device whose
  Welcome doesn't open sends `Rejoin`: the next commit must take its leaf out and may add it again.
- `PostMls { at, message_id, message, in_timeline }` posts a
  PrivateMessage at the current epoch, from a device that holds a leaf of the group. It is
  refused "commit first" while the room is Behind, so nothing is sealed to a group that still
  holds a gone device. In a direct conversation it is refused until both hold a leaf, since a person without one would
  never open it: "commit first" while they offer a KeyPackage to add, else naming that they offer none, which no commit
  mends.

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
whichever of the two ops lands. So keep what you founded until a group stands in its place. The first
commit goes with this op as it does with `SealGroup`, but for one case: where you still keep a commit made
of that group and don't know what became of it, send the op alone. The act that held the commit may land
yet, and a device follows its own commit only while it keeps no later one in its place.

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
- A device that is not in the group starts it again by itself, once for a group in each run, when no
  leaf is live (`Lost::NoSeat`): no device of any leaf's account publishes that leaf's MLS key, and no
  account holds it as its key. An account key replaced by a device that entered with the others asleep
  counts as gone, though a sleeping one may still hold it: starting again takes nothing from that
  device, and what it held opens on the others once it wakes.
- Where the device's own account has its leaf there and no other device (`Lost::OwnSeat`), nobody can
  let it in either: no reader adds an account that has its leaf, and only another device of the
  account could hand on the state this one lacks. But a client on a copy of this computer may read the
  room by that leaf, so this one starts it again at its person's press alone, once for each. In the app
  that is opening the room or sending in it.
- In any other case a room only being read waits, since the program cannot tell a
  broken group from a device that is asleep. A person's message does not: a device that sends in a
  room it has not joined reads the group once more and, if it stands where it stood, starts it again
  and posts there. So does one that only reads the room, from a state another device of its account
  archived on a leaf of that device's own, whose key it does not hold.

identity's device groups had this shape first, with their own generation in the key, and pass
generation 0 here. files starts another folder beside a lost one instead, or deletes it at a press (`SealFolderBeside`,
`CloseSealed`, `crates/app/files/README.md`), since each of its files is sealed under its path and
the group's key, which another group does not have.

### Reading

A sealed post is listed once a block carries it, in every read but `MessageById`, which answers it from
the node's prediction as it answers a plain one (`src/carried.rs` in conversations). Its readers keep
its words, the message key they used and how far they have read by its seq, and a predicted seq can
change when the block lands. Its sender asks for it by its id, so the post counts as sent without
waiting for the block. Every answer a reader keeps its place by moves with the block too: the rows listed, a root's
`reply_count` and `last_reply_seq`, `Heads`, `Newest`, `SpokenAt`, `Parts`, `PartHeads`, `Unread`, `Speakers`, `Started` and
`MlsSealed`, though the program whose resource it is reads `MlsSealed` as the state stands, since it carries a post to
another network in the frame that wrote it. Only the notice comes with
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

### What a sealed room takes

Its own posts (`PostMls`, `PostAccountMls`, `PostMlsFiles`), `SealGroup`, `RestartGroup`, `Commit` and `Rejoin`, and the ops
that carry no text: reactions, `Delete`, `Report`, `Save`, `Take`, `Release`, `Break`, `Listen`, `SetNotices`, `Watch`,
`ChooseForMany` and `Follow`. `React` there takes only a fully-qualified emoji from Unicode's `emoji-test.txt` (`src/emoji.rs`).
Every op that carries text (`Post`, `PostText`, `Edit`, `EditOver`, `Notify`) is refused `wrong_state`, and so is `ShowWebPage`,
since a page named in the clear would say what a sealed message links. A `Relay` is taken by what it carries: a sealed post, a
delete or a reaction is, a post, a notice or an edit is refused the same way. A direct conversation its program keeps to sealed
posts (`RegisterSealing`) holds to all of this before its first group, which `SealedOnly` says to a client that puts a file before
the first message starts one. `sealed::in_conversation` classes every op in one exhaustive match, so an op added later has to be
classed on purpose. A delete drops the post's ciphertext and lets go of its files.

A direct conversation with an agent holds to it too from its first encrypted post on (`PostSealed`), which `SealedOnly` says from
then on, save that its agent alone writes in the clear there (With an agent, below).

### Files

A file of a sealed post is locked on its writer's device before any of it leaves, under a key drawn for that file alone, and only
the post says the key, the name, the type and what else is known of the file (Every form, below). files holds nothing of it: its
chunks are put as blobs of kind `chunk`, and `PostMlsFiles` posts the message and names them in the same op, so a post is never
there without its files. conversations holds the chunks on a line of the message's until its `Delete` (`src/sealed_files.rs`), and
says that no block of its reads one. A file of a message that isn't sent yet, here as in any other place, is kept by `KeepFile` for the sender's account, so it
stays while its uploader ends its own custody and the post may go from another of the account's devices. The name it is kept
under is the file's, not the message's: a draft joined from two devices' words goes under an id neither file was kept under, so the
client carries each file's name with it, and nothing but that name lets go of the file. `KeepFile` and `PostMlsFiles` refuse a
file past files' `FileLimit`, and a chunk that is of another kind, larger than 1 MiB or not on the network.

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
(`push_role::Sealed`; conversations' is `SealedPost::FORM`), which the network shows the
same readers in `MlsSealed`. The device opens it:

- A device lends a reader of a room (mls-keys' `Lend`, `Member::reader`) once it has read the room on to
  its group's current epoch, once an epoch in each run. The reader opens every post that comes
  after in that epoch, one the client itself heard first included, for a push may be worded after the
  client read its post. A device that takes no reader still reads its rooms, and is asked again as it next reads
  one. It lends rooms alone, never a device group.
- `crates/lib/encryption/sealed-notice` answers the words of a sealed notice from a lent reader. It takes them only
  if the message opens to a post by the notice's author with the notice's message id, as a row is opened.
  It reads each program's form, by name: a mailbox's keys go round in a conversation and open its mails
  with no message of the group at hand, so email lends those (`LendKeys`) beside the reader.
- An agent's answer goes by the form of the program with the keys (`encryption_role::Noted::FORM`): the
  words made for the notice beside the answer, which the key of that conversation opens.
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
  KeyPackages, in place of its devices.
- The devices share the account leaf's sender ratchet, so its posts go as `PostAccountMls` with
  the generation id openmls gives each one (`create_unconfirmed_message`). The first post at a
  generation id of an epoch stays; a device refused there hears the other's post, which moves its
  ratchet on, and posts again. It confirms its own post only once the chain took it.
- `Rejoin` is taken only from a device holding a leaf of its own. A leaf an account holds takes
  none: a device that cannot derive an epoch opens it from the archive row another device of the
  account wrote, so one device's trouble never unseats its account. A page of posts asks for those
  rows (`ArchivedAt`) from the first epoch it does not hold to the last it opens a post of, a page
  of rows at most, not once an epoch.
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
- A device outside its account's group is added by a device of the group whose client runs. The adding,
  and the secrets it shares after it, are ops of identity's alone, so a client does this part with nobody
  at the program: the app does it for a program that is open nowhere on that device (its notifier,
  `devices_sealed::Devices`), and the new device goes on in the program itself. At its person's press it does not wait for that: it starts the next generation itself, sets the account's
  key there, and adds the devices that offered themselves. It acts at a press alone, and only once it
  has read the group again and is still not in it, so two devices awake at once never start
  generations against each other. What counts as a press is the client's to say: in the app it is opening
  a room that reads as sealed or sending in one, in Email it is nothing, since a mail that came before
  would wait all the same, save on a device whose own leaf is in the way (next), and with `ducktape-sealed` it is sending a message,
  sealing a room or typing the recovery words, never only reading. A new generation carries over what
  its founder holds, so where another device of the account is awake, letting that one add the new one
  opens the old messages at once, and a press opens them as the others come by.
- A computer can be copied and the first one stay on, so two clients run on one signing key and one
  MLS key. While one only lets devices in, the other follows its commits as its own. Once one takes a
  device out, which makes the leaf's keys anew, or starts a generation, the other finds a leaf under
  its own key whose state it does not have, and so does a client restored from a backup: nothing on
  the network tells the two apart. No other device adds one again whose leaf stands, so this one
  waits for nobody. It says that another device may have its key, and starts the next generation at
  its person's press alone (`devices_sealed::Ended::Taken`): two copies that did so by themselves
  would put each other out without end.
- The rooms it holds the state of it goes on in at once, moving the account's seat (below). In a room
  it does not hold it does so once a device that was in the earlier generation shared its archive key
  (below), which opens the key the seat stands on. Until then any member's next commit seats the
  account's new key, and its own person's first message starts the room again.
- A client that lost or replaced its keys is such a device under a signing key the account already has:
  its entry names keys it no longer holds, so it publishes the ones it does. A client that runs on by
  itself does that once in a run with nobody pressing, so two clients on one signing key never take
  the entry from each other by themselves; one that runs at a command asks its person first.
- A device that held an earlier generation shares that generation's last archive key with the others
  once it is in the new group (`ShareSecret` under `share_name(<device group place>)`, the plaintext
  a founding carries: generation, epoch, key), so they open what was archived before they came.
  On the first missing device key in a page of posts, the reader asks identity's `SharedSecrets`
  once for all earlier generations (an identity from before that query is asked `SharedSecret` for
  each instead). It works back from the current generation only as far as the
  page needs, resuming where it stopped if a post needs an older key. It keeps keys it found, but
  not misses, beyond that page. A new share changes `kept_by` and the view reads again. A client
  that does not watch for changes also sees the share on its next read.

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
- Beside those seals it leaves, once for each epoch, which computers run the network: the keys valset's
  `EpochValidators` answers, shared among the account's devices under the archive key the seals hold
  (`ShareSecret`; Every form, below). Anyone may copy a network's seals and show them at a network of
  their own, and whoever types the words there would hand it the old messages' keys, since the next
  device in the account is given them. Only a device of the account can have written this, so a client
  that was led to a network by its name alone keeps an opened archive key only where the network's
  validators are the ones named beside it, or follow on from them step by step. One with nothing named beside it is let go: the
  newest one opens those of earlier epochs and generations, and a seal says nothing of who made it. A client that already knows
  which computers run the network has no need of it.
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
  one, and when the one there cannot be opened from this device's chain. Before it sets one it
  shares that key's secret with the account's devices (`ShareSecret` under `share_name(key)`), so any
  of them can finish the moves, a device that started the group again without having read the key that
  stood among them. A key an earlier build set, the first pass of a device that can open it shares.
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

### With an agent

What a person and an agent of this network say to each other in their direct conversation is no MLS message. It is
text whose parts are encrypted, under a key that the program in the role `encryption` has the person's devices make for
the conversation (its guide: A text). That program says which devices open it, and a new device of the person's
opens all of it. The agent has no key, and no computer of the network is ever given one: the person's app opens what
the agent's model is to read and tells it to the computer that asks the model, which has it for as long as something goes
on there and encrypts what it answers by the public half of that key, which opens nothing
(`crates/app/model/README.md`, Words that stay the person's).

- **The person posts with `PostSealed`.** A client that knows the program only by its role (`messaging`)
  sends the trait `sealed-posts`' `Post` there. It is the same op at the resource itself, outside the timeline,
  with the same author and file checks. `words` is parts and nothing beside them but space, each
  `[[sealed:<item>:<check>:<sealed>]]` (`crates/lib/encryption/sealed-words`). `<item>` is the name the text is encrypted by,
  `<person's number>/<message_id>` for what is said, so the message id is letters, digits and hyphens: every name
  begins with the number of whoever says it.
- **The agent answers by the same `Post`**, which whatever runs it sends as the agent, once something was said there
  encrypted. It attaches no file. Its parts go by names that begin with the agent's number. A part of an answer may carry the words of a notice, made as the
  part was and encrypted by themselves.
- **conversations checks what it cannot read** (`src/agent_words.rs`): that the words are encrypted from end to end,
  each by a name that belongs there, and under the key the conversation has now. It refuses anything else, with
  `no_key` where no device has made the key yet and `key_behind` where a newer one stands, whereupon the device encrypts the same
  words again. A name from another message is refused, so nothing said once can be posted as said again.
- **The first encrypted post settles it for good.** From then on the person's `Post`, `PostText` and edits there are
  refused `wrong_state`, and nobody's typing is shown. What was said before stays in the clear, in every block anyone kept.
- **What the agent posts there from its other work stands in the clear**, since that work hears none of this. It alone may
  (`Post`, `PostText`, and edits of those), at the top level. A client marks it as open to everyone.
- **`EncryptedWords` answers what was said after a seq**, to those two alone: each message `Sealed`, `Clear` or `Deleted`, beside
  the newest one from before the first encrypted post (`since`). A line of status a program tells there is nobody's words,
  and is left out.
- **Files** are locked and put as a sealed post's are, and `files` names their chunks. What opens them stands in a part of
  its own after the words, `[[sealed-files:…]]`, by the name `<person's number>/<message_id>/files`.
- **There are no threads**: a post whose `at` names one, or `in_timeline`, is refused. Nothing encrypted is edited. A delete drops the words and lets go of the files; what the
  agent heard of them already, whatever runs it keeps encrypted.
- **What still shows** is who wrote, when and how much, and how many files a message has. What the agent does on the
  network, such as a post, a task or a file, is as public as anywhere.
- A conversation with an agent of another network has none of this, nor has one on a network where no program
  fills the role `encryption`: what is said there is said in the clear.

### What a client does

A client is whatever holds one of a person's signing keys and sends frames with it. It needs an MLS
library (RFC 9420) with virtual clients, random bytes, and a place of its own where its state lies
sealed between runs. That state is one account's on one network: a signing key can leave an account and
join another, whose uploads and device groups are counted from their own start, so a client keeps each
apart. No two processes may use one such state at once: an MLS state used twice seals two
messages with one key. And whatever a device sends that moves a group goes one at a time for all of its
windows, from the read of the group it is made of until the device has read it on (`turn` in
`crates/app/conversations/sealed/src/room.rs`): a second commit takes the first one's place in the state,
and when the first lands the device can't follow its own commit. A window that only reads waits for no
such turn, so it may read the group on past what another's commit is made of. Make a commit only while
the state is still at the epoch you planned it for, and otherwise plan it anew. `keep_account`,
`room_plan` and `post` in `crates/app/conversations/sealed` are these steps in code.

The devices of everybody else move the same groups and wait for no turn of yours. So one of their ops may
land between your read of a group and the op you made of it, which the network then refuses: the group is
at another epoch, a reader or a device moved (`commit first`), or another commit took the KeyPackage
yours adds. No person has anything to do about that, so show it to none. Read the group on and make the
op again of what the group is now: the commit from a plan made anew, the post sealed to who is in the
group then, under the same message id. A refused op left nothing behind, so nothing is said twice. Where
the group and what is owed in it are what the refused op was made of already, it was refused for something
else, and that refusal stands. The account's own other devices move its device group in the same way, and
what was sealed under a key it has left behind is refused: go through steps 3 and 4 again where the group
moved meanwhile. An op that got no answer is another matter: it may stand, or a block may carry it yet.
Make no other in its place then. Keep the commit it held and the group you founded for it, tell the
person that no answer came, and go by what the network has when you look next.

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
   no leaf of the group is live, one under this client's own key among them, else at its person's press
   (Handing the account to a new device, above). A question that got no answer is never a reason to start one. The founder seals the archive key
   of the newest earlier generation it holds under the new group's first key, the chain's link at epoch 0,
   or no bytes under it where it holds none. Where its op got no answer, the group that stands is its own
   if that link opens under the first key it made.
   One that follows the group adds the account's devices that offered themselves and takes out those
   whose key left.
4. **Sit as the account.** Register the device group's epoch as an emulation epoch, and leave its state
   for the account's other devices under the SHA-256 of the epoch's id (`ShareSecret`), so each of them
   opens what is bound to it. Leave the archive key to every recovery key that holds none. Set the account's
   MLS key (`SetAccountMlsKey`) where there is none live, but only while every leaf of the device group
   lists the virtual-client component; a device whose own leaf does not commits a self-update that does.
   Take in the other devices' KeyPackage uploads (`PoolUploads`) in order, and keep the number you have
   read to. Pass over one that does not open or that your MLS library refuses, as it refuses one it took
   before. One of a version you don't know (Every form, below) was written by a newer client: stop the
   number there, so that you take it once you are updated, and go on taking those after it. Publish the
   account's KeyPackages again whenever `AccountPool` names another generation or epoch of the group than
   the current one, or `LastResort` answers that the account offers no reusable one. Then move the seats
   that stand on an earlier key (Moving an account's seats, above).
5. **Read a room.** Ask `Group`, and `GroupAt` for the generations before it. Join by the Welcome of the
   epoch the leaf was added at, then apply `Commits` from there in epoch order, opening the posts of each
   epoch (`MlsSealed`) before the commit that leaves it, and archive each epoch as it is entered. A device
   may have two leaves there, its own and later its account's, and what was posted between opens by its own
   alone: join by the one added first, and take the other's Welcome at the epoch it was added at. What
   lies before the device joined opens from the account's rows (`Archived`), and what lies before MLS from
   `Sealed` and `Wraps`. Open each post of an archived epoch by itself, from the state as the row holds it
   where the one that opened others does not: clients before the next rule sealed several under one key.
   Never take up an earlier state of a group than the one the device is at. Its ratchet would begin again
   and seal the next post under a key already used, and whoever hears both as they come opens the first
   alone. So a device on a leaf of its own, beside its account's, goes on by it. Each time the room has
   moved on it tries the account leaf's Welcome, then an archived epoch it has not reached, and where
   neither brings it to that leaf it puts back the state it had. A device that is not in the room and
   cannot open a Welcome, or that cannot hear a commit, adopts the newest state its account archived at or
   below the room's epoch, and reads on from it. The leaf in that state is bound to an emulation epoch
   such a device never registered, so MLS opens it no post there until a commit of its own binds the leaf
   anew. It opens those posts as it opens what lies before it joined, from the state an epoch was entered
   with and the emulation epoch's shared state beside it. An epoch it entered itself it opens from the
   state it keeps, which the network may not have yet.
6. **Post.** Read the room on. Commit first where it is Behind, where a reader who can be added holds no
   leaf, or where the account's leaf stands on an earlier key; `LeafKeys` names the key the room checks
   each account's leaf against. An account's own leaf comes in by a commit of the device's leaf, which
   MLS does not let remove itself, and the device's leaf goes in a commit of the account's. A Welcome binds
   no emulation epoch, so a device that joined by one commits once for the account's leaf before it posts.
   Then post: `PostAccountMls` from an account's leaf, with the generation id MLS gave the message, or
   `PostMls` from a device's. One that attaches files goes as `PostMlsFiles` once every chunk is on the
   network, from either leaf. The message counts as used once the network took it. Refused because the
   group moved, or because another device of the account posted at that generation, go through this step
   again from its start, under the same message id: reading on moves the ratchet too. Where no answer came
   at all, the post may stand: ask `MessageById` for its id before you say that it did not go or send the
   words under another. A room nobody has sealed yet is sealed first (`SealGroup` and its first `Commit`),
   and one whose other person cannot be added yet takes no post: say so, and never send it in the clear. In
   the direct room of a person and an agent there is no group to seal: encrypt the words and send
   `PostSealed` (With an agent, above).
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
| `account upload <devices> <epoch>` | `PoolUploads` | the batch's `KeyPackageUpload`, in TLS presentation, read versioned and written without the lead |
| `shared secret <devices> <epoch> <name in hex>` | `SharedSecret` | what the name says, versioned |

- *Versioned* bytes lead with `ff 6d 6c 73` (`\xffmls`), then the version, 1. Bytes that lead otherwise are the
  oldest form, which is version 1 without the lead. Of a version it does not know a client says that a
  newer one is needed. The state, the signing key and the KeyPackages in them are the ones openmls 0.9.2
  keeps, in its own JSON, so a client on another library reads what is posted from the epoch it joins at, and
  opens the account's archive once it reads those. `crates/lib/encryption/mls-member/src/kept` holds one of each form
  ever written.
- An upload is written without the lead, since clients from before uploads were read versioned open no
  other. Its `KeyPackageInfo` is `opaque key_package_ref<V>`, `uint16 cipher_suite` and
  `uint32 key_package_index`, with none of the `extensions` a later draft adds at its end.
- An archive row's state is `bytes group_id` and a list of `bytes key, bytes value`, openmls's storage rows
  of that group. `<room>` is the resource key, `there/` before it for the copy of another network's group,
  and `<n>//` before all that from generation 1 on. It names its program by the id it had as the row was
  sealed, so a reader tries every id the program has had.
- A shared secret's name is the SHA-256 of what it is of: an emulation epoch's id for its state, a reusable
  KeyPackage for its private keys, an account's earlier MLS key for its signing key, and an earlier device
  group's place for that generation's last archive key, as it is carried over. What a device leaves beside
  the seals of an epoch is of `computers <chain> <devices> <epoch>`, and is the one that is not versioned: the
  list of the validators' keys, each `bytes`, and whatever a later version adds after it.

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

## The shape of a link

`link::path` makes the path after the program and `link::of` reads it back, `None` for a path
that names no valid address: the resource's program (two segments, `@owner` and name, when its id holds a `/`), kind and id,
each part of its anchor as `kind:id`, and a message's seq last when the link names one. Chat's older links put their form
before the same path (`chat/at/...` and `chat/embed/...`, always with a seq): `link::chat_path` makes them and
`link::of_chat` reads them, so the form has one owner.

## The view and its frame

conversations-view (`crates/app/conversations/view`) draws one conversation, opened by its link,
and a view that owns a place embeds it there. What the two hand each other is `frame` of
`crates/lib/screens/conversation`, which every such view links and none of them this program, in borsh:
`Given { entry }` is how far the reader had read on entry, and the unread line stands over the first
message after it that they did not write; `THREAD_OPEN` asks the embedder to
open a thread, on the reply `seq` names where one was pressed or linked
(`ThreadOpen { at, root, seq, landing, reply, root_row, .. }`, `landing` where no press asked and the message the
route named stands in that thread, `reply` where the press asked to write one, `root_row` the message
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
`said_to`, whom the embedder knows a message there was put to though its words name nobody, and
`told_by`, whose work the conversation is about, so that what that account says there to nobody by name is for whoever follows it;
`Given { writes_to }` names whom the words written there go to where the title does not, for the field to ask by;
`Given { hidden }` says the embedder puts the frame away and keeps it in its tree: the view stands as it was for as
long as the host has it on the screen, as in a page that slides off, and once `host.visible` says that it is off, it
stands no question and draws nothing until it is shown again. So the embedder keeps such a frame laid out at its size
where the host finds it off the screen, as past the edge of a box that clips it. In a box of no display the host never
lays it out and tells it nothing, and the conversation stays live there; `Given { full_width }` gives words the whole width of its pane;
`Given { floats_on }` (`Ground { field, left, right, .. }`) says the frame stands over a screen that is
not the conversation's, on a ground the embedder draws: the messages, what is under way and the field draw none of their own.
The field's row is `field` pixels tall with one line in it, at the foot, and leaves `left` and `right` clear beside it for
what the embedder draws there. The words fade out in that ground at the frame's top, so what the embedder draws over it needs
no strip or line under it. The frame
is as tall as the field in it once the first messages are read, which is how its embedder knows that they are there:
the view draws nothing before that, but an app draws a line of its own in a frame whose view loads, so any height will not do;
`Given { story }` says the conversation is one agent's own work told to one reader, so the view draws
that work as a story; `Given { start }` numbers the starts of the embedder's view from 1, so a post an earlier start of it left unanswered
is handed to this one; `Given { at_the_end }` says the conversation is of a thing agents work on and names their
conversations, whom it waits for and, once it is finished, who helped, so the view shows that work under the last
message; `Given { said_alone }` shows what people and agents wrote and leaves out notices
nobody replied to; a row's `Piece::Said` is words of the row's
first actor, drawn as a message, whose links, mentions and marks the row's `blocks` hold: the view never reads
markdown out of the words, since only the embedder knows how they were written. The two views ship on separate Sets, so
a field or variant is only ever appended, never moved or removed, and each side reads a body with
`frame::decode`, which takes the prefix it knows and leaves what a newer side added.

### A text for what is written there

A view that sends what is written in the conversation it embeds may have a text of its own for it, such as the mail its
reader pressed to show an agent. conversations-view asks for one with `host.frame_ask`, under the kind
`conversations.next_text`, and a view that embeds such a view hands the ask on to its own embedder, as chat does. An
embedder answers once a person pressed for a text, however long after, or with no bytes where none is to come, and then
it isn't asked again. The text joins the files of the draft, beside what was begun there before, or the draft says that
it goes nowhere because the conversation isn't encrypted. Nothing goes out before a person sends it.

In borsh a text is its length as a little-endian `u32` and its UTF-8, a list its length and its items, and an option a
byte, 0 or 1, and what it holds:

- The ask: `at`, the address of what is written (`resource`: `program`, `kind`, `id`; then `anchor`, a list), and
  `after`, an option: the `id` of the text that ended here last, attached or refused. In the direct room `dm-2-5` of
  `acme/rooms`, after `a1`:
  `0a00000061636d652f726f6f6d7304000000726f6f6d06000000646d2d322d350000000001020000006131`
- The answer: `id`, `of`, the link of what the text is of, `name` and `text`. `a2`,
  `duck://harborlight-fafd4f3a/@acme/mail/1/8`, `Invoice.txt`, `Is it paid?`:
  `0200000061322a0000006475636b3a2f2f686172626f726c696768742d66616664346633612f4061636d652f6d61696c2f312f380b000000496e766f6963652e7478740b000000497320697420706169643f`

Each press gets an `id` of its own, as `host.random` draws one: a text is attached once for each. Where the draft still
has a text of the same `of`, the new one takes its place. Hand a text again until an ask names it in `after`, since a
view that starts over asks again. Answer for the conversation you opened and no other its reader went on to there. And
end an ask you hold, with no bytes, once that conversation leaves your screen: the app keeps its view until then.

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
