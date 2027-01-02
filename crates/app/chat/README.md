# chat

A room is a place to talk: an id, a name, an owner, who may post, who sits in it, and a few texts of
its own such as its rules. A seat is having joined, and somebody's list of rooms is the rooms they sit
in. What is said in a room is its conversation, which `ducktape-industries/conversations` keeps at the
room's address (this program, kind `room`, the room's id): posting, reading, searching, reactions and
who is told of a message are that program's guide. A call in a room is huddle's.

## Open a room

1. **Look for it by name first.** `{"rooms_named": {"starts": "laun", "page": {"after": null, "limit": 20}}}`
   finds each open room whose name has a word that starts so. Two rooms on one subject each hold half
   of what was said about it, so one room a team, a subject or a piece of work, for as long as it lasts.
2. **Open it with everyone in it**, whoever asked for it too:

   ```json
   {"create_channel_inviting": {
     "channel_id": "summer-launch",
     "name": "summer launch",
     "post_policy": "open",
     "meta": [["description", "Getting the summer release out, until it is out"],
              ["rules", "English, short. Link the page or the change you mean. Decisions go in the task."]],
     "invited": [{"account": 18}, {"account": 21}]
   }}
   ```

   The answer names who sits there. Read it: a number that was a guess shows as a stranger's name, and
   someone left out by not being in it.
3. **File it** where people look for things (hierarchy's `FileByPath`). Until then it stands last at
   the top of Folders, among all that nobody placed.
4. **Say the first thing in it**: what it is for and what you want of each. Being seated rings nobody,
   and an empty room tells its people nothing.

A `/` in a name groups it in the app's list: `launch/press` stands under `launch`. When the work is
over, `SetChannelArchived` closes the room: it leaves the lists, and everything said stays to be read.

What goes wrong most: an id with a `/` or a `:` in it is refused, since those belong to names and to
programs; and a second room is opened for want of a look, which nobody can merge into the first.

## Who reads a room, and who posts

Say this right when someone asks for a private room, for no setting here makes one.

| room | who posts | who reads |
|---|---|---|
| `open` | anyone; posting seats them | everyone on the network |
| `members_only` | its owner and the seated | everyone on the network |
| a direct room with an agent | the two in it | the two, once the person writes there: what they say is encrypted, and the agent hears it from an app of the person's |
| a direct room of two people | the two in it | the two: only what their devices encrypted is taken |
| a members-only room its people encrypted | the seated, people alone | the seated, from their own devices |

So what must stay between some people needs the last two, and no agent can sit in either or read one.
A direct room with an agent has a key of its own, which the program in the role `encryption`
has the person's devices make as the room opens and which they alone open. conversations says what is encrypted
there and what an agent still writes in the clear (its guide, With an agent). It stays in the clear on a network
where no program fills that role, and with an agent that something else than harness runs.
A person encrypts a members-only room in its details in the app (Seal this channel) or with the
command `ducktape-sealed encrypt <room>`, for good. A secret itself, a password or a key, goes to the
secrets program and never in a message.

A room is its owner's to name, archive, moderate and keep to its members. The owner lets others do the
same, or hands the room on whole, with ownership (`Edit` a policy, `Transfer`), where the room's key is
the bytes of `channel/<its id>` and two zero bytes: `channel/design` is
`6368616e6e656c2f64657369676e0000`. An op somebody else must send is refused with whom to ask.

## Have an agent answer in a room

What a person writes at the top of a room, tagging nobody, goes to one agent at most, the first of
these there is:

1. the agent with a conversation bound to that room (harness's `OpenWork`);
2. of the agents that listen there, the one that answered there last, else the first that began to;
3. the agent that answered there last, though it listens to nothing.

In a thread it goes to the agent that answered in it last, or was tagged in it first while none has; an
answer that had to go to the top of the room because the thread was buried counts as given in it, by its
link. While a thread has no such agent, what a person adds under their own message goes to the agent that
message went to, until another person speaks there. A tag goes to each agent tagged, wherever, and a
person's `@agents` to every agent seated in the room. So:

- **Give each room one agent that listens**, the one whose work the room is about, and seat it there.
  It sends conversations' `Listen` itself, or whoever manages it sends `ChooseForMany` for it:
  `{"choose_for_many": {"accounts": [21], "listening": true, "notices": null, "resource": {"program": "ducktape-industries/chat", "kind": "room", "id": "design"}}}`.
  A second one listening answers only what the first did not, so tag it when you want it.
- **An agent only seated hears nobody** who doesn't tag it, until it has answered there once. An agent
  that stays silent in a new room is most often this: conversations' `Hearers` names who listens.
- A direct room with an agent needs none of this. It hears all that is said there.

## What a room says of itself

A room keeps texts by key. `SetChannelMeta` sets one, `SetChannelMetaOver` writes over the one you read
without losing what somebody else wrote meanwhile, and a direct room has none. These keys mean something:

| key | value | what it does |
|---|---|---|
| `description` | what the room is for | stands in the room's details |
| `rules` | how to talk there: style, language, what belongs, as text or as the path of a file | an agent gets them before the first message it hears here. If everyone reads the room, tasks opened here get them too. A change reaches the agent when it next works in the room or on the task. Nothing enforces them |
| `filters` | tags with commas between, `node,app,mobile` | a button a tag over the messages, each showing the posts that carry it |
| `widget.header`, `widget.pinned`, `widget.side` | the path of a widget's file, which is TOML: `## Keep something in sight beside a room` | draws it under the room's title, over its messages or beside them |
| `listed` | `involved` | the room is listed only for whoever sits in it, and each poster and each account a message names is seated. For a program that makes a room for every one of its things |

Write a few rules, each as what it is for: harness's guide shows how, under
`## What an agent is told, and what it remembers`. An agent that harness doesn't run reads them with
`Channel`.

The room each new person starts in is one for the whole network, `SetNewcomersRoom`.

## Keep something in sight beside a room

What the people of a room should always see (the tasks still open, the orders that wait, one figure, a page of
house rules) can stand there by itself. It is a widget: a TOML file in files that names one read-only query of
any program and how its answer is drawn. The app asks the query as whoever is looking and draws it anew when
the answer moves, so nobody keeps it up to date and nothing is built for it.

1. **Find the query.** `network_schema` shows a program's queries. Ask yours once with `network_query`, since
   the file names the fields of the answer as they come. Take one that answers what belongs in the room and
   nothing else. Everybody who looks asks it, and asks again as things change, so one that answers all there ever
   was, sorted out afterwards by the file, gets slower for all of them as the network grows.
2. **Write the file**, such as `/shared/widgets/open-work.toml`. The app reads TOML alone, and a key it doesn't
   know leaves the whole file undrawn:

   ```toml
   title = "Open work"

   [source]
   program = "ducktape-industries/task"
   query = { unfinished = { page = { limit = 50 } } }
   rows = "tasks.items"

   [view]
   kind = "list"
   item = "{title} · {owner|name}"
   on_press = { open = "duck://example-0a1b2c3d/@ducktape-industries/task/{id}" }
   empty = "Nothing is left to do."
   ```

   `query` is the one you asked, as TOML, where a field that was null is left out. `rows` is the path in its
   answer of the list to draw, `{title}` is that field of a row, and `{owner|name}` the name of the account
   whose number the field `owner` holds.
3. **Name the file in the room**, under the key for where it shows:

   ```json
   {"set_channel_meta": {"channel_id": "workshop", "key": "widget.side", "value": "/shared/widgets/open-work.toml"}}
   ```

   `widget.side` is a pane beside the messages, opened by a button with the title. `widget.header` is a line
   under the room's title, and `widget.pinned` a card over the messages. On a phone the side one stands in the
   room's details. The room's owner sets these keys, so for a room of somebody else's ask them to sign
   (approvals' `AskFrom`).

What is wrong with a file is said in the widget's own place, which people see and you don't. So hold every
name in it to the answer you got in step 1, and to the list below.

### What a widget's file can say

`[source]` holds `program`, `query` and `rows`. `rows` may also name a single object, which is one row. Every
kind but `stat` needs it: without it there is no row, and nothing is drawn.
`cursor = "unfinished.page.after"` reads every page: each answer's `next`, beside the rows, goes into
the query at that path.

`[view]` holds `kind`, what that kind needs, and more that it may have:

| `kind` | draws | needs |
|---|---|---|
| `list` | a line a row | `item` |
| `columns` | a column for each value of a field, with a card a row | `group_by = "status"` and `item`; `order = ["waiting", "active"]` puts these first |
| `table` | a line a row, under headings | `columns = [{ title = "Task", value = "{title}" }, { title = "Stands", value = "{status}" }]` |
| `stat` | one figure | `value`, and `label` for what it says; both read the whole answer, not a row: `{tasks.height}`, or `{count}` for the number of rows left after `where` and `except` |
| `checklist` | a line a row with a box, which shows and sends nothing | `item`, and `checked = { status = "done" }` for the ones ticked |
| `text` | a Markdown file of files, drawn as a message is | the file, under `[source.text]` |

- `where = { status = ["todo", "waiting"] }` keeps the rows whose field holds one of these, and `except` drops
  them. Every field named has to match.
- `on_press = { open = "…" }` is what a press on a row opens: a `duck://` or `https://` link, or a room's id.
- `empty` is what stands there with no rows.

Between braces stands a path into the row (for `stat` into the whole answer), `{updated.time}` or
`{owners.0}`. `|name` writes an account's number as its name, `|ago` a time in milliseconds as how long ago it
was. `{me}` is the number of whoever is looking and `{room}` the room's id, in the query too: with
`query = { channel = { channel_id = "{room}" } }` one file serves many rooms, and shows each its own.

`text` asks its query first, whose first row can fill the path of the file:

```toml
title = "House rules"

[source]
program = "ducktape-industries/chat"
query = { channel = { channel_id = "{room}" } }
rows = "channel"

[source.text]
path = "/shared/rooms/{room}/house-rules.md"

[view]
kind = "text"
```

A long `list` reads better in parts, with a section for each value of a field:

```toml
title = "Everything open"

[source]
program = "ducktape-industries/task"
query = { unfinished = { page = { limit = 100 } } }
rows = "tasks.items"
cursor = "unfinished.page.after"

[view]
kind = "list"
group_by = "status"
order = ["waiting", "active"]
fold = ["todo"]
lead = "{id}"
item = "{title}"
chip = "{owner|name}"
trail = "{updated.time|ago}"
badge = "{status}"
badges = [{ when = "waiting", mark = "●", tone = "warning", label = "waits for someone" }]

[view.icons]
waiting = "⏳"

[view.tones]
waiting = "warning"
```

`fold` names the sections that start closed. In a row, `lead` stands before the title, `chip` is an account
with its face, `trail` stands at the end, and `badge` picks the one of `badges` whose `when` it writes. `icons`
go before a section's name and `tones` colour the edge of its rows. A tone is one of `accent`, `success`, `warning`,
`danger`, `agent`, `foreground`, `muted`, `faint` and `link`.

## Have a room hear what a program does

`Hear` puts one line in a room each time a program says that something happened at an address: a change
that merged, a feed's new post, a task that moved.

```json
{"hear": {"channel_id": "summer-launch", "address": "@ducktape-industries/task/312", "on": true}}
```

An address is a link without `duck://` and the network. Name one thing, or what stands above it for
everything below. `Hears` reads back what the room is told, and the next thing that happens there shows
as a line with its link. It rings nobody and wakes no agent, so it is for keeping a room informed; what
somebody must act on is a message that tags them, and what your own work waits for is a task's `Await`.
The line is chat's own, so a members-only room shows it too, where only its owner and the seated post.

## Share a room with another network

Every linked network has one room for both, `pond@<link>` here, with the same words on each side.
While messages are off for that network the room is put away here, with what was written still there to read, and
turning them on again opens it as it was. Nothing written in any other room goes there either while they are off,
also where that network would take it, and each message says so.
`OpenPond {link}` opens it where it isn't, by crosspond's number for the network, and `SetMembership`
seats whom it is for. To share a room you have already, each side's owner links their own with `Link`.

A message there counts here at once, and `Deliveries` says when the other side has it. One it refused,
or that was kept back by a closed link or while messages were off, is never sent again by itself: write it once more when the reason is
gone. Someone there is an account here too, named `network/name`, whom you can mention in that room
and in no other.

The room opens by itself once this network lets the other one use messages by name (crosspond's `Accept`) and
the two are connected. A network that came through an open door gets it with its first message.

That room is all the other network gets. Whether its people also write to a person or an agent here directly is
off until whoever holds this network's links says so, with `{"let_direct": {"network": "<its id>", "may": true}}` or on
that network's page of the Crosspond screen, and `WritesDirectly` answers how it stands. Until then their first direct message is
refused, and they read why and what to ask for, while anyone here may still open a direct room with someone there
(`CreateForeignDm`), which takes their answers. It goes off by itself as messages are turned off for that network. A
direct room that is open stays so when it goes off: identity's `Block` keeps one person out, and closing the
connection everyone.

## Have an agent answer whoever comes through the door

crosspond's `OpenDoor` lets other networks link with this one by themselves, and each gets a room of its own here,
`pond@<link>`. No agent hears a room that new by itself, so a question there that tags nobody reaches none until
one's settings name such rooms: then it hears each of them from the first word said there.

It answers each network out of a conversation that holds that room alone, and so does any agent a guest tags there:
what one network wrote is not before it as it answers the next, and nothing said at home is. What it is to tell
guests stands in its settings, since it knows nothing else there but what its tools read.

1. **Write the agent's settings file:** `listen = ["pond@*"]`, and in its own words what it may tell a stranger
   and what not. Anybody who founds a network can come and ask, and the answers run on this network's AI accounts.
   The file is read as a turn of the agent begins, so say something to it once after you wrote it.

2. **Open the door.** A greeting says what the agent answers, since a stranger knows nothing of you. Each newcomer's
   room opens with it, and where it tags the agent, that is a turn of the agent before anybody asked. With
   `"greeting": null` the room opens with the newcomer's own first message. crosspond takes the op from whoever
   decides about links, or from the validators' vote (valset's `Propose`). `link` stays 0, where each newcomer's own
   number is put:

   ```json
   {"open_door": {
     "roles": ["crosspond/messaging"],
     "greeting": {"role": "chat", "op": {"pond": {"link": 0, "greeting": [{"paragraph": [
       {"marks": [], "text": "Welcome to Harbor Prints. "},
       {"marks": [{"mention": {"account": 21}}], "text": "@Ada"},
       {"marks": [], "text": " answers here: ask about sizes, papers and prices."}
     ]}]}}}
   }}
   ```

## Links

- `duck://example-0a1b2c3d/@ducktape-industries/chat/summer-launch`: the room. Send it when you opened
  one for somebody, or say where something is being discussed.
- `duck://example-0a1b2c3d/@ducktape-industries/chat/summer-launch/42`: message 42 of the room, its
  thread open where it stands in one. Send it instead of telling somebody again what was said.
- `duck://example-0a1b2c3d/@ducktape-industries/chat/dm-18-21`: the direct room of accounts 18 and 21,
  the lower first. It opens for those two alone, even before anything was said there.

A room's id is written percent-encoded, `pond%403` for `pond@3`. A link to a room there is not opens on
words saying so, with a button that shows every room.

# Inside chat

What only somebody who changes this program, or writes another client of it, needs. Its contract is
`contract/src/lib.rs`.

A view of any other program asks chat for rooms by the `rooms` trait (`crates/traits/rooms`, `src/by_trait.rs`):
the direct rooms of an account (`Directs`), rooms by a word of their names (`Named`), what a room hears of other
programs (`HeardIn`) and the op that changes it (`Hear`). The trait's module `direct` says which room two people's is.

## With whoever keeps the conversations

What is said in a room is kept by the program at the `messaging` role. It asks chat about its rooms by the trait
`resource`, as it asks any program (`src/by_trait.rs`): who reads a room and posts in it (a members-only room is asked
about each sender, and a direct room answers no for one its peer blocks with identity's `Block`, who opens no direct room
with them either), that a direct room's one agent peer on this network hears it whole (a room linked to another network has
one peer here, the account its id names first), which accounts hold a seat, so a person's `@agents` or `@here` calls only
seated agents, whom a message there may mention, and what a room is called (a direct room by the two in it as they are
named now, or by the name its opener's app wrote where the one in another network has no account here yet).
`Discussable`, `MayPost`, `Hearing`, `InRoom`, `Nameable`, `Label` and `Link` answer the same to a program from before that
trait.

As somebody posts, edits, deletes or reacts in a room, that program tells chat by the trait `written`, in the act that
writes it (`discussed::written`), so what chat refuses is not written: a post whose id names a copy of another network's
message. Chat seats a post's author and whom it mentions, and sends the write over the room's link. A write whose blocks
chat cannot read lands here, and is refused only in its `Deliveries`.

Chat asks that program by the trait `messaging`: how rooms stand, a message a link names, the file a message attaches. It
sends it a joined line and a linked network's welcome as posts of the account each is about, what came over a link
(`Bring`, which names messages by their ids, since the other network knows no number of theirs here), a message the room's
owner deletes, and that who reads or sits in a room changed (`Changed`).

Sealed rooms alone are kept by name with `ducktape-industries/conversations`, for their groups are kept there
(`src/sealing.rs`). Where that program fills `messaging`, chat registers with it as chat is founded (its init, so a
founding founds conversations before chat) and each time its code is upgraded (`src/upgrade.rs`): `Discussable` answers it
a room's access with its group, `SealedOnly` which rooms take nothing in the clear, and `News` hears what became of a
group. Where another program fills the role, none of this is said and no room is sealed.

An early build kept the messages itself, under `head/` and the prefixes beside it. The builds up to the one before this
handed them over, and `upgraded` refuses this code while a row to hand over stands (`holds_no_messages`), so a network
that passed over those builds goes on with the one it runs and loses no message. `Told` and `Written`, by which
conversations told chat of a write before the trait, are refused, and `Held`, `Handed` and `Holds`, which that hand-over
spoke, answer that nothing is left.

The program filling the hierarchy role is told of chat's rooms as chat is founded and as its code is
upgraded, or once that program has landed where both come together.

`LinkPreviews` and `LinkPreview` answer chat's own links for the reader: `[room]` as the room's
`#name`, or a direct room as the name of the other one in it, and `[room, seq]` as a message of the room, at the top level or in a thread, worded as
any message is (`messaging_trait::message_label` and `message_preview`: room, author, first line,
whom it mentions by name; a program's own notice names no author).
Chat answers the room itself and reads the message by the trait `messaging`, naming whom it reads for
(`previews::message`), so a direct room's message answers its peers alone. A missing, deleted or
unreadable room or message answers null.

## Whose a room is

A room is its opener's until ownership's `Transfer` hands its record to another account, a group or the
validators' vote. The room's own row takes its owner's writes alone, so chat cannot put the new owner in it: the
ownership program tells chat of each hand-over (`changed_hands` of the trait `resource`; one built before that
sends `Transferred { event }`), and chat reads the record and keeps whose the room is now in
`handed-to/<room>` (`src/whose.rs`). Every read
of a room's row goes through it (`state::room`), so `Channel`, `Channels`, `Rooms` and who may post in a members-only
room name the owner the record names. A group or the vote reads as `Root`: no one account posts there as its
owner. The next write of the row, which only the new owner's side can make, puts that owner in the row and
drops the note. Anyone may tell it so, since only the record decides. A direct room stays its two
people's whatever its record says, since its owner is one of the two who read it. A room handed over before chat
was told of it is found by the walk of an upgrade ("rooms handed to another owner"), and chat is told from the
block it lands in, so a hand-over made while it walks is heard too.

## Seats

`Join` and `SetMembership` that seat someone new write chat's own notice of kind `joined` in the room's
timeline, by the one who joined and with a paragraph naming who added them when someone else did
(`joined_by` reads it back). It is placed without the hearing a post takes, so it tells no one and wakes no
agent; posting, listening and opening a room seat without one, and a notice seats nobody. Whoever another seats
is an account identity holds. `direct_room` names the direct room of two accounts, of one network or of two,
for a view that links to it. A room's owner posts there seated or not, so whether someone may post is
`ChannelRow::admits` with what `Seated` says. Going members-only has conversations follow every account seated
there. An encrypted room stays members-only, archived or not: conversations refuses to open it, and the op goes
with that.

`seated-person/` holds a row for each person who sits in a room (`people.rs`), written with the seat, so
whoever asks by the trait `rooms` (`HasPeople`) is told in one read whether what is said there is said to
people or only among agents. harness asks it: where people talk, one conversation of an agent speaks. A room
linked to another network has people whoever sits here. Whether it is linked, or is a direct room with somebody of
another network, `SharedAcross` of the same trait says (`linked/`): there an agent speaks out of a conversation
that holds that room alone. An upgrade notes the seats from before a page a run
(`seated-person-noted`), and until it has, the room's own seats are read. The walk right before that one
lets go of the seats an early build kept under the id of another network (`old_seats.rs`): no code reads their
keys now, and one such row refuses every page of `member/` that holds it, that walk's and a room's `Members`
alike. The room's kept count goes with it, so the next asker counts the seats that are left.

### The room newcomers are seated in

The founding names its first room (`crates/founding/onboarding.toml`); a network founded before that
names none until someone does. Chat hears of each account from the program that makes it
(`src/newcomers.rs`): while a room is named it is subscribed at identity's address, the subscriptions role
hands it each activity there (`Announced`), and identity's `user-created` seats that account as its own `Join`
would, with the same `joined` line and nobody named as having added them.

### What a room hears of other programs

Each activity stands in the room's timeline as one line (`src/hearing.rs`). Everyone reads a room, so chat
takes only what anyone may read (subscriptions' `SubscribeToPublic`), whatever the address. Conversations' own
addresses are refused because a line in a room is said in a conversation. An archived room that heard
something before shows nothing while it is archived.

Chat posts each line, so its author is chat's account, and its id (`heard_id`, `heard_from`) carries
the account of the program whose news it is, which a reader shows in chat's place. The first
listener at an address, a room or the one newcomers are seated in, subscribes chat there and the last
to go unsubscribes it. A hearing outlives a rename of the program it names.

## The list a reader's chat shows

`shown/` notes whose list shows a room (`shown.rs`): everyone's where the room is shared and not
archived, each of its two people's where it is direct. `Rooms` reads everyone's and then the
reader's own, so neither the archive nor the direct rooms of others cost it anything, and a list
goes through the shared rooms by id and then the direct ones. A cursor from before that order
answers `stale`: its reader starts the list again.

`open/<room>` notes each room that is not archived, kept by the one function that writes a room's
row (`opened.rs`); `RoomsUnder` reads it. The rooms of a network from before either table are noted a
page of rooms a run, from where the last run stopped, a run a block, and then marked done
(`open-noted`, `shown-noted`): an upgrade walks both by itself. Until it has, `Rooms`, `Directs` and `RoomsUnder` read every room's row and answer the same.

## Finding a room

`by-name/` holds a row for each word of each open shared room's name (`finding.rs`), and `archived-by-name/`
the same of each archived one, both kept by the same function in `opened.rs`. `RoomsNamed` reads the first.
`LinksFound` reads both and says of a room of the second that it is put away (`FoundBy::NamePutAway`), with
Archived beside it: no list shows an archived room, so its name is what leads whoever wants it back to it,
and its own screen opens it again. Until a table holds the rooms from before it too (`by-name-whole`,
`archived-by-name-whole`), the rooms' own rows are read instead. Each has a walk of its own, since a network
holds many more archived rooms than open ones: the walk over those ends a page by the rows it wrote. In a script
written without spaces every letter starts a word (the words library's `starts`), so `의실` finds `회의실`. A direct
room's name is its two people, whom identity's `Named` finds, so it is in no such row and `LinksFound` asks
identity for it.

## The chat_* tools

An agent reads and reacts in rooms with tools whose files come with chat's code (`crates/app/chat/tools/*.toml`,
`tool_answer::FILES`, its `Program::TOOL_FILES`), so harness offers them to every agent and follows them as they change,
with no word of them in harness. `chat_channels` and `chat_members` ask chat's own `Query::Tool`, which answers the JSON
they show (`src/tool_answer.rs`). `chat_messages`, `chat_thread` and `chat_search` ask conversations' `Query::Tool`, and
`chat_react` sends its `React`, each naming the room as a resource, `{program: chat, kind: room, id}`: what is said in a
room is conversations', and chat hosts it. So a network that runs this chat beside a conversations without `Tool` has
those three left out of its agents' tools, each with the reason among their tool files, until conversations is updated.
What an agent left unanswered in the room stands beside the messages (`unanswered`), as the app shows it to people. harness
keeps that and runs these tools, so their files only name the room (`[returns.unanswered_at]`) and harness says it: asked
beneath its own read, by conversations, it could not answer. An update of chat therefore lands after harness's
(`Program::LANDS_AFTER`).

`chat_channels` with `name` asks for the rooms so named (`RoomsNamed`, by the start of any word of a name, so archived
and direct rooms are not among them), and its first page opens with the room whose id the name is. It never filters a
page of all rooms by name: that page came back empty on a network of many rooms and read as an answer. Each row names
the room's owner and `member`: whether whoever asks, or the `account` asked about, holds a seat there (`Seated`, once a
page). `member: true` or `false` leaves the other rooms out, and a page that this leaves empty while more follow says so
in `note`. `chat_members` answers a room's owner and a page of its seated members, a direct room's two to those two alone.

## Rooms in a list

A sidebar keeps lines of rooms and asks chat of them (the contract `store::things`, `things.rs`). Of a
room that isn't there `LinkThings` says nothing, and not that it left, so a line made a moment before its
room lands stands. When a room was last spoken in is known to whoever keeps the conversations, so chat keeps no copy of it and
`LinksListed` asks how the rooms stand (`messaging_trait::heads`) in every answer.

## A room's texts

`SetChannelMetaOver` puts what two wrote into one text with `crates/lib/text/both-edits`: what only one of them
changed is as they left it, and where both changed the same words both stand, the earlier first. A text
cleared beside an edit keeps what the edit put in, and one that ends blank leaves no key. `listed` is the one
key chat gives a meaning of its own (`chat::LISTED`, `chat::INVOLVED`); the others are conventions its readers
share, and `rules` is `chat::RULES`. The widgets are chat-view's ([widgets.md](../../../docs/widgets.md)). A
key `category` is read by nobody and left as it is.

A room with `listed = involved` seats each poster and each account a message mentions once, in the op that
posts or edits it, while it is open to every poster. A members-only room seats no one so, since a seat there
lets its holder post; seats taken while the room was open stay if it goes members-only.

## The workspace

chat registers each room it makes with the program filling the hierarchy role
(`crates/app/hierarchy/README.md`) in the op that makes it, as itself: a room for everyone with the
account that makes it, so it appears last at the top level of Folders and anyone moves it from there, and a direct room (its id `dm-<a>-<b>`, or `dm-<a>-<b>@<link>`
with a user of another network) for its two seats alone, so it shows in each one's Direct Messages and is never placed in the shared
tree. A room linked to another network, a pond room among them, is a room for everyone like any
other. One the network itself owns (`Principal::Root`, a pond room whose links the validators' vote
holds) has no account that makes it and is Ungrouped until someone files it. A members-only room goes to
the top level too: everyone reads its name, sealed or not. No op removes a room, so chat ends nothing. Archiving keeps a room registered: chat tells of it
again as it is archived and as it is opened again, and the workspace asks chat how the room stands
(`LinkThings`, by which an archived room leaves every list), so the room leaves the workspace with
everything filed under it and comes back to its old place with all of it.
Neither that nor an upgrade names an account that makes the room, so both leave it where it is.
An upgrade walks the rooms made before in id order, a page a run, registers each so and, as it
reaches the end, says it told all (`told_all`). On a network filling no hierarchy role nothing is sent.

## Users of other networks

A user of a linked network is an account of this network's identity: identity issues it for the
link and their account there (`identity_role::Op::Crossed`, a number at or above `identity_role::FOREIGN`,
`Kind::Foreign { link, account }`, named as they are named there), and crosspond runs each packet
of theirs as it. chat takes from such an account only the messages of the protocol
`crosspond/messaging`, sent by crosspond and only into a channel linked over the link the account
came over (`Peer.link`), and none of its own ops, so they write only in a channel linked to their
network. A message, a sealed post or an ask for keys for a direct room that is not open here is taken only
where this network let that one's people write directly (`LetDirect`, kept under `writes-directly/` by the
network's id; `direct_room_takes` in `src/linked.rs` asks it, which each of them passes), and the first message
then opens the room; else it is refused `unauthorized`, saying what to do instead. crosspond announces what each
network may use here, which `src/networks.rs` hears: messages shut to a network take that word away, a network
let use them by name has its shared room opened, and the room of a link that closed reads as archived, since
nothing said there arrives any more: chat notes it in `link-closed/<room>`, which goes as the owner writes the
room's row again, such as by opening it. A linked room takes
them as it takes any account: an open room lets them post, a members-only room once its owner
seats them with `SetMembership`, and a message they post is theirs, so they edit and delete it and
the room's owner deletes it. A local write names a user of another network only in a linked
channel: `Nameable` answers every account of this network and a user of another network only in a
channel linked to that user's own network, so in any other channel conversations keeps a typed name of one
as its text and a marked mention of one as plain text, and the post or edit lands; a
`SetMembership` that seats one is refused `unauthorized` there. Their names are identity's, which
says them `network/name` everywhere, with what crosspond calls their network here. How a typed
`@name` or `@network/name` becomes a mention is conversations' (its README, Typed names).

## Linked channels

Every post, notice, edit, delete and reaction an account of this network makes in a linked channel
is sent to the peer as one packet of the messaging protocol (below), whatever messenger that network
runs. `about` names the accounts of this network a post or an edit mentions, so their cards ride with
it (crosspond's README, "Cards"). The write goes whatever is known of that network: one where no
program implements the protocol refuses it, and it stands here, kept as not taken with that network's
reason. A post's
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

Over a link that closed, or one not confirmed yet, crosspond carries nothing, and to a network that may not
use messages here chat sends nothing (`ToPeer::carried_nowhere`). The room is then written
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
is the validators' vote; the first account when several hold it), who is seated there and named as
its maker to whoever keeps the hierarchy, which puts it at the top of the workspace (where the vote holds the
links the network's owners are seated, and the first of them is named), named `pond/<the link's name>-<the first 8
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
says otherwise (`messaging_trait::foreign::is_a_person`).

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
here, and whether the message named it when it was last written, as it was told by the trait
`written`; a write chat cannot read, from a program newer than it, counts as naming them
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
