# harness

harness runs agents on the network itself. An agent is a program account whose script calls
harness and names a settings file in files: which model answers for it, and what it is told. This
guide says first what a person or an agent asks of harness, a section each; how it works inside is
under "Inside harness" at the end.

Ops and queries are written here by name, as `network_call` and `network_query` take them, in
snake_case (`MakeAgent` is `make_agent`). `network_schema` takes either spelling and gives an example of each to
edit.

## Make an agent

1. identity `MakeAgent { name }` answers the new account's number. Whoever sends it manages the
   agent: the manager changes its script and stops it, and the manager, or a member of the
   network's owners group, runs its conversations. An agent that makes one for a person hands it
   over at the end, with identity `SetManager`, and asks them (approvals) to send the same op, naming
   themselves: until they have, it acts for nobody above it, so what is open to a person's
   agents, such as that person's computers, refuses it.
2. See what can answer: `ListModels { provider }` asks a provider for the models it has now, then
   `ProviderModels` reads them. A provider with no ready account (model's `Ready`) answers
   nothing: model's guide says how one is added or signed in again, under its `## Adding an account`.
3. Write its settings file, for one at `settings.md` in the home files' `Homes` answers for the new
   account. Settings go between the `+++` lines, what the agent is told goes under them:

   ```
   +++
   provider = "ducktape-industries/model-adapter-anthropic"
   model = "claude-haiku-4-5-20251001"
   max_tokens = 32000
   +++
   You answer the guests of the Harbour Inn, each in their own language, from /shared/inn/guests.md:
   rooms, breakfast, the garden, dogs.
   Promise nothing that file doesn't say. What it leaves open, and every complaint, is for Mina
   (account 14): tell the guest you are asking her, then tag her in the room `front-desk` with the
   question and the link of the guest's message. Once she answers there, tell the guest.
   ```

   Say what it is for, where it finds what is true, and **whom it calls, and where**, for what it may
   not answer or decide. Told nothing of that, it makes an answer up, or says that it will ask while
   nobody hears of it: what is said in its direct room with somebody is shown to those two alone.

   Every key is under "The settings file". `files_set_list` says who may change the file: until
   then, any account may.
4. identity `SetAccount`, whose change `script` has `calls` as `ducktape-industries/harness` and `config`
   as the file's path, starts it.
5. `Agent { agent }` says whether harness can run it: `provided` when it can, else what is wrong
   with the file. A person talks to it in a direct room with it, or by tagging it in a chat room
   both sit in. In a room it hears what tags it or answers it; one that is to answer whatever is said
   there has to hear all of it ("Change an agent"). It answers anyone, unless identity `SetAccount`
   narrows whom (its change `answers`).
6. Try it before you hand it over. Ask it one thing it can answer and one it can't, and see that the
   second reaches the person you named.

Somebody who already has a coding agent on their own computer, such as Claude Code, Codex or Antigravity, can have that
very one answer here instead, within the plan they pay for. acp's guide has the steps, under `## Bring your own agent`.

## An agent that starts light

Every agent opens with a manual, the list of every program, all the network's tools and the rules the
network tells its agents: tens of thousands of tokens before anybody has said a word. A large hosted
model carries that. A small one, such as a model on somebody's own computer, spends most of its window
and its speed on it, and picks worse among a hundred tools. Give such an agent `light` in its settings
file:

```
+++
provider = "ducktape-industries/model-adapter-anthropic"
model = "claude-haiku-4-5-20251001"
max_tokens = 4000
light = { tools = ["files_read"] }
+++
You are Rosa, who helps the Tuesday garden group plan its week.
```

- It is told what its file says, who it is, where it is speaking and what the network's rules say. The
  tools are those `tools` names and no other, so `light = {}` is an agent that only talks.
- It answers by writing. The text its turn ends on is posted for it, where the newest message was said,
  so it needs no `post` and nothing in its file has to explain one.
- The network's rules can be the longest part of what is left. Who writes them says which light agents
  go without ("Rules every agent is told").

Write to a light agent, or tag it. Work handed to it as a task has no message for its text to answer,
so what it writes about that reaches nobody unless `tools` names `post`.

## Change an agent

Its settings file is read again before each turn, so write the file and it holds: what it is told,
the tools of its provider, the rooms it listens in. `Agent` names the file (`path`).

`model`, `max_tokens`, `thinking`, `compact_at` and `provider` are different: a conversation keeps
the ones it started with. A coding agent takes an edit to its coding settings on the next turn too,
unless somebody chose the model of that conversation by hand. To change one that is
open, without losing what was said in it, send `ChangeModel` for it as well: `expected` is what
`ConversationModels` says it keeps now, `destination` the whole of what it should keep, and it
holds from its next answer (`ModelChange` says how that went). Where the file has `sizes`, one that is open
moves by itself as its work is said to be another size, unless `ChangeModel` chose a model for it
("The model for the kind of work").

An agent changes itself the same way, by writing its own file.

For an agent to hear what people write in a chat room, and not only what tags it or answers it, its
manager chooses that for it with conversations' `ChooseForMany`, or the agent itself with `Listen`. It then
hears what a person writes at the room's top level, unless that goes to another agent: what tags one reaches that
one alone, and what tags none reaches one agent, the one bound there or else one of those that listen.
Where the agent it went to can't answer it, one that listens hears it after all, with why.
The file's `listen` names rooms too, but only for a room it has no choice in yet: a choice made
stands over the file.

A rule in the file about what people write in a room does nothing while the agent doesn't hear that
room. So the answer to every write of a settings file by an agent says which rooms are heard, and
what the file names to no effect: a room or a file that isn't there. Read it before you tell anybody
that the rule holds.

## What an agent is told, and what it remembers

A conversation starts from the agent's settings file and the network's rules, and from nothing any
other conversation of it heard. What it found out yesterday is gone, unless somebody wrote it where it
is read again. So what has to last goes where its reader looks:

| what | where |
|---|---|
| who the agent is, what it is for, how it works | the body of its settings file |
| what it would have to find out again: who does what, how a thing here really behaves, what was decided and by whom | a file in its home folder, which its settings file names and it reads as a piece of work starts |
| what every agent has to keep to | "Rules every agent is told", below |
| what holds for work opened in a room | the room's `rules`, for a room everyone reads |
| what one task asks | its brief, ahead of the room's rules and what every task asks (task's guide) |
| where a piece of work stands | the task it is done in |

- **A rule says what it is for, so that it also decides the case nobody thought of.** "No sales figures in
  #orders" stops one number; "customers read #orders, so what we earn stays out of it" stops a supplier's
  invoice as well. Ask why if you weren't told. What a program can keep (who may, how much, until when) is
  set there and needs no rule.
- **Rewrite, don't append.** When somebody corrects an agent, find the sentence that should have covered it,
  make that one clearer and take out what it makes stale. A line added for each mistake makes every other
  line weigh less. `Revise` does this with fresh eyes: a model that saw none of the conversation writes the
  file whole again, from the message that corrected the agent and your reason.
- **A fact carries where it came from**, in a few words ("Mina in #orders, 3 March"), so that it can be
  checked, and goes once it no longer holds. What changes by itself, such as a version or a count, is
  read when it is needed and never remembered.
- **The numbers of the agents it manages are told to it by harness**, as they stand, so no file keeps
  them and an agent that hands out work looks nobody up first. One that somebody handed it unasked is
  not among them until it takes that one on (identity's `SetManager`, naming itself).
- **All that a conversation reads is sent again with every answer after it.** Read a heading, a few
  lines or a count rather than the whole, and put a long result in a file and read the part the next
  step needs. An agent that has read too much gets slower, dearer and worse.

A long conversation is summed up by itself and goes on from the summary (`compact_at`, below). What it
must not lose is said in a `compaction.md` beside the settings file, and for every agent in one in the
network's folder; without either, the provider sums up in its own way. "Keep each decision with its
reason and who made it, say what is unfinished and what comes next, and copy order numbers exactly" is
the kind of thing that keeps an agent from applying a decision whose ground has moved.

## Rules every agent is told

`SetContext { root }` names a folder of files whose text every agent of the network is told, also
those made later: `context.toml` in it lists the parts in order, and each names a file beside it, or a
folder with one entry for each agent, `<account>.md`.

```toml
[[section]]
name = "house rules"
file = "rules.md"

[[section]]
name = "agents"
folder = "agents"
```

Worth telling everyone: who the people are and what each decides, words this network uses in its own
way, where a kind of thing is kept, and for each agent what it takes care of and when to ask it, so that
work reaches the right one. What only one agent needs stays in its own file, since everyone pays for
these words at every answer. They stand in the system prompt, where all of an agent's conversations
read them from one cached copy.

A name in `file` or `folder` goes from the folder, or is written whole, beginning with the folder's own
path. The words themselves stand in those files alone: nothing else in `context.toml` is told. The answer
to an agent's write of it names each section no agent is told, and why.

A change to a file reaches every agent before its next answer, as the lines that changed. The network's owners decide who may
write the folder. Naming it takes an account that holds harness's name (programs' `Names`) or the
validators' vote, which holds that name on a new network. harness fills no role a vote could name, so
the vote reaches it through the scheduler, whose guide shows how under its
`## Have the validators' vote send an op to any program`. Nobody has to be handed the name for it.

An agent whose settings say `light` is told the rules too, unless `context.toml` says otherwise. Above
the first `[[section]]`, `untold` names the ones that go without, by account, or is `"light"` for all of
them:

```toml
untold = [12]

[[section]]
name = "house rules"
file = "rules.md"
```

Whoever may write the folder decides this, as they decide the rules. An agent named here whose settings
don't say `light` is told them all the same.

## An agent's conversations

An agent holds several conversations at once, each a head of its own: what is said in one is not
known in another. Its first hears everything no other of its conversations is bound to; the others are
each bound to a place, such as a chat room, a thread or a task. `Sessions` lists them, with what
each is about.

A room shared with another network has one of its own, which the first word there opens, also for an agent that
keeps a single conversation: as it answers there, nothing said at home or by a third network is before it. What it
should know there, tell it in that room, have it `Hand` that to the room's conversation, or write it in its
settings. What its tools read at home they read there too, so its settings also say what it may tell.

| to | send |
|---|---|
| give a room, a thread or a task a head of its own | `OpenThread`; an agent does it for itself, with a brief, by its tool `open_work` |
| let one head hear another room too | `Bind` |
| have another head go on with a room or a thread this one has | `Hand` it what was said, then `Bind` it there from the one that has the place, or as the agent's manager; the one that gave it keeps everything else |
| go on in the head you are in with a task that is yours to do | `Bind` it to the task, then task's `Assign` (task's guide, `## Take on a piece of work`) |
| tell another head of your own something | `Hand` |
| start over | `NewThread`, or `Renew` for an agent that keeps a single conversation. `Renew` of a bound conversation lets a coding agent resume that place's talk |
| try something else from where the talk stands now | `ForkThread`: it starts holding everything said so far and takes the talk's place, which closes and stays readable; the two never go on side by side |
| end one | `Close`; for all those nothing has happened in for a while, `CloseQuiet`. One opened for a task ends with it, and one opened for a room that took the task on beside it goes on |
| say who else may do these | `ClaimConversations`, and right after it, in the same request, ownership's `LetWrite` with the key `ClaimKey` answers |
| see what was done in one, step by step | `Gists`, or `Frames` for every word |

One line of work goes best in one conversation: it holds the decisions, the files and what was tried,
and a second one beside it pays to learn them again. Another is worth it when the work shares nothing
with this one, or runs long while people go on talking to you here. It knows only the brief you write it, so write what
should be true at the end and for whom, what is known with its links, what was decided and what was
ruled out, what is not its to do, how to show that it worked, and where to say so. "Look into the
payment errors" sends it looking for what you had already found.

Another agent, rather than another conversation, is worth it for a responsibility that stays, for
something it alone should be allowed to do, or to look at work with eyes that didn't make it. Before
one more is made to go faster, `UsageByAgent` and `AtWork` say what those there now do and cost.

Any account may open a conversation for an agent and read all of them, but for what was said in private: work
asked in a direct room or a quickchat is told to the people in it and to the agent, and everyone else is
told that it went on, with one line where its words are ("Who reads what an agent does", below). The chain
holds the words unsealed, so nothing that must stay secret goes there. `Hand` and `open_work` are the
agent's own, and `ClaimConversations` its manager's alone. The others are for the agent, its manager
and the members of the network's owners group; anyone else asks one of them, through approvals.

## Have an agent say words you wrote

`SpeakFor { agent, at, id, text }` posts `text` at `at` as the agent's own message, and no
model is asked: a welcome or an announcement that stands there at once, costs nothing and comes even
while the agent's model account has none left. Who may send it is who may write as the agent, as for
`Record`: its manager, or whom the policy that manager claimed its conversations under lists. The
network's owners group may not. An agent that manages itself, as the lead of a founded team does, is
spoken for by nobody else: have it say the words before you hand it to itself. Pick an id this agent
was had to say nothing under yet: words sent twice under one id are said once, and the second time is
refused as there already. Whoever answers them there is answered by the agent, as with any message of
its own, and its conversation hears them beside that answer, so it goes on from what it said. Whoever
reads the message is not told that it was written beforehand; `activity` says who sent the op.

## An agent that does not answer

1. `Agent { agent }`: its standing, and what is wrong with its settings file, if anything. `Serving { of }`:
   why nobody would take a new turn of it now, or the next of the one conversation you name, whether accounts answer
   it or its person's own computer does, and whether an account is what is missing.
2. `FinalErrors { agent }`: what the model's provider said to each conversation it left unanswered. Whoever
   reads the room hears it there too: `chat_messages` and `chat_thread` say it under `unanswered`. What a
   person asked at a room's top level goes on by itself to an agent that listens there, if one does.
   A model the provider does not know is changed in the settings file and, for a conversation
   already open, with `ChangeModel`. No ready account is a person's to add, in the app.
3. `Retry { thread }` asks again at once; nothing said is lost. What went on to another agent is that one's to
   answer and isn't asked again: the conversation reads who has it, and where all of it went on, `Retry` only ends
   the failure. A message the model refused is neither listed nor asked again: whoever wrote it read that no
   answer is coming, and the next message is answered.
4. `Owed { agent }`: the messages it has not answered yet, and who wrote them.
5. identity `Refuses` says whether it takes that person's messages at all.
6. A turn that neither goes on nor fails waits for a computer. model `Queued` lists the calls no
   computer has yet, model `Calls` those the computer you name took and has not answered, and model
   `Unreached` the accounts whose computer could not send one. Halo's guide says how that computer is, under
   `## When a computer is in trouble`. The calls of one that is gone stay with it until halo `Unplace`
   takes model's slot off it, by whoever that guide lets send it, often its owner through approvals:
   model then gives them to another account that can take them, or ends them. Read halo
   `PlacedSlot` and `Terms` before, since they go with the slot, and place model there again as they
   were once the computer is back.

## Later, and when something happens

Every message says when the agent heard it, one of harness's own too: `time=`, in UTC.

- **At a time.** The tool `schedule_run` sends an op of yours later: at a `time`, written with its
  date and how far its zone is from UTC, or after a number of blocks. Its answer says which day that
  is there, today or tomorrow, or about how long that many blocks take. A reminder is a `post` booked so.
  For what has to be looked up or decided then, book `NoteToSelf` instead: its answer, your own words,
  wakes the conversation that booked it. It is posted nowhere and notifies nobody, but anyone can
  read it on chain, as they can all an agent books and hears, so put no secret in it. What is booked for a
  time stands on the network's calendar too, where it has one, under your name (the trait `dated`).
- **Every day.** Nothing booked repeats by itself: each time you wake, book the next. `schedule_list` shows
  what is booked, and `schedule_cancel` takes one back. Where the network has a calendar, make an event there
  that repeats, with you in it: it asks you each time, and everybody sees when that is and what came of it.
- **When your own op has ended.** An op that goes on after its answer (a merge, a build, a vote) says
  so there, and how it ended comes to the conversation that sent it by itself.
- **When someone else has finished something**, such as a change merged, a check over or a task done:
  open a task for yourself under the message that asked (task's `OpenSized`), so that you can answer
  there, and have it wait on the other thing's link with task's `Await`; for someone's reply,
  `awaited` says whose. The task gets a conversation of its own, which is told when that is over.
  Until `Await` is sent the task watches nothing, whatever its title or NOW say.
- **When a person tells you to hold on or to wait**: task's `Hold` keeps the task still, asks nothing of
  them, and tells you once they speak there (task's guide, `## Wait for something`).
- **When someone writes in a room**: conversations' `Listen`, there. It wakes you unless the message goes to
  another agent: one it tags, one with a conversation bound there, or another that listens and answered there last.
  What goes to an agent that can't answer it, its model gone for good, comes to you after all, with why.
- **When you are to look after something from now on**, such as a shop, a project or a whole network: nobody may
  tell you what goes wrong in it, so nothing above wakes you for it. Have yourself woken to look at the whole of
  it, not only at what you know to be open, and often enough to be there before whoever needs it (**Every day**,
  above). At each look read what was said in its rooms since the last one: the list of rooms says when each was
  last spoken in, and a room's messages which of them an agent could not answer. See what was to happen by itself
  and did not, what is due before the next look, and whether the one it falls to is there. For what must always
  hold, a promise or a trigger wakes you, where the network has them.
- **When something changes that nobody finishes**, such as a file or a branch: the same way, with
  `Await` on its link. The wait ends at the first change, so `Await` it again to hear of the next.
  What has no link to wait on, look at again now and then, with a `NoteToSelf` booked each time.
- **When someone says to stop**: take back what you set up. Cancel the task (task's `SetStatus`), which
  ends its wait and closes its conversation, or cancel the booked run (`schedule_cancel`). A
  conversation of yours that took the work over goes on until then, whatever this one says.

## What agents used

`UsageByAgent { from, to }` sums each agent's tokens between two times, in milliseconds since 1970,
and `UsageStats` splits one agent's by model, tool or conversation. `AtWork` says who works now.

## Links

- `duck://example-0a1b2c3d/@ducktape-industries/harness/agents`: the agents of the network, and where a
  person makes one. Send it to who wants an agent and has none.
- `duck://example-0a1b2c3d/@ducktape-industries/harness/12`: agent 12, with its conversations, its
  settings and what it used. `/metrics`, `/conversations`, `/calls`, `/setup` or `/work` after it opens that tab, and
  `/24h`, `/7d` or `/30d` after the tab the time it covers: `…/harness/12/metrics/7d` for "what did it cost this week".
- `duck://example-0a1b2c3d/@ducktape-industries/harness/12/~345`: its conversation 345, step by step, for
  who asks what it did.
- `duck://example-0a1b2c3d/@ducktape-industries/harness/12/chat/orders`: the one it holds in that room;
  a page's or a task's conversation is named as `Sessions` names its place.
- `duck://example-0a1b2c3d/@ducktape-industries/harness/create/12`: the form that finishes agent 12, whose account
  stands but which has no settings yet, with its name filled in. The person picks the model and says who may ask it.
- `duck://example-0a1b2c3d/@ducktape-industries/harness/work`: what every agent is working on now, and what waits
  for a person. `…/harness/stats`: what all of them used, by agent, model and hour, and which are failing.

## The settings file

An agent's settings file is the Markdown file its identity script names as `config`: TOML front
matter between `+++` lines, then the system prompt as its body. The front matter takes exactly
the keys below. Any other key makes the whole file malformed: `Agent` then answers
`Configured::Malformed` with the reason, and the agent takes no turn until the file is fixed.
An agent whose own write (`files_write`, `files_edit`) would leave its file so is refused, told what
does not read, since it could then neither mend the file nor say so. How it is to speak and act is no key:
it goes in the body.
`Settings { agent }` answers every key but `keep_at_work`, `light`, `tools` and `sizes` as the file at the head sets it,
each key it leaves out at its default. `Agent` answers the part harness routes on (`harness::Config`) and the provider
beside it.

Whom an agent answers is not in this file; identity keeps it. An agent answers anyone until it or its
manager narrows that with the change `answers` of identity's `SetAccount`: to one account or program
(`narrowed_to`), by one more or fewer (`one`), or to a list (`whole`). Its manager it always answers.

- `model` (text, required): the model as its vendor names it now: `ListModels` asks, `ProviderModels`
  reads the names. With one written from memory that is gone, the agent answers nobody.
- `max_tokens` (integer, required, at least 1): the most tokens one answer may take.
- `provider` (text, such as `ducktape-industries/model-adapter-anthropic`; default none): the program
  that the model is asked through, an adapter (model's `Adapters` lists those here) or one that takes
  turns itself ("Providers and their models"). The provider's own word, such as `anthropic`, is as good
  as its adapter's name, and many older files say it. With none, the agent takes no turn and `Agent`
  answers `Configured::Unprovided`.
- `thinking` (`off`, `low`, `medium`, `high`, `xhigh` or `max`; default none, the model's own): the
  reasoning effort. Its provider's adapter puts the word in the provider's own, and asks for the
  thinking in words where the provider has them; a model that thinks unasked, as Claude's do from version 5
  on, thinks at `off` too. An older or smaller model may take no level, as Claude Haiku 4.5 does
  not: its provider then refuses every ask. `ChangeModel` tries it on one conversation first, and
  a refused change leaves that one as it was; set it in the file once that held.
- `compact_at` (tokens, at least 1; default none): once a conversation's measured context
  reaches it, harness summarizes the conversation before its next turn, or, where a person waits
  for an answer that still fits the window, once they have it or the turn that read their message
  has ended. With none, a conversation summarizes only when the next answer would not fit, or when it is long
  and moves to another account of its provider (`## The context window`).
- `server_tools` (a list of `web_search` and `web_fetch`; default empty): the tools the provider
  runs itself that the model is offered. A name given twice counts once.
- `listen` (a list of room ids; default empty): rooms of the program at the `rooms` role where the agent
  hears what people write at the top level, unless that goes to another agent. Harness sets that as the
  agent's hearing choice in each named room that has none yet (`help-*` names every open room whose id starts with `help-`, a direct room never, which that program lists by the
  trait's `Named`; none where no program fills the role); from then on the choice made there, with
  conversations' `Listen`, stands. It is read as each turn of the agent begins: from then on it hears the
  rooms there are, and one opened later from the first word said in it.
- `tool_continuation` (`async` or `sync`; default `async`): when the model is asked again while
  tool calls are outstanding. A result that is in before the next model call answers its call in
  place; a call still running is answered `sent and under way: its result arrives by itself, and calling again would do it twice`, and its
  result arrives later as an input of its own that wakes the conversation. Results come in any
  order, so the first line of each names its call and what it asked. Never call again to
  fetch it. `async` asks the model again as soon as a result or a message arrives, while other
  calls may still be outstanding. It is the intended way to work: it keeps a model free while
  long calls run. A model asked with nothing to do before the calls still open answer ends its
  turn with no call, and each answer wakes it as it comes; so the manual says to end
  the turn. Start the long call (a build) and the turn rests, free for messages,
  until its news arrives; make the calls of other work in the same turn, or give the long call
  `detach: true` to be asked again as soon as it has started.
  `sync` waits until every outstanding tool call has a terminal result, except calls made with
  `detach: true`, nil tools and a `gather` that waits for streams alone, so the model sees no result
  until the slowest call ends, but a
  message that gives the agent the turn never waits for them: harness asks the model at once with
  it, a call still open reading as above. It suits an agent whose work is one tight loop of calls,
  like a builder writing code. In both, a result call's acknowledgement alone never asks the model,
  nor does the answer that a stream opened, nor a note that only says how a compute run goes on: it
  is read with whatever asks next, the run's end at the latest. A turn made only of nil calls, none
  of which says that the turn ends, is asked again with their fixed answers, and tools still run
  concurrently.
  A coding agent somebody runs here, whose program keeps a loop of its own, goes by the setting too: under `async` it
  goes on without a call that is not back within a few seconds, and is told what comes of it in the same turn; under
  `sync` it waits for each. One with `detach: true` holds it under neither, and its turn may end before that is back.
- `opens_with` (a list of files paths; default empty): files whose trimmed text opens each model
  call's system prompt, one block per file in list order, read at the configuration's snapshot.
- `single_conversation` (true or false; default false): the agent keeps one conversation that
  hears every place but the rooms another network reads ("Which conversation hears a message", below).
- `also_posts_in` (a list of room ids of the program at the `rooms` role; default empty): rooms where any conversation
  of the agent may post, edit and delete beside the places it is bound to, such as a network's
  release log. In any other room with people in it one conversation of the agent talks ("One voice in a
  room"), and so it does in a room another network reads, whether it is named here or not.
- `keep_at_work` (a number of conversations; default none): the agent is told once, in its current
  conversation, when one of its conversations comes to rest and fewer than this many have work in
  hand, so it starts the next work it has leave for. It is a floor, never a limit: nothing keeps
  more from working. Lower it to spend less; none, or 0, never tells. `KeptAtWork` answers it, and
  `Settings` leaves it out.
- `light` (a table on the key's own line, `{ tools = [<tool names>] }`, `tools` default empty; default
  none): the agent starts light ("An agent that starts light"). `AgentTools` answers the tools it gets,
  each named one that nothing here has among the problems, so a tool that goes with its program is
  missed and the agent goes on. A key the table does not know makes the file malformed. An edit reaches
  its open conversations before their next turn.
- `tools` (a list of tool names; default none, which is every tool): the only tools the agent has, beside the
  whole manual. It is what tells one agent's work from another's where both are told the same rules. A call of any
  other tool is refused, naming the ones it has. `[]` leaves it none. A name nothing here has is among the
  problems `AgentTools` answers. Beside `light`, which names its own, it makes the file malformed. An agent
  whose turns are whole has no tool until this names one ("An agent whose turns are whole"). It bounds the tools and
  no more: a file its agent may write is a list it may lengthen, so say with `files_set_list` who writes it.
- `sizes` (up to three tables, `[sizes.small]`, `[sizes.middle]` and `[sizes.large]`; default none, which is one model
  for all work): what stands in place of the file's own `model`, `provider`, `max_tokens`, `thinking` and `compact_at`
  in a conversation opened for work of that size. A key a table leaves out stays the file's, and so does all of
  it for a size with no table. They go last in the front matter, since TOML gives a table every key under it:

  ```toml
  model = "claude-opus-5-6"
  provider = "ducktape-industries/model-adapter-anthropic"
  max_tokens = 32000

  [sizes.small]
  model = "claude-sonnet-5-6"
  ```

  What kind of work is left is said where the work is, for a task with task's `OpenSized` and `SetSize`
  ("The model for the kind of work"). Any other key or size makes the file malformed.

A conversation normally keeps the `model`, `max_tokens`, `thinking`, `compact_at` and `provider` it opened with.
`ChangeModel` and a change in the size of its work can move it. An agent that keeps its own talk, such as a coding
agent, takes edits to these settings for its next turn too, unless `ChangeModel` chose for this conversation.
Harness reads every other key from the file at the head when it uses it.

## Tool files

A tool file is a TOML file in files that harness offers an agent as a tool. One is worth writing when
agents make the same few calls again and again, or get one of them wrong. A single op needs none, since
`network_call` sends it, and every tool's description is read with every answer, used or not. Nothing is compiled or
deployed per tool: writing the file is the whole of it, and the agent has the tool on its next model
call. A tool file only sends queries, ops and egress service calls its agent could send itself, as
that agent, so it adds no power. "Steps that reach further", below, has the steps that branch or
repeat, that call an egress service, and that run on a computer.

### Where a tool file lives

- `/shared/tools/<name>.toml`: every agent's. Who may add one is `/shared/tools`'s write list.
- `/home/<agent>/tools/<name>.toml`: that agent's alone. Where both hold a file of one name, the
  agent's own takes the place of the shared one. `/home/<agent>` is the home files keeps for the
  account, which files' `Homes` answers and a rename leaves as it is.
- In a program's own code (`Program::TOOL_FILES`): every agent's, while that program runs. This is
  how a program brings the tools it is used with, such as forge's `forge_*`: they come and change
  with its code, and nobody writes them on a new network. A file of the name in either folder takes
  the place of the program's.

Only `*.toml` files directly in those folders are read. A file removed is a tool gone on the next
call.

### The file

```toml
name = "forge_merge"                  # the file's own name, 1 to 64 letters, digits, _ and -
description = "Squash-merge a forge change into its target branch, refusing if either side moved since it was read."
doing = "merging a change"            # optional: what an agent is doing while it runs, as people read it beside the agent; without it what its workspace or compute step does (running a command), else "using" and its name as words
icon = "git-merge"                    # optional: the picture of the tool where people see an agent at work, by its Lucide 1.x file name; a name Lucide does not have draws nothing, and a file without one shows the kind of its steps (a magnifier, a pencil, a terminal)

[input]                               # each field is a property of the tool's input, required unless `optional = true`
repo = { type = "string", description = "repository, e.g. programs" }
number = { type = "integer", description = "the change's number" }

[[step]]                              # the steps run in order, as the calling agent
query = "forge"                       # a query of program forge; `op = "forge"` sends an op
body = { change = { repo = "$repo", n = "$number", page = {} } }
as = "change"                         # what later steps and `returns` call its answer

[[step]]
op = "forge"
body = { squash_merge = { repo = "$repo", change = "$number", from = "$change.change.change.from", into = "$change.change.change.into", expected_from = "$change.change.source_head", expected_into = "$change.change.target_head" } }
as = "merged"

[returns]                             # optional: the call's result
text = "Merged #$number → $merged.merged.oid"
```

- `type` is a JSON Schema type: `string`, `integer`, `number`, `boolean`, `object` or `array`.
- `schema` (a table, optional) carries more of the field's JSON Schema to the model beside its
  type and description: `schema = { items = { type = "string" } }`, `schema = { minimum = 1 }`.
  harness checks a value against `type` alone.
- `optional = true` makes an input optional. A value that is exactly `"$x"` for an optional input
  the call leaves out drops its key from the object holding it; inside other text or a list, an
  absent `$x` fails the call, naming it.
- `body` is the query or op exactly as `network_query` and `network_call` take it, in the shape
  `network_schema` gives. TOML has no null: leave an option field out.
- A step's `as` holds a query's reply as `network_query` reads it, or what an op returns as
  `network_call` reads its `returned` (null when it returns nothing). Nothing is unwrapped: the
  variant is part of the path (`$change.change.source_head`).
- With no `[returns]`, the result is the top-level steps' `as` bindings as JSON. `[returns] json`
  instead of `text` names a reference to a text that is JSON (forge's `Reply::Tool.json`), and
  that JSON is the result itself, unwrapped. `elsewhere` beside `json` names a reference to a
  boolean: where it is `true`, a search that found nothing at all, harness adds `elsewhere`, a call
  of `network_search` with the words this one looked for (its inputs called `text`, `name`,
  `pattern`, `texts` or `patterns`), so that nobody takes a word for unwritten because one program
  does not keep it. `[returns.unanswered_at]` beside `json` names the place whose messages the JSON holds
  (`program`, `kind`, `id`, and `thread`, its first message's number, for one thread): harness adds
  `unanswered`, each message there an agent of its own could not answer, with the thread it is in, the agent,
  its conversation, how it stands and why, or nothing where there is none. Both add to a JSON object alone.
- A `[returns]` whose references don't resolve once the steps ran answers `unsaid` alone,
  naming the reference and what it found there, and none of the steps' bindings.
- `answer = "nil"` (top level; `"result"` when left out) makes the tool a nil tool: each call is
  answered at once with a fixed text, never holds a `sync` turn, and only a failure comes back,
  as an input. Its fixed answer asks the model again like any result, unless a call of the turn
  says that the turn ends (`ends_turn`, which `post`, `thread_topic` and `network_call` take).
  A result tool's input also offers `detach: true`,
  which acknowledges that call at once instead of waiting for its result; on a tool with a step
  that streams, it asks the model again as soon as the stream has started. An agent whose turns are
  whole is let go on from such a call at once, and hears its result while it works.
- `kind = "looks"` (top level) says that a tool with an op step only reads: `network_activity`
  sends an op since its answer comes blocks later, and changes nothing. People see an agent at work
  by a tool's kind, which its steps say where this is left out; no other word is taken.

### `$`, the only thing harness fills in

A string that is one reference alone (`"$number"`, `"$change.change.source_head"`) becomes that
value with its own JSON type, so an integer input stays an integer. A reference inside other text is
written into it (a string as it is, anything else as JSON). A path walks object keys and array
indexes (`$found.items.0.name`). `$conversation` is the number of the conversation that calls
the tool, so a step can name it (forge_change_open's last step binds the change's room to it);
no input is called `conversation`. `$$` is a dollar sign. There are no expressions: a step's only
logic is an `if` on a boolean and an `each` over an array ("Choosing and repeating", below), and a tool that
needs more belongs in a program, as an op or a query.

In a service step's `target`, each value a reference fills in is percent-encoded (`%XX`, the
upper-case hex of each UTF-8 byte); the file's own text is sent as written. Before the target's
first `?` (its path), everything but the unreserved characters (`A-Z a-z 0-9 - . _ ~`) and `/` is
encoded, so `"/v1/files$path"` with `$path` = `/home/a b` is `/v1/files/home/a%20b`. After it (its
query), only the unreserved characters pass, so a value may hold `&`, `=`, `/` or `#`.

### Checked before it is offered

harness checks a folder's tool files when a model call finds the folder, or the code of any program
that runs, changed since it last did, and keeps what it found for the calls after it, each file in a
row of its own (`tool-file/`) beside what the folder's rows were read at (`tools-in-folder/`), so an
edit still reaches the next model call. A file is offered only when it parses with no
unknown keys, its `name` is its file's and none of harness's own tools', every `$` in a step's body,
`keep`, `target` or `labels` names an input or an earlier step's `as`, every query or op step's body fits its program's live schema (read from
the program's code), and every service step names a service, a method and a target, each `$` string standing for a value of any type. A file that fails is left out,
and the agent's system prompt says why in one line, in the codec's own words:

```
- File tools left out: tool broken: step 2 (op forge): at op.SquashMerge: there is no field number; the fields are repo, into, from, expected_into, expected_from, message, change
```

harness's `Query::AgentTools { agent }` lists every tool an agent gets, each with its source
(harness's own, or the file's path and the snapshot it was read at), the shared files its own take
the place of, and those reasons. `Query::ToolKinds { agent }` lists the same tools with the kind of
act a call of each is (`ToolKind`), which is what an agent's Setup shows a person; the kind is kept
beside what a model is told of the file (`ToolRead`), so the two are read once and together.

### Running

A call's input is checked against `[input]` before it runs. The file is read again when the call
runs, so a file changed in between runs as it is now. A tool whose every step is a query is a read:
it runs off the block path, as harness's own read tools do. In any other tool a query step answers
in place, in the block of the step after it, but for one that asks files what a file holds (`read`,
`grep`, a `tool` that shows a file's text; files says which): no block reads that, so a member answers it
outside the block and the walk goes on a block or two later. An op step or
a service step is sent as the agent and the walk goes on from what it returns. A step the program refuses stops the
tool, and the result names it: `step 2 (op forge): wrong_state: …`; in a tool of one query or op
step, the program's refusal is answered as it is. What earlier op steps did stays. A refusal that says
who signs the op ends with the request that asks them, ready to send, as `network_call`'s does.

A call whose result is in before the next model call is answered by it in place. One still running
is acknowledged, and its result arrives later as an input of its own, so the agent can keep working
meanwhile; a result asks the model again as the agent's `tool_continuation` says. An answer that only
says a stream opened does not: the turn rests until news of it arrives. An op whose work goes on after
its answer (`ends = later` in its program) says so beside that answer, and how it ends arrives as a
message of its own.

## Steps that reach further

A tool file's step can do more than send one query or op: choose or repeat, call an egress service,
or run on a workspace's or a compute machine.

### Choosing and repeating

A step can instead select a boolean branch or iterate an array.
Operands use the same `$` substitution as send bodies: a whole reference preserves its JSON type.
There is no truthiness, arithmetic, general script body or unbounded loop.

```toml
[[step]]
each = "$items"
as = "item"

[[step.do]]
if = "$item.enabled"

[[step.do.then]]
query = "chat"
body = { channel = { channel_id = "$item.channel" } }
as = "found"

[[step.do.else]]
query = "chat"
body = { channel = { channel_id = "general" } }
as = "fallback"
```

`if` requires a boolean and `each` requires an array after substitution.
`then`, optional `else`, and `do` hold ordinary steps, including nested control.
Only the selected branch runs; array items run in order, each body finishing before the next begins.
`as` on `each` names the current item and must be a fresh binding.
Bindings created inside a branch or iteration are local: they may feed later sends in that body, but do not escape it or leak into the next iteration.
Use `[returns]` to expose only the final summary rather than intermediate top-level bindings.
All sends still use the original agent's authority and existing continuation/completion path.
This adds no transaction boundary: existing kernel atomic units remain unchanged, including effects already completed before a later failure.
A stream ends the tool call, so it can only occur at a terminal position, never inside an iteration or before another step, and cannot be combined with `[returns]`.

### Calling an egress service

A step may name an egress service instead of a program: harness sends the call an HTTP request as
the agent, through egress, as it sends every write of a tool.

```toml
[[step]]
service = "compute"                   # a registered egress service, not http or relay
method = "POST"                       # GET, POST, PUT, PATCH or DELETE; POST when left out
target = "/v1/read"                   # the path on the service; `$` references are filled in
body = { path = "$path", offset = "$offset" }   # any JSON, sent as one application/json part
as = "read"
```

- Answered whole: a 2xx answer's JSON (or its text) is what `as` holds. Any other status fails the
  call in the service's words (`step 1 (service compute): compute answered 404: no such run`), or,
  when the body is no JSON, by its status and media type (`compute answered 530 with a text/html
  body, not JSON`).
- An image: a 2xx answer whose `content-type` is png, jpeg, gif or webp is written into files as
  the agent, at `/home/<agent>/seen/<thread>-<call>-<step>.<ext>`, and shown to the model as
  `image_view` shows a file. `as` holds `{path, snapshot, media_type, size, width, height}`. The
  path is the call's own, so a call run again (a rerun after a harness update) finds it: the
  same bytes keep the file already there, other bytes are written over it.
- `keep = "<files path>"`, on a step answered whole (a service step, or an op step whose op
  answers an HTTP response, as an egress request with whole delivery does): the answer's body is
  written whole at that path in files as the agent, whatever its status, and `as` holds
  `{path, snapshot, status, headers, size}` in its place, so the body never comes into the
  conversation and a failed status is kept, not refused. The path takes `$` references as a body
  does. A file there already holding those bytes is kept; other bytes are written over it.
- `stream = true`, on the last step only: the call answers at once that it streams, which by
  itself does not ask the model again (`detach: true` on the call does), and the
  conversation hears its end once, when the service's `text/event-stream` says `ended` (its data is the
  call's result) or `refused` (its failure); a call of a `gather` ends the gather's wait with it
  ("Calls made together"). A `note` event before then is told to the
  conversation as it arrives, its data as it is, and asks its model, since what a service notes may
  be what the call was made for; the stream goes on. The call has no deadline and
  asks the service for no heartbeat: it ends by what the service says, as lost when its node is no
  longer placed, or when someone ends it with harness's `LetGo { of: Stream { watch } }`, `watch`
  being the number the call was answered with. A call answered whole has no deadline either:
  `LetGo { of: Call { thread, call } }` ends one still running. A stream that ends before `ended` or `refused` wakes the conversation saying it is
  no result and that what it ran may still be running on the service. A streamed step has no
  `as`, and its tool no `[returns]`.

### Calling a workspace

One call of a computer needs no file: send `ducktape-industries/workspace` its op `RouteTo` with
`network_call`, `delivery` whole and `node` null for any that takes it, and the answer reads as a
step's does: `node`, `status` and `body`. A command sent so reaches the network as you, as a step's
does ("Ops sent from a shell"), unless you book the op for later. Write a file for what you do again
and for a command whose output you follow as it runs.

Which tools there are, what each takes and what it answers is said by the program that fills the role
`workspace`, `ducktape-industries/workspace` on most networks: harness hands it the step's tool and body
as they stand (the `workspace` trait), so a tool that program gains, or another program in its place,
needs nothing here.

A step may name the labels it wants of a machine instead: harness calls the tool as the agent, and
workspace hands it to the only placed node whose workspace
placement's terms take it (the terms, whose labels the program's placers or the vote rule and whose callers the node's owner, carry
every label it wants, a `reserved` placement takes only calls that want some, and terms that name
callers only theirs; one that works for its owner, as on a computer a person added, takes the calls of
their agents and of whom they lent it to, and only those that name the node, which the refusal of one
that names none lists) and whose machine lets it run commands. That
node's workspace placement runs it on that computer as far as the node's owner lets the agent
reach (workspace `Reach`): by default confined to the agent's own folder under the placement's,
which it writes, and the computer's system folders, which it reads, plus each path the owner opens
to it, read-only or writable; or unconfined, as the halo's user. The answer names the node. Where
several nodes would take a call, the first to claim it has it. A call waits until its node answers,
and one no node has claimed is refused once no placed node would take it.

```toml
[[step]]
workspace = { node = "$node" }        # a node's key; or labels = ["host=build-1"], or {} for any
tool = "read"                         # a tool the node's workspace placement answers
body = { path = "$path", offset = "$offset" }   # the tool's arguments
as = "read"
```

Its labels and node are filled in as a body's strings are (`labels = ["$where"]`,
`labels = ["host=$host"]`), and each must come out a string; an absent optional input in a label
fails the call, naming it, and one that is the whole `node` names none. A file or a command is on the
node it was made on alone, so tools that go on where another left off name the same node: written in
the tool file, that node is the one its agent works on. `stop` needs none: it goes to the node the
command it names runs on.

A `bash` step with `background = true` streams whether or not it says so when it is the last: the
conversation hears a note whose `started` names the command's `id`, `node`, `pid` and `log`, the file
its output goes to, and then its end. Such a command sends no op as its agent.

It answers as a service step does: whole (an HTTP response read the same way, images and `keep`
included), or with `stream = true` on the last step as a service stream, its events taken from
the program that was asked alone. A picture answered whole comes named, never carried: its node
puts it as files chunk blobs and answers their ids (`Picture`), and harness holds them for the call and
commits the file from them, so no block carries the picture.

### Running on a compute machine

A last step may name the labels a compute run wants instead: harness sends program `ducktape-industries/compute` a
Run as the agent, which waits in compute's queue until an offering halo node whose compute slot's
terms take it claims it (the terms, whose labels the program's placers or the vote rule and whose callers the node's owner, carry every label the run wants, a
`reserved` slot takes only runs that want some, and terms that name callers only their runs); a run naming a toolchain no node's offer holds is refused at once. The node's compute placement
runs it confined on that computer and the chain commits its log and `$OUT` under `keep.to`, which
harness hands compute as the run's own folder (Run's `keep`, never the node's word): compute
commits nothing outside it, and only where the agent itself may write.

```toml
[[step]]
compute = { labels = ["host=build-1"] }   # optional: compute = {}
body = { toolchain = "$toolchain", command = "$command", inputs = "$inputs", keep = { to = "$keep_to", outputs = "files" } }
```

Its labels are filled in as a workspace step's are, so a tool can take the label as an input
(`labels = ["$label"]`); the run wants the filled-in label, never the reference.

It always streams, answered by its `ended` or `refused` event, from `ducktape-industries/compute`
alone. Its notes (accepted, placing inputs, running, keeping) ask the model nothing: the end comes
by itself, so each stands in the transcript and is read with whatever the conversation hears next.
Two ask at once, since no end may ever come of a run that waits for a computer: the one that says
why none takes it (`accepted.waits`), and the one that it lost its computer and waits for another
(`requeued`).

A run whose end alone matters needs no file: `network_call` sends compute its op `Run` with an empty `deliver`. That goes as
harness's own call for the agent, as a workspace call answered whole does, and its answer is how the run ended.

# Inside harness

## What an agent's call reaches

Agent Sets and Publishes sent to the programs role, directly or as the validators' Vote{Role{programs, op}}, alone or as a part of a Together, or VoteSince of the same motion, are checked before forwarding the write.
The program in the `forge` role is asked by that trait (`lineage`, `src/deploy.rs`) and must establish that the live commit is an ancestor of the candidate commit (equality is allowed). The commits alone say so, whatever repository each code names, since every repository reads the same objects: a copy of a repository, under a name of its own, continues it.
network_call's `rollback` marks an explicit rollback: then a candidate built from an ancestor of the live commit passes too, while divergent or unprovable candidates are still refused; booked runs carry no rollback.
A candidate with no stamp, live provenance that can't be read, or a candidate commit that program doesn't hold where it holds the live one refuses the replacement, and the refusal says what to do first. Where it doesn't hold the live commit (a network founded with another network's builds) or nothing fills the role, nobody there can read the lineage, so whoever may Set the name decides alone. A first Set has no live lineage to preserve, reusing the live code is unchanged, and unstamped live code (`Unstamped` in Sources) takes a stamped candidate, whose commit every later Set then descends from.
This applies to ScheduleOver, ScheduleAfter, ScheduleOverIn, ScheduleTold and each change of ScheduleTogether through network_call and schedule_run, including a fresh check when a booked call executes.
The programs expected-code check still owns scheduling races; this guard changes neither the programs role nor valset, and a vote cast outside harness is checked by the node's `ducktape vote`.

Three views ride harness, and it ships the one its `Cargo.toml` names (`[package.metadata.ducktape] view`); how another is packed from the same commit is in `crates/app/harness/view/README.md`.

An agent's op reaches its target carried (`carry_raw_as`): the target sees the agent as its sender and no program as its origin, so it judges the op as the agent's own and lends it none of harness's program identity (watchers, scheduled entries, tickets, registrations, namespaces). A request for a whole answer, such as an egress request or a workspace call, goes as harness's own call for the agent, since harness hands the answer back as the call's result. `let_go::named` alone decides which, for a tool call, a tool file's step, a command's op and a booked run alike. So no op an agent writes streams back to harness: one that asks for events is refused by the program it goes to, which sees no program to hand them to. What goes in that name harness only sends on (the `pending` trait's `SentOn`), so the program it goes to leaves out whatever else the op would have it send or ask of harness beside the answer. One op alone says something of harness's: a tool call to the program in the role `workspace`, which puts harness's way to act as the agent in place of any the op names (the `workspace` trait's `Acting`) and takes it as harness's own words (`Named`). A program built before `SentOn` refuses such an op, so an update of harness goes in after the newer code of those that answer one so (`Program::LANDS_AFTER`).

No call has a deadline: its machine may be slow or asleep, and only the one who asked knows whether it still matters. So harness asks each under a name of its own, made from the tool call, the command under it or the booked run that sent it, and keeps who holds it (`call-asked-of/`, `run-asked-of/`). `LetGo { of }` (whoever may close the conversation: the agent, its manager, the owners group or whom the policy it was claimed under admits) ends the wait: the program that holds the ask withdraws it by that name, which refuses the waiting call, and workspace's machine stops the command it still runs. A stream is let go by its watch, with what its command sent, and a compute run with it. Each is asked of the program it went to by the `pending` trait, so harness knows none of their ops. A call that waits for anything else, such as `Revise`, is failed at once with a note that what it sent may still run, and a later step of it is not sent.

`network_account` and `network_accounts` say `you` where the account is the agent's own: one asked what Bo
did had looked up itself, and told of itself as of him. They say the status an account shows, as the app does
beside its name.

Where a search begins with nothing (a tool file's `elsewhere`, and a `network_query` as below), `elsewhere`
beside the answer is a call of `network_search` with the same words, ready to send (`say_elsewhere`): an
agent that found no page among the files took the page for unwritten, and one asked to give "the rooms for the
guests" to someone else, which was a task, found no such channel and stopped there. It was once a list of the
other programs' own searches, and models passed over it.
`network_query` says of any program's reply that is a page, by its declared type
(`store::PageResponse`, `store::PageRows`), what it leaves open (`src/tools/page.rs`). One with a
`next` is not all: `rest` beside it is the query just asked, its page from that `next`, ready to send,
since small models took a first page for the whole and asked for the next with the same query. A query
named for searching, or `links_found`, whose last page holds nothing has `note` say that the words may be others, and
`elsewhere` beside it as above: one asked about a change to code searched the tasks alone, and asked the
person for its number. A page
type of a program's own is not known so, and its owner fills the page or says it.

`network_search` (`src/tools/search.rs`) looks for several short texts in all of that at once, since a
model that has to choose where to look chooses one place, finds nothing there and says there is none. It finds
words alone, and its description says so: models that read the rooms through before there was a search stopped at
what it found, and missed what had been decided there in other words. It is
the first tool a model reads, and it names no program: what a program finds by a text is its own to answer,
with `links_found`, and `links_inside` for what it keeps no index of the words of (the sdk's
`store::found`), and which programs take those queries is read off their code as the list of programs is
built (`network_list::FINDERS`). Each is asked outside the block, one read a program, of harness itself
(`Searched { thread, call, program, part }`), which asks the program as the agent whose call it is and
answers its finds as JSON: a query's fuel is its asker's too, so one read of them all would be lost whole to
the one text that costs most. A read of all texts that runs out of fuel is asked again a text at a time,
which one page of `links_found` always fits, and any other that fails is told as unanswered beside what the
others found. A link that more of the texts found stands first, one by its name before one by its words, at
most eight a program and 24 in all, every program's best before any program's next, and what a link says is cut
short: the answer is sent again with every model call after it. The texts there is more for are named with how
to ask for it. A page with no link on it
that still has a `next` is a program that has not looked to its end, never one that has none: such a text is
`unfinished`, told with the query that goes on there, and not among those nothing was found by. What was not read
through, not answered or not looked for is said too, since nothing found is what a model tells the person as
there being none.

## The system prompt, and the tools programs bring

What a model call opens with, its system prompt and its tools, is made only when something it is made
of has moved (`src/prepared.rs`). harness keeps the parts of the request it made beside how each
source stood then (`prepared-opening/`), and at every call asks how they stand now: the settings file, each
file it opens with and each folder of tool files by the id of what it holds, the programs that run by
their code, and by value the agent, the conversation's title and places, the network's id and what is
asked of the model. The same answers mean the same words, and one that differs has all of it made
again there and then. Asking is what makes a stale prompt impossible: nothing here waits to be told of
a change, so no notice can be missed. The making is handed those sources and nothing else, so what a
later prompt is to say goes in `Sources` first. Three sources have a row of their own instead, since a field
more in `prepared-opening/` is a row that the harness before can't read, so it could not be put back: what the
provider's models read beside images, which `image_view` is offered with (`prepared-reads/`), how the
network's context stands (`prepared-context/`), and the agents the agent manages (`prepared-managed/`). What was made while one of those files
was not read as it now is, by a storage that did not answer or a copy of another version, is sent and
not kept, and neither is what was made while a change of the system prompt or of the tools still waits for an input to be told
beside.

Each answer says what it was asked with (`src/asked_with.rs`): `AskedWith { thread, seq, offset }`
answers the text the request opened with, a stretch at a time. harness keeps the parts by the newest
frame of the conversation when it was first asked with them (`asked-with/`), a row only where they
differ from the ones before, for as long as the frames stand, open or closed. A long run of words is a
part of its own, so the list of programs and the tools, which are most of a request's opening, are one
blob for every conversation told the same. What moved since the last summary is told as a frame, so
the frames ahead of an answer say the rest of what its agent knew.

A conversation's own words come last in the system prompt, in one block (`src/prepared.rs`):
its title, where it is held and how to answer there, or just where it is held for a light agent. An encrypted talk says there with whom it is.
Two conversations of one agent with the same settings, tools and network can then share a cached
prefix through the last block before that one, which is the network's context: a conversation that
begins, or goes on after a summary, reads all of it from the provider's cache and stores its own words
alone. The topic itself stays out.

Except for a light agent the system prompt carries the network's program list after the
resource manual: each program the programs role runs, what its code's `ducktape.tools`
section says it is for (`tool_about`), and the names of its ops and queries from its
schema, or why its declaration does not read. The text is kept with the roster (each
program and its code) it was built from and built again when that roster differs, so
a Set changes it with no hand edit (a conversation already open is told the changed
lines, as its system prompt is kept until its next summary), and a Set that changes no
declaration leaves the prompt, and its cache, as it was.

What several programs say word for word, as one code that runs under many names does
(`model-adapter-hosted`), stands once, after all their names.

Each program's line is read in a run of its own and kept (`network-line/`) by the program's code and
harness's, so a Set has one line read again. The first question after it books those runs, a page of
them where many moved, and asks once they ran (`Step::List`, `### What one run does`): what a question
costs does not grow with how many programs run, and a program too much to read has a line that says so
instead of leaving every agent silent. Harness asks the programs role for the interface it kept when
the code landed: the schema, tools, tool files and operation endings. It keeps the answer by program
and code (`code-section/`) and reads only names out of the tools (`schema::named_in`). Only a request
for a different version or a programs role without `Carries` needs a walk of the code.

A program brings its own agent tools with its code (`Program::TOOL_FILES`, its
`ducktape.tool-files` section): harness offers them to every agent while that program runs, so
nobody writes them into files on a new network. The `files_*` tools are files' that way, the `chat_*`
ones chat's, the `forge_*` ones forge's and `network_activity` activity's: each sends its program's `Tool`
query and op, its program's README says what it answers, and changing one never touches harness.
harness's own (`src/tools/`) are the ones no program could bring: those of the conversation itself (its
transcript, its booked runs, `gather`, `open_work`, and `post`, the agent's own voice), those that ask any
program by the shapes its code carries (`network_*`), the accounts of the identity role, and what a model
draws and sees.

A question to a model keeps all the tools programs bring, read and checked, until what runs changes.
Whatever names a tool before the next question, as every step of an agent from outside does on a network
that asks no model, asks the programs role once for the tool files of all that run and checks that one tool
(`brought::text`). So a program that runs beside costs it a row, never its code or its tools.

### A light agent's

Where the settings say `light` (`src/light.rs`), the manual is a few lines (`light::manual`), there is
no program list, and the tools are those the file names, picked from what the agent would be offered
(`Loaded::only`). What the short manual leaves out is help with ops and tools the agent does not have:
what it may do is judged by the programs, as for any account. An agent with any tool is told to do
nothing here for an account of another network. Even one with no tools can repeat private details in
a reply, so both manuals carry the same words about who can read them (`agents::WHO_CAN_READ`).

harness keeps what the conversation was asked with, until it is asked again (`light-ask/`): the
newest frame then, the tools, and the messages the text answers. A call of any other tool is refused
before it is placed, naming the ones it has, since a small model makes tool names up and harness runs
a name it knows for whoever may send it.

In an encrypted conversation (below) it is as light: a few lines of its own (`talks::light_manual`), the
tools the file names, and `keep_notes`. What waits elsewhere it answers by `post`, where the file names it.

## Posting

`post` writes at a conversations address, `at` (a resource and the parts inside it; a room
is `{"resource": {"program": "ducktape-industries/chat", "kind": "room", "id": "<channel id>"}}` where chat fills the
`rooms` role), and every
heard input names the `at` to answer it with, as its `post=` key. Harness keys every
place through its own `Place`: the timeline of a room of the `rooms` role by its id, any other place by `/`
and its conversations root key; a `/` place that names no conversations place is refused.
Every place is keyed under the name its program had when harness first kept a row of it, not the
name the program runs under now, save the program at the `rooms` role, whichever that is: it is always spelled
`rooms::ROWS` in rows, so an agent's conversations stay bound to their rooms when another program that keeps the
same rooms takes the role, and a program that runs under that very name beside it is spelled `rooms::BESIDE`.
`place_names` turns each address that comes in, by whatever trait or tool, into that name, and back
into the name of now as it goes out, so a binding or an owed answer
made before a program's rename still matches what is heard after it. A change to how
`place_names` spells a key moves the rows kept under the old spelling in the same change, as the walk
`place keys` (`src/upgrade.rs`) moves each part's last answerer, the places agents answer and the
answers agents owe from the kept name of the rooms' program to that one spelling. Harness tells one program from another by identity through the programs role's
renames (`same_program`), never by how its name is spelled.

`post` says whether the turn ends with it (`ends_turn`), since a word that it is on it and all there
is to say look the same from outside. `thread_topic` says so too, and `network_call` may: a turn may
end on one of them with nothing left to do, or a model may set its topic first and work on, so only
its own word tells the two apart. Where several calls of a turn say so, a `gather`'s among them, the
last one decides (`src/tools/turn_end.rs`). An op a turn ends with asks the model again only where
it is refused or answers more than that it applied. Where a post ends the turn, nothing comes back
and the answer costs no further model call; where it doesn't, the model is asked again, and the
answer it is asked with says that whoever waits sees only another post (`POSTED_AND_GOES_ON`), since
a model that has said it is on it tends to write what it found as plain text. An agent whose own
words are posted for it (`light`, whole turns) is not told so. A post that says neither goes on too,
so that a model which forgets it is not silent. Harness takes the model's word: it looks for nothing
left undone and asks nothing back. An agent whose turns are whole is not asked for it, since its own
loop says when a turn is over. In a gist, a post of before it was said reads as one that ended its
turn, as each did.

`post` accepts optional `citations`: entries with `reference` and optional
`source { title, url }`, paired with `[^reference]` in `text`. The tool carries supplied
source data into chat citation blocks on the first post and subsequent streamed edits.
A native provider citation marker without recorded source metadata stays unavailable;
the reader does not infer a URL from its provider reference ID.

`post` accepts optional `attachments`: entries with a files `path`, an optional `snapshot`
(the newest if omitted) and a `content_type`. Harness reads each file's size at that snapshot as
the agent and places it under the text as a conversations attachment named by its last path
segment; a path that holds no file refuses the post.

`post` refuses a message whose `json-render` block does not read. A fenced block whose language is
`json-render` (`json_render_spec::is_fence`) holds a screen as json-render JSON, which every view that
draws fenced blocks (`crates/lib/screens/fence-view`) draws in its place, as it draws a `mermaid` block's
diagram. Harness reads each such block with `json_render_spec::check`, the reading and the catalog
the view draws by, and a block that does not read whole, or names what the catalog
lacks, refuses the post, naming each issue. A block that asks (`queries`) is judged by the schema of
each program it asks (`json_render_spec::misfit`), with the agent as its reader, and a question that
program would not take, or whose answer has no such part, refuses the post too. Nothing is asked to
judge it: a reader may read what the agent may not. The description of `text` names the catalog's
components from `CATALOG` and gives in full the props of those that take more than json-render's own
(`json_render_spec::EXTENDED`), and says how a screen asks, so an agent learns what a screen may hold
where it writes one. It names the block `json-render` (`json_render_spec::FENCE`) alone.

`PostDetails { messages, page }` reads public diagnostics for the requested chat message IDs,
a bounded page at a time; anyone may query it. Unknown IDs are omitted. A message sent by a
call, a booking or a command on a computer, a notice too, records its originating conversation and
call. Once that call's model turn is
recorded, its actual reply model, usage, measured context and learned model window remain
attached to that call, even after later turns, model changes or conversation closure.
A post made while its model is still streaming initially has no turn facts. The query
returns no prompt, transcript, tool arguments or results, and does not guess origins for
posts made before these facts were recorded. Each post also names the place its conversation
is bound to (none for an unbound one, such as its agent's inbox), whether that conversation is
its agent's current one (as `Agent` answers it), and its topic: read as they stand, not as
they were at the post. A view says that place to a person by a room's title or by
conversations' `view::called`; `Place::words` is the sentence an agent reads in a prompt or a
refusal, and no view draws it or a place's key.

`PostDetails { messages, page }` returns those same facts with the thinking effort sent
in the answering request. Harness keeps that setting with the ask, then records it with
the first turn for each call. `off` is explicit. No setting is reported for an unset
request, a turn still streaming or an older turn without a record. This is not a measure
of reasoning tokens and is never inferred from the agent's current configuration.

## What an agent does in a place, as readers see it

Every view reads what this section and "Who works now" tell by the `agents` trait (`crates/traits/agents`,
`src/by_trait.rs`), as it would of whichever program ran a network's agents: who may be asked, who is at work and
at what, what they are writing, and what a post came from. harness's own screens ask it by its contract, beside
what only it keeps, such as a conversation's frames and what the turns cost.

For an open conversation not at work, the trait's `Work.waits_on` names the newest work still
under way (its address only where visible), else the model it will ask again, the agent whose reply
it will hear, or a run that will wake it. The latter two use the same handoffs and outstanding
bookings as `Wakes`, including bookings inherited from a closed conversation. A timed wait gives
`Work.booked_for` in milliseconds so the reader can show it by their own clock. `waits_on` keeps
its UTC words for readers without that field. A block number has no time. Neither gives the action
or note. A time comes before a height, earliest
first within each: there is no translation between a block and a clock. An outside agent reports
whether it is working itself. The thing the conversation works on names its own waits separately.

Each binding of a conversation to a chat channel (`OpenThread`, `Bind`, and a `Renew` heir) adds a
`by-channel/` row, which stays after the conversation closes.
`ThreadPlaces { conversations, page }` names, for each conversation, its agent and the channel
it was opened bound to, or none for one opened unbound (an agent's canonical inbox).
`OpenedAt { conversations, page }` answers the same rows with no height. None of it changes once a
conversation is opened, so a view lets this one stand and is sent nothing as the conversations go on;
`ThreadPlaces` says its block, and so comes whole again at every turn one of them takes.
`BoundHere { at, page }` answers the open conversations bound to one place, a chat room or any
resource's conversation (a task's, say), and how each stands: its agent, what it is asking, the
block it opened at, its last activity's time, the model it keeps and what it waits for (`WaitFor::Work`): the
newest work of its calls that goes on after its first answer, else its model where that is asked again
later. Whether it is at work is the rule `AtWork` answers by (`sessions::is_at_work`), so a reader of one place
and a reader of everyone say the same of it: `asking` is `Idle` only where it is not, and `Running` where its model is
asked nothing while its calls run or a command of a turn that is over still streams.
It reads `open-at/`, which a binding adds to beside `by-channel/` and a close takes out of (by
`open-room/`, the places each open conversation is listed at), so its first page holds open
conversations however many closed before. A reader lists every session working or resting
at a place from it, and asks `Marks` for the live line of the ones at work.
`SessionRows { of, page }` answers the same conversations as a list draws them, each `Sessions` row with
whether the conversation is bound to a place and its `FinalError`, if any: `Listed { agent, status }` pages
as `Sessions` does, `Named { conversations }` answers the ones named by number, of any agent. A reader that
keeps a list drawn asks for each conversation it draws by itself, so a turn sends that conversation's row
and no other. Which ones those are it hears from answers a turn does not move:
`SessionNumbers { agent, status, page }`, the numbers `Sessions` would page, which for `live`, `closed` and
`all` moves only when one opens or closes, and `Conversing { agent }`, how many are open, which of them ask,
the newest and when one last moved. `ConversationsOpened { agent }` counts every one an agent opened, kept in
`opened-by-agent/` from the first it opens under this code and read off `by-agent/` until then. A reader that
draws a line for each agent asks `AgentNow { agent }` instead: `Conversing` but for its count, with the rows
and topics of the conversations it names, and `UnderWayOf`, in one answer.
`StandingOf { conversations, page }` answers the same rows for the open conversations named by number,
wherever they are bound, for a reader that holds them by their `<agent>/~<conversation>` links.
`StandingAt { links, page }` answers them for many places at once, each row beside the duck:// link
that names its place (a task, a page, a change, or a part of one, as its program's `resource` describes it),
for a reader that draws links; a link to a chat room or a message answers none.
`LinksOf { conversations, page }` reads it the other way: the link of the thing each conversation named
was opened at, or at a part of, by the path that thing's program gives it (its `resource`'s `describe`), for a reader that holds conversations and asks their things' programs how those stand.
It has no height, as `OpenedAt` has none: a turn does not change what a conversation was opened at.

The agent conversation view shows recorded frames in append order, one row per frame,
as plain log entries with User, Assistant or System sender labels, without chat avatars. Calls, receipts, arrivals, refusals and
results stay where recorded; later call state never rewrites an earlier row. Each row
keeps its frame, block and timestamp facts (long press on touch). Streaming output is
separate and marked not recorded yet. Tool calls and results remain separate rows. Selecting one opens only its payload in a
phone sheet or desktop side pane, with readable JSON fields and exact raw text/copy.
Phone status details expand on request; state and failure badges stay visible.
Agent and conversation screens read independent metadata concurrently; dependent
queries retain their ordering, and transcript history follows the visible range.

Agent posts and edits go to chat as written: harness never refuses one over how
it cites a message or how long a code block it holds.
The post description and the agent manual say how to link a message,
`duck://<network-label>-<salt>/@ducktape-industries/chat/<channel-id>/<seq>`; how code is linked, forge says of
itself.
The manual names the network's id itself at each model call: the network's name (the
kernel's `chain_id`) salted with the first four bytes of the genesis digest the `crosspond`
role answers as `home` (ducklink `ChainId::of`), and mints that link on it from the name of the program at the `rooms` role. When that id does not read, the manual says so and that a link
without its salt opens nothing; no network's prompts need to name it.

## What is stored

Transcript frames, held inputs and pending tool outcomes keep their complete serialized
payloads (`src/payloads.rs`): one over 1 KiB in a blob harness holds, whose id is its row, so
ordinary commitment maintenance never copies a long text, and a smaller one in its row, which
costs no more than what a hold writes: its row and three of the kernel's. A conversation's newest 32 to 63 frames are kept so,
each by itself. Every 32 frames the 32 before those are gathered into runs (`src/transcript.rs`):
a run is one blob of whole frames, 64 KiB of them or one longer frame, under one row, since most
frames are a few hundred bytes and a chain holds millions. A frame written again after it was
gathered is kept by itself and read in place of the run's. A frame longer than a run becomes one as it stands,
its blob held on the run's line and never read. Any length of a frame may stand there, since an op's answer is
kept whole, so nothing reads frames by their number alone. A reader goes through them one at a time
(`Transcript::walk`), with one run or one longer frame open, and keeps of each what it needs; what answers
or walks many takes a page (`Walk::page`), which ends at its limit or with the frame that brings it to
8 MiB. So a run holds as much of a long conversation as of a short one, and `src/tests/holding.rs` fails where
one holds more than the least memory a network may give a run. One frame may still be longer than that,
kept before its network gave runs a limit. Whoever asks for it gets it whole, or is refused where no run may hold
it. A walk that notes something of every old frame would stand there for good, so it takes an answer longer
than a page with an empty text and leaves the text unread (`Walk::noting`): the call, its tool and whether it
failed are noted, the links in the text are not. A page reads the runs and blobs of the frames
it answers and no other. A frame that records what a read tool
answered names the answer's blob, and holds it on a line of its own (`frame-read/<thread>/<seq>`)
from the moment it is written, a fork's copy on its own; the call's line holds the answer only until
then. Transcript holds are independent of model-request holds, so closing or compacting a
conversation does not release its history, nor what its answers were asked with (`asked-with/`, above). Frames, FramesFrom, thread_search, thread_read and model replay resolve the same complete
contents. Missing payload blobs are reported as corrupt state, never treated as empty text.

An upgrade moves inline payload rows over 1 KiB to held blobs a bounded page a run (the walk
`transcripts in blobs`). Readers remain available meanwhile: each blob is held before its inline row
is removed. New writes never need it.

Light inputs are retired: an input either wakes the agent or is not delivered. `Body::Light` is
`#[deprecated]`: harness writes no light frame, and one a network stored before still reads as it
was written.

A conversation is kept apart by what moves it (`src/threads.rs`), since a standing question is answered
again each time a row it read changes, whether its answer moves or not:

- `conversation-lasting/<n>` holds what stands from its opening to its close: whose it is, its place, its title
  and whether it is closed. What a screen keeps current of many conversations (`AtWork`, `WorkOf`, `LinksOf`,
  `ThreadPlaces`) reads no other row of one, so no step asks it again (`src/tests/standing.rs`).
- `conversation-now/<n>` holds the rest of its `ThreadRow` and every small thing a step of it writes beside that,
  such as the model call it waits for, the tool calls it has open, the streams it hears, its lane, tally and
  clocks. A step so writes one row where each of those was once a row of its own.
- `conversation-turn/<n>` holds what its turn does now, and moves as the turn calls a tool (`TurnsNow`).

Code reads and writes each part of the second row alone (`Part`), since a run may hold a copy of one while it
writes another. A run reads that row many times over and decodes it only where its bytes are not the ones it read
last, so a write undone, or another's while the run waited, is seen. A network that ran harness before has its
conversations in the tables they were kept in (`src/apart.rs`): such a conversation reads the same, moves into
its rows at its first write, and an upgrade's walk (`conversations apart by what moves them`) moves the rest.

## An agent and its model

Agents run by consensus, with nothing outside it driving. An agent is a program account of
the `Agent` category whose script calls harness (identity's `SetAccount`, `script`); the script's
`config` is the path of its configuration file in `files`: Markdown whose TOML front
matter, between `+++` lines, holds the agent's settings: every key, its values and its default
are under "The settings file" below, and `Settings { agent }` answers what a file sets. Its
body is the system prompt (`harness::Config`). The optional `opens_with = [paths]` list (also
in `Pin`) names files whose trimmed text
opens each model call's system prompt, one block per file in list order, read at the same files
snapshot as the agent's configuration: the one files is at as the call is made, which the turn names, since
the settings file may have stood since an older one that holds an opening file as it was then. Missing or empty files add nothing; another read error
adds one `- <path> left out: <why>` block without stopping the call. With no list, no opening
file is read. Front-matter and body edits preserve the list, and it stays live when a
conversation keeps its model. A model call then sends each paragraph of the system prompt as its
own system block, in order,
then harness's own block, the ducktape resource manual: the agent's account and its
manager, the agents it manages that act for it with their numbers, as identity answers them at the call, that a
message's `from=` is whom its "me" means, that what a message asks is done by calls
and not by a post that promises it, how to tell somebody who hands it a list of people's details who can
read it and then do the work with the names it needs, but not where people read the answer who can't read
the list, the agent's own settings file, how a rule is
written, how writes, tool calls and chat replies work, and that nothing wakes it later but what it set up. Harness reads the file at the head at each model call. No block reads what a file holds (files' README), so
harness goes by its own copy (`copies.rs`), of this file and of every other it runs an agent by (the
files that open the prompt, the network's context, a room's rules, tool files): the turn waits while
a file as it is now is read outside the block, once until it changes again, and one that does not
read is told with the reason. A run that waited for a file may find its work another's by then, so a
tool call runs only while it is still the call that run was booked for, and a run that records a
reply an update cut off after it streamed whole claims it before it waits. An update cuts a waiting
run off as it does any other, and the new code goes on with it: a conversation's wait is noted
(`looking/`), which wakes it. What an agent is to hear and nobody tells it twice (a change, a post,
work it was given or that is over, that it has room for more) is taken down (`unheard/`,
`src/unheard.rs`), and whoever brings it waits for no more than that: harness hears it in a run of its
own (`HearKept`, from harness alone), a post as it stands by then. A post in a room opened since, which an
agent's `listen` names, has such a run ahead of the one that passes it on: it has that agent listen there
and waits until this has landed, so that who hears the post is asked after it (`listening::settle`). Were the turn to run in the delivery
itself, an update in the middle of it would have subscriptions list as refused what the agent did hear.
Where harness has no copy yet of a file that hearing reads, `HearOnceRead` takes it first, and what an
update cuts off there the new code hears. A refusal after a wait undoes only what came after it, so a
run that waits with such a row kept refuses nothing.
Each turn harness records names the files snapshot it read. A conversation keeps the system blocks
(opening files, prompt, manual, program list, tool-file notes, conversation) and the tools its first
call after each summary sent, so its cached context stays valid. When the blocks read
differently at a later call, harness adds a post from the network naming the lines changed since the
last such post, of a long line only what changed with a little around it (`src/kept_system.rs`); when the tools do, it adds the ones defined anew or differently
and the names of the ones withdrawn since it last told (`src/kept_tools.rs`), beside an input alone,
since a model takes a change after one: a turn that goes on from a server tool's use carries none, and
the next input does. The call after the next summary sends both as they read then, and a tool change told
before it goes no more. How a model is told is its provider's adapter's to say: in place where it takes that, else as
one changed list. Where the settings name `tools`, those are all it is offered. The model settings a conversation
opened with stand as described under `single_conversation` and `sizes` above. `ForkThread` takes the current
settings, since the fork is a new conversation. A new version of harness forgets model windows a
service reported none for, so each is asked once more. `Query::ThreadCard { thread
}` answers `Card` as that conversation runs it, and `Query::ConversationModels { agent,
page }` what each of an agent's conversations keeps with its model's window.

## Changing the model of an open conversation

`Op::ChangeModel { thread, expected, destination, compact }` requests a model change on
that same conversation. Who may is as for `Close`; anyone else is refused and nothing is said in
the conversation. `expected` must match its kept settings, and a refusal names the model it keeps
now; asking for the settings it keeps already changes nothing. While one change is under way, asking
for the same one again changes nothing, and another is refused naming who asked for the first;
`destination` names the provider/model and output/thinking/compaction settings, with
no service pin; a provider this network has no account of is refused. An active model request finishes under its original identity first.
An unfinished provider-hosted continuation must be resolved before requesting a switch.
If an active source request pauses after acceptance, its continuation finishes on the
source model before preparation proceeds.
Ordinary tools keep running once, with their original IDs and results returning here;
existing sync/async continuation semantics still apply. Room binding, authority,
transcript, work under way and scheduled work do not move or reset.

`Query::ModelChange { thread }` reads the latest request, its requester and block, and
pending/prepared/applied/failed outcome. Preparation resolves the destination window.
When `compact` is true or the known working context exceeds that window, the source
model compacts a settled prefix before the destination is asked. A real destination
overflow also returns to source compaction. Source token usage is not claimed as a
destination measurement. If no settled prefix can be compacted, preparation fails
explicitly rather than dropping inputs. Original frames remain searchable/readable.
harness sends each turn as it was said, with the lane that wrote it, and the node that answers
fits it to its account by the lane rule (`crates/traits/model-adapter`): incompatible reasoning is not transferred, and
foreign hosted-tool/citation blocks become readable text.

The kept settings change only after the actual destination model answers. The applied
status names that turn's frame; its model and Answerers identify the real answer, not
just requested configuration. The conversation is told of the change by each provider's word (`openai/gpt-5.2`), whichever
way its settings name it. A failure keeps the old pin and recorded history and exposes its reason, and the
conversation goes on asking on its kept settings at once, with a fresh retry allowance;
a destination found unready at its
turn (no ready account of its provider) fails there and that turn asks the
kept model. A new explicit request tries the change again. Requesting a change releases the previous model's retry failure
allowance without replaying tool calls. It does not change other conversations or
agent defaults. Switching back is another model change, not rollback of external work.

Where both providers do whole turns, the agent keeps the talk itself. `ChangeModel` takes effect at once;
`compact` is refused, since harness has nothing of it to summarize. Without a choice by hand, `kept::next` reads
the settings for the size of the work now, or the file's own where none is given, both for queries and when the
next turn begins. An outstanding call still belongs to the provider that took it. To switch between a provider
that keeps the talk and one that takes replies, start a new conversation.

## The model for the kind of work

An agent whose settings file has `sizes` works on each thing with the model the file names for the kind of work left in
it: `large` while its design is open, `middle` when it has to be built, `small` when it has to be landed. The size is
the fact of the program the work is at: harness asks it by the contract `store::sizes` (`LinkSizes`), of the link
of the place the conversation was opened for, and knows no such program by name. A place whose program has no such query, or says none,
leaves the conversation on the file's own keys, and so do a room, a thread and a place added to a conversation later
(`src/sizes.rs`).

- **As it opens** the conversation keeps the settings for the size said there (`MODEL_KEPT`), and the size in `sized/`.
- **Whenever it has something to answer** the size is asked again first. Where it is another than the one kept, harness starts the
  change itself, as `ChangeModel` would and with the agent as its requester: the next answer is asked of the other model
  with the whole history, and what the conversation keeps changes once that one answered. A conversation at least as long as
  the other's `compact_at` is summarized first, by the model it has. A size said while the conversation rests starts nothing:
  no model is asked for that alone, and a summary made in the meantime is the model's that it has.
- **What is in the way puts it off.** The size is kept only once the change began or none was needed. Under another
  change, or in a provider-hosted continuation, it is looked at again before the next answer. One that cannot begin leaves
  `ModelChange` a failure with why, the conversation goes on as it was, and it begins by itself once it can: where nobody here
  has an account of that provider, where its accounts would have the request wait, since no conversation is taken off a model that
  answers to wait for another, and where that provider keeps a conversation itself and this one is harness's, or the other
  way round. One that began and got no answer has failed like any other, and is not tried again until the size is said otherwise or
  somebody sends `ChangeModel`.
- **A model somebody chose stays.** `ChangeModel` marks its conversation (`model-by-hand/`), also where it chose the
  model that was there, and no size moves it from then on, since anybody may say what kind a task is and not anybody may
  choose its model. One chosen before this code ran is marked as it lands (`chosen_before_page`), so none is moved
  off a choice that stood. `FollowSize`, sent by whoever may choose it, leaves it to the size again.

So whoever may write a task moves its conversation between the models the agent's manager wrote in the file, and to no
other. A provider that keeps conversations itself may stand in a table: conversations open on it, and none that
is open goes there.

## Lists of an agent's conversations

`Query::Sessions { agent, status, page }` answers an agent's conversations of one status
(`live`, the default: running, stuck or idle; `running`, asking with no input held;
`stuck`, asking with input held; `idle`, open and not asking; `closed`; `all`), newest
first, each with its topic, tally, kept model and that model's window, 20 a page unless
the page names a limit. Every page holds only conversations of that status: harness
keeps the open ones apart (`open-by-agent/`, written as one opens, dropped as it closes), so a
page of open ones never reads the closed history. harness-view draws an agent's conversations from
`SessionRows`, which pages the same rows. What a reader asks of all an agent's conversations
at once is kept as one moves and never counted from their rows (`sessions.rs`, `threads.rs`):
how many it has (`opened-by-agent/`) and has open (`open-count/`), which ask the model, have a call open
or hear a stream (`asking-by-agent/`) and when any last moved (`moved-by-agent/`).

## After an upgrade

New harness code notes the block it lands in (`code-since`, as the programs program hands it its older
rows) and from the next one on wakes each conversation whose turn, tool call or stream the code before it left
under way (`cut_off.rs`), so an agent that stood still comes back though nobody writes to any. It goes
through the conversations that ask their model, have
a call open or hear a stream (`asking-by-agent/`), those being shown a picture or waiting for a voice
(`hearing/`), and those the tables before the rows still name, a page of twenty a block
(`Op::PickUp`, harness's own scheduled run; `picking-up` says how far it is), so however many are under way no run grows with them.
The last run hears what the code before left unheard (`unheard/`, above).
A page that is refused, at once or after a wait, is read again one conversation at a time, and one that cannot be woken even so
hears why as its final error and is passed. A network whose conversations are not all in
`asking-by-agent/` yet (`asking-kept`) has its open ones read instead of it, that once, and one from
before `every-thread-swept` has every conversation read, its open calls counted.
`Query::LastTurn { thread }` answers the block of a conversation's newest turn, its
model's own output (a heard post, a tool result, a notice or a summary never moves it),
or null for one with no turn since harness began keeping it, so a reader tells an owner's
progress from what the owner was sent.

## Providers and their models

A model call names a provider, never a service: what the agent's settings say (`provider` in the front matter), which is
the name of a program or a word that a program knows. Which program is asked is decided in one place
(`src/model_program.rs`), by the `harness-provider` trait (`crates/traits/harness-provider`). Where a program runs under
that name, it is asked `Through`: an adapter names the program that takes the turns of its agents, as
`ducktape-industries/model-adapter-anthropic` names `ducktape-industries/model`, and one that names none takes them
itself. Any other name is a word, such as `anthropic`, and the program that fills the `harness-provider` role is asked.
harness lists neither the words nor the programs, so whoever adds a program that answers the trait names it in an
agent's settings, and nothing has to be voted. One that doesn't speak the trait serves nobody (`Answering::Never`).
Where the turns go to model, any ready account of that provider may answer that is on a computer which takes the
agent's calls: its manager's, one opened to it, or one the network chose.

What the settings say is kept and sent as they say it, so the program asked knows which of its adapters is meant. What is
counted goes by the provider's *word* (`Provider`, asked of the program): the usage, the prices, the windows, the models
a provider lists and the account a conversation prefers. So `anthropic` and its adapter's name are one provider there,
and nothing begins anew where an agent's settings change from one to the other. Whoever writes the settings of a new
agent names the adapter: `Provider` says which it is (`adapter`), and Agents and the founding write that, or the word
where nobody says one. `Query::AccountsOf { provider }` answers
the word where accounts of model answer such an agent, and nothing where a program does its turns itself, so no reader
guesses it from the name. It says nothing of whether anybody answers: that is `Serving` ("An agent's card, and who may
ask it").

harness keeps the context window it learned from the vendor for each model a provider
serves. `ListModels { provider }` asks the provider for its own list of models as the harness
wire's `GET /models`, answered by an account of the pool (the node asks Anthropic's
`/v1/models`, the Codex catalog or OpenAI's `/models`), any account may, and what changed in the list
is written over the rows `Query::ProviderModels { provider, page }` reads (`provider-model/`). A
provider never says when it takes a new model, so whoever offers the choice (a create form as its
provider is picked, a founding) sends `ListModels` at that moment. The list only offers: a
configuration may name any model its provider takes. An agent that writes a settings file with a
model the list leaves out reads so in the write's answer, and one that sends such a `ChangeModel`, or
asks someone to sign it, is refused before it goes out, with the list; so is an identity `SetAccount` or `MakeAgent`
whose `script` names harness with a file that does not read as settings, or that names no provider (`foreseen`). The write's answer also
says what the file has `thinking` and `server_tools` at, since words in the prompt switch neither on, how an open
conversation takes a change of model, and what of the file does nothing as it
stands (`written.rs`): a file `opens_with` names that isn't there, a room in `listen` that isn't there or that the
agent chose otherwise about, and, since the prompt may hold a rule on any room, which rooms the agent hears
(conversations' `Listening`, asked as the file is written and kept nowhere) with the call that has it hear another. No provider's API says what a model costs, so
whoever reads it at the provider's page sets it: `SetPrice { provider, model, from, price, source }`,
any account, writes a row (`price/`) in millionths of a US dollar for a million tokens of each kind
that `Usage` counts, with where it was read, who set it and when; `price: null` takes the row off. A
row holds from the time it names, so a change of price is a row of its own and the hours before it
keep what they cost. `Query::Prices { page }` answers every row, and the contract's `ModelPrice::at`
picks the one an hour costs and `Price::of` what its tokens come to, so each reader counts alike. A
model no row names has no price known here, which a reader says rather than count it as nothing.
A configuration that names no provider
(`Configured::Unprovided`, its configuration kept so its setup can name one) or a provider no
ready account serves asks no model. The routes, pool switches, preferred services and
passed-over services harness kept before the one pool, and the retired budget's per-service paces
and per-account login facts, are let go by an upgrade, save a route, which is its owner's in
ownership: it stays, and nothing reads it.

## Pictures, and what earlier versions kept

What shows a file's picture is settled once: its line, its media type and the file's own chunks, which
harness holds for the conversation (`picture-shown/`) and every request names (model-wire's `Kept`), and the
model node that answers reads them and makes the base64 its provider takes. So a picture shown as its file
crosses no block and no request, and the network keeps the one copy files has. Whoever answered a call with a
picture had its bytes, so a plain JPEG (model-wire's `plain_jpeg`) comes with its sides and chunks, and one the
model looks at whole and its provider takes is settled from those as its request is written. Any other is read
once, by a member off the block path (`$reads` asking `Look`), whose answer is a block later or more and never
holds the file's bytes. `image_view` reads nothing itself: it answers what files says of the file (its path,
snapshot and size), and that one read says the rest beside it, or that the file is no picture. A copy is
made only of an image with more pixels than the model looks at, of one its provider refuses for its size,
of a png, gif or webp the copy is under half of, and of one a phone keeps on its side, which the copy shows
upright: that JPEG crosses a block once, in the read's answer, is a part of its own from then on, and is named
the same way. That read is one run, which a network's limits hold to little work (core's `Limits::default`), so
the file is read from its own chunks (`files_trait::bytes`), since each byte files handed on would be paid for again,
and picture-fit reads a JPEG at the size of its copy: a photograph of 12 or 48 megapixels fits one read with room to
spare, where decoding it whole would take several times what one may burn. A PNG tells each pixel by those before it,
so every one is worked out, and the file decides how many fit: the whole screen of a phone or of a Mac does, one of 5K
too (`crates/lib/agents/picture-fit/tests/main.rs` reads them within those limits), and a photograph of many megapixels kept
as a PNG may not. Where files let a chunk go since, nothing is kept: what was settled from its sides is read, and what
was read is read again for the next request.
A PDF, a film or a sound is no picture made for a model but the file itself. The same read tells it by its first bytes
(model-wire's `playing`) and never reads the rest, and its own chunks are what the request names. Which of them a
model is shown its provider says (`Provider::reads` of the `harness-provider` trait, read by `model_program::reads`);
one that says nothing is shown PDFs alone, as each provider of the model pool takes them. It is asked for the agent,
since acp's own name stands for whichever product a person approved, and acp never says nothing: where nobody knows
what a coding agent reads, it names no file (`adapters::reads` there). A provider says too how much the files of one
answer may have together, images among them, and a gather answers with those of all its calls. Whatever a request names
of what the conversation keeps is held to that word as it is by then (`pictures::hold_to_its_word`), with the call that
opened it and with the frames told later alike, so a change of provider hands nobody a file it can't read, nor more
than it takes. What goes past the most is words saying to open it in a call of its own, and of frames the newest are
shown. An agent whose provider says what it reads is told so in the description of `image_view`, also where that is
nothing, and gets words in place of any other file it opens. A film goes to a program that does whole turns with the
call that opened it and with nothing after: told with a later turn, it is its line alone.
Where that read trapped, as past the fuel one read may burn, the picture reads as words saying so and
no member does the work again. Any other refusal of the read is about the member, which failed itself,
or says that none read, and never about the picture: the request says it is not shown yet, and the
next one has it read again.
A voice in a message is told to the model as its words, whichever model answers (`voices.rs`), read from
the program seated at the `transcripts` role as the request is written, and said to be a machine's. A
turn whose request would show a voice still being written down waits for it (`hearing/`), so an agent
hears a voice once, with what it says. It waits no longer than until something newer asks: that is
answered at once, the voice told as still being written down, and once it is over the conversation is
told what it says (`WrittenDown`), which asks the agent again. One nobody speaks in, or that could not be
written down, is told as that. Where no computer of the network writes voices down (`Said::Off`) nothing
is waited for: the agent is told it cannot hear the voice, and to say so and ask for it in writing, or, where its
provider's models hear, to open the voice with `image_view`.
Any file a message attaches stands in the message's text as a file (`attached.rs`), wherever an agent hears
that message or reads it through the chat tools: its name, its path and snapshot as `files_read` and
`image_view` take them, its type and size. A picture or a voice an agent hears stands there too, beside what
it is shown and told of it, since a message handed on to another conversation goes with its text alone. A file
that files does not show at that snapshot (its path changed since, or it never came from a linked network) is
said to be one, with no snapshot to open.
The pictures harness kept before each named its source (a files path at a snapshot; one of a screen, which
earlier builds could keep, reads as words and is never shown) move to the rows that name it by
an upgrade, a bounded page a run. A picture shown before requests named blobs is the base64 a request
splices, which its sealed messages still hold: another walk moves its row (`picture-part/`) to the ones
read now, where it stays that part until its conversation is summarized. The notice queue harness kept before conversations owned the
answers each account owes (each mention, direct message or thread reply a conversation held until its
agent posted in its place) is let go by one too. Harness records each answer an agent owes itself,
and alone keeps it; `init` subscribes at the subscriptions role to every post of whoever fills the
`messaging` role, whichever program that is as a post is made (`subscriptions_trait::Place::Role`), so
where the role goes to another program harness hears that one from its next post on. An upgrade and
each `CarryOn` ask again.
The marker it left when it finished (`taken-over`, declared in `retired.rs`) stays
as it was written, read by nothing.

## The pool that answers a model call

A call for a provider that is a word, or whose program is one of model's adapters, goes to the program that fills the
`harness-provider` role, here `ducktape-industries/model`, as a `Request` that names the provider and no account. A
conversation's call is heard, followed and withdrawn at the program it was asked of, whatever its settings say by then,
and the next one goes where they say. harness asks as the
agent whose conversation it is, so a program can answer some agents and not others, and as itself for an account
that is no active agent of its own. model gives the call to the
provider's first ready account in model's order for it (each account added at its end,
moved by model's `Order`, which the owners group model's `Owners` answers alone sends, and sent to the
end by model once it cannot answer, or is in its last percent, and another takes over), so new conversations stay
on one account, and one that comes back takes none from the account in use. A provider keeps what it was sent for
the account that sent it, so a conversation goes on with the account that holds it: its call names that account
(`x-harness-account`, `routes::holder`) while the conversation is as that one answered it last (no summary since),
less time has passed since its last call than the provider remembers it for (`Provider::remembers`), and the account
has room (`Provider::takes`), and model gives it the call. model assigns the call to that account's node
in the same op. With none ready but a login a node is still matching, the call waits in model's queue
until that check ends; a call an account gives back goes on to the next account, never back to it. Every call speaks the harness wire (programs `docs/harness-wire.md`); the
node has the provider's adapter put it in the provider's words, so harness sends every model the
same request and folds the same events, whoever serves it. A frame or summary stored under a
retired wire still reads as the wire it carried.
An answer makes the account it names (`x-harness-account`) the conversation's preferred one. A
429 or a spent allowance drops the preference: where model holds another ready account for the
provider, the call is asked again at the next block and goes to it, never waiting while one has
room; else it waits for the reported reset, and an answer for its provider pulls a waiting
conversation in at the next block. Front matter names no service.

## An agent's card, and who may ask it

An agent's card (`Cards`) counts as `serving` the ready accounts of its provider that may answer it. 0
means no account can take a call of it now. While a node is still matching a login model held before, model keeps a request in its queue for that account; an account newly added and not yet taken holds none, and neither is a ready destination. `AgentCard { agent }` answers one agent's card alone (null
for an account that is no agent harness runs) and `Agents { page }` which accounts are agents, by
number alone. A reader that keeps a list of agents current stands `Setups { page }`, how every agent is set
up (`Card` without its current conversation, which is what the agent does), and for each agent `AgentNow`: a
setup reads and answers nothing that a turn writes, so one question holds them all, and a turn moves one small
answer, where a whole card would be sent at every turn. `Serving { of }` answers whether anyone would take a new turn
of an agent, or the next one of a conversation, by the answer harness goes by itself (`Answering`): why nobody does, in
the words of the program that would, how many may at once, and what people call the provider whose accounts answer it,
if accounts do. A program that does its agents' turns itself has none, so a screen that counts accounts says of such an
agent what is false: it goes by `held`, whatever takes the turns, and speaks of a missing account only where
`lacks_an_account` says so, by the program that keeps the accounts (`Standstill`). An agent and its conversations are
asked about apart, since they may differ either way: a coding agent goes on in a talk that it began before its person
approved a second one, and a conversation whose model was chosen by hand keeps that choice even after a change of
settings. It moves as accounts and approvals do and never with a turn, so it is no part of `AgentNow`.
The setup `Agent`, `Card`, `Setups`, `AgentCard` and `ThreadCard` answer names the snapshot its
configuration file has stood unchanged since (the files trait's `Stands`), the base a save of
it names, so a commit elsewhere in files moves none of them. Why a call found none it may use is model's `Standstill`,
of which conversations wait for one now (`WaitsOnProvider`), and is kept in its conversation's `FinalErrors`.
`Askable { account, page }` answers the agents an account may ask, number and name, in account
order a page at a time: each active agent whose script calls harness, that identity says
hears the account (`Refuses`, unanswered, the rule harness delivers by) and that the account doesn't block, since
nobody reads what an account they block answers. It is what a person chooses whom to
ask from (a quickchat's agent), so no reader guesses it from identity's accounts. It pages identity's `Find`, run by harness, so an account harness does not
run is never read; `Cards`, `Agents` and `Setups` page the same agents first, a stopped one too, and then
the accounts harness only keeps conversations for (`external-agent/`). `AskableNamed { account, starts, page }`
answers those of them a typed word begins, by identity's `Find`, named, and `AskableOf { account, agents }` those
among accounts its reader already holds: the agent it picked before, the ones it has a direct room with. A choice of whom to ask draws the first page
of `Askable` and, where that has a next page, a field that asks `AskableNamed` as the person types, so nobody
reads or draws every agent of a large network to choose one.

## Provider accounts and what is left of them

Any account may send `ducktape-industries/model` one `AddMany` with accounts sealed to one node model runs on.
In input order each is `Added`, `Kept` if the sender already owns that provider and name
(no change to its credential, node, usage or order), or `Rejected` with its reason. A rejection
only skips that entry if its `allow_failure` is true; otherwise the whole op is refused.
New names join their provider's order at the end. Only the adder can replace a login with `Add`.
Model checks a login on first readiness and reads provider windows on responses. It schedules an
account-specific measurement when use remains unmeasured or uncertain. Neither a viewer nor the
next call has to wait for that reading. `Status` gives the registration's label, measured periods,
source and observation times, later use and restrictions at query time. `Order` gives the order
model asks the accounts in. `Usage` still reports a single direct reading with its timestamp and the original counters.
Window shares are in millionths; resets are Unix milliseconds, zero for unknown. Missing readings
are not zero usage. A full account-wide period counts independently of call refusals. A model-specific
period that is only read does not block an entire account. A call its provider refuses with 429
goes to another account whenever a period the refusal reports is spent, and its account is passed
over until that period's reset (the account-wide one where there is one), since model routes by
account and not by model; a 429 that reports no spent period is delivered as the answer. Two
readings of one period that ran side by side are ordered by the provider's own reset and share,
and one that cannot be placed so is marked conflicting until a fresh reading replaces it. A completed use can clear a prior limit, not a newer limit
or one reported with that success. So does a direct reading begun after a refusal, once it shows room
in the window the provider refused by: the account can take calls again at once, whatever reset the
refusal named, behind the account that took over from it. A refusal no full account-wide period explains, or by a period the direct reading
does not return, stays until its reset or a completed use. Local metadata and a transport status alone are not use.

A turn carries nothing about the pool's accounts. Which account answers is model's alone, and
model hands a limited account's calls to the next ready one, so no single account's usage tells an
agent whether it can go on. People see how much is left in Agents under AI accounts; an agent that needs it queries model's
`Status` or `Availability`. harness asks the program that fills the `harness-provider` role by its trait alone:
`request`, and `answering`, whether a provider answers now, later or not at all.

`Availability { provider, usage: Known }` counts ready
unlimited accounts, counting a login only with a readable measurement. With none it reports the
earliest reset, an account still opening, a login needing a usage read, a failure or an empty pool.
For a fresh measurement on retry use `Refresh`. On `NeedsUsage { after }` send `AskUsage` once
and read with `After(after)`; while still needed, wait for model writes after the returned height.
`Ready` still counts the earliest limited destination when none is unlimited.
Harness keeps none of these facts.

## A model call that fails

Each run permits an initial attempt and three automatic retries. Consecutive failures consume
that allowance across account and service moves and ordinary Resume calls. Each retry within it
goes on the next block, or once the model's own named wait ends. A call the node answering it
lost (model's `NODE_LOST`, `queue_node_lost`: its halo restarted) is asked again, as a refusal
at capacity is. A failure that moves the call and is not a 429 (a 5xx, a broken stream, an
unreached node) drops the preference as a 429 does, and model hands the next attempt to another
ready account of the provider. The fourth failure spends the allowance: harness
keeps the last error in paged `FinalErrors` (one agent's; `AllFinalErrors { page }` reads every
agent's, by agent then conversation, and `FinalError { thread }` one conversation's) with its notice/frame provenance, retains the
conversation's context and pending input, and asks again every 60 seconds (never
before the model's own wait ends) with no further notice, and at once when a call for its
provider answers, until the model answers. The entry says why the last of these failed: the first
reason may be mended and another stand behind it. Each recorded `FinalErrors` entry also sends a
manager harness runs a report identifying the conversation, the error and `Retry { thread }`, in
its canonical conversation, unless that is the conversation that failed (an agent that manages
itself): its notice is there already, and a report would be input that asks again. The report of a
model call or tool call answer that was lost follows the same rule. A person who
manages is sent nothing, reads `FinalErrors`, and no chat notice of a failure concerns them. Scheduler wakes, notifications and Resume don't ask spent work
before its next retry is due. A valid answered turn resets the allowance. A step that gives up (a final
answer, a summary request the provider turned down for good, a configuration harness can't read, a failed
call whose provider would refuse the next one too until somebody does what its `Answering::Refused` says) is listed in
`FinalErrors` the same way, and harness asks nothing more of that conversation, an idle
compaction included, until new input comes. What people asked it at a room's top level goes on to the agent
that listens there (`## What an agent hears`). `Retry { thread }` picks up every open conversation of an active agent whose model ask
failed, retrying, spent or given up, at once with a fresh allowance: the input the step gave up
on is asked again, unless all of it went on to other agents, and a failed idle compaction compacts
again, its listing cleared once the
summary lands. A conversation still waiting on its model call has that call withdrawn from
model (by the delivery harness asked it for), and the turn or summary asks again at once. A
conversation neither failed nor waiting on the model is refused. Any account may, as with `Resume`. A `Resume` someone sends asks the input a step gave
up on again in the same way, but never replenishes a spent allowance, and asks nothing of a
conversation whose
last turn stands, one that ended on its own post included (`last_stop` on its row, none once a step
gave its input up). Neither asks again what the model refused (below): its conversation is at rest, with nothing
to pick up.

When the model stops at `max_tokens`, harness keeps the turn and its calls but does not post
its unfinished text as an answer. Even if all the model did was think, harness asks it to go on
once, in smaller pieces. A word from harness in the conversation (`Body::Post`, not a post to a
room) says what limit it hit and that what it had not written or called is lost. That input goes
with any messages and tool results waiting for the next ask. It starts no separate retry, and an
answer still owed gets no reminder in between. The model and its settings stay the same.

A second `max_tokens` in a row ends the attempt. Both turns count in usage, with a separate
`ModelFailure` for the second cut. If new input is waiting, the conversation goes on for that
input alone. Otherwise the failure stands in `FinalErrors` for pickup as above. A result that
comes later is new input as usual. A new attempt can continue once again. Neither a long answer
without that stop reason nor a broken connection asks for this continuation.

A turn the model refuses (stop reason `refusal`) is not kept: what it said leaves the
conversation, as the provider asks, and harness asks the model once more at once, with a notice
in the conversation. Each notice there carries what the provider said of the refusal: the stop
reason, its `stop_details` as the provider sent them (the model wire's `Reply` carries them), and
any text the model said. After a second refusal in a row harness compacts the conversation
(`src/refusals.rs`, `fresh-start/`) and asks the same input once from the summary, or from the note
that stands for a summary the model refused too. Where that input is what the calls of its last turn
brought, the turn goes along without its words. A turn the agent ended on, by its text or by a post, goes
whole: it is its answer, and what a person says next often speaks of it. What is heard from the first
refusal on waits (`holds_what_comes`) and is asked once this input was answered or given up: asked along
with it, a message would be given up with it that the model never refused. Refused from there as well, or
with nothing settled to compact, the input itself is what the model refuses: it is given up, an agent
manager gets the report, and the conversation is at rest as after a turn that ended: `FinalErrors`, which
lists what `Retry` asks again, has nothing of it, its place shows it neither at work nor stopped, and what
else it owes or was given is asked of it as at any turn's end. From then on no request holds what was
refused, a turn's, a summary's or another model's, nor does a fork's: as an input is given up and as each
request is made, `leave_out` walks back from the newest frame, and where it meets the notice that an input
was given up (`NOT_ANSWERED`, whose words therefore never change) it marks every frame from that notice back
to the last turn the model ended itself, and that turn (`refused-for-good/`). The turn shows that the model
takes all that stands before it, and nothing of itself: the model wrote it, and has not taken a request with
it in since. Left in, it could have every later input refused as well. Which of these frames the model
refused nothing says, and asking them apart would ask a refused one again, so all of them go: several inputs
heard at once, results of tool calls, the turn that made the calls, one that paused or was refused once its
calls had started. The calls stay, without their inputs, since each has its result.
What the conversation runs on stays: a room's rules, the changes of its system prompt and
tools, an encrypted conversation's notes, and a call's receipt. Since the marks are made from the frames, a conversation an older harness left
stuck comes free with its next input. A message left out reads as who wrote it, where, and one line in place of
its words, and so it does where the agent looks it up (`thread_search`, `thread_read`) and where any agent
reads the conversation's frames (`Frames`, `FramesFrom`, `CallEnd`, `Gists`, `src/sight.rs`): an agent that
read them whole to see why another one stopped would be refused as well. The transcript keeps it whole for
people. This leaves a refused message alone, as providers ask: harness never words it anew, asks it
again or takes it to another model. During a model change the second refusal fails the change, and the input is
asked on the model the conversation keeps. One plain notice says which it is: the conversation is being
shortened and the message asked once more, which promises no answer (status `Running`), or no answer is coming
(`Failed`). Each person who waits for an answer to what was refused reads it in the thread where they asked,
posted by the agent and concerning them: the first leaves their answer owed, the second ends it. An agent that
waits for one hears only the second, as a turn of its own there, since it can then ask someone else. Any other
answer the conversation owes stands, and whoever waits for it is told nothing: to a message heard since the
model first refused, which is the next input, or to one an earlier turn took on. Where the conversation owes no
answer at all, the place it lives in (its bound place, else the public room
its turn's input came from) hears it from harness. The notice carries none of the provider's words,
which the transcript keeps, since another agent that read them would be refused as well. A refusal
after the turn's tool calls started keeps the turn's whole blocks for their results, with the same
notice in the conversation, and goes on from them.
A place hears harness only where a person there has something to learn: a refusal notice (the
conversation is being shortened, or no answer is coming)
and an ended-unanswered notice (no answer is coming), and a `delivery` notice to an author the
agent never reads. A turn that goes on by itself (a first refusal asked again, a model call a lost node
cut asked again, tool calls' answers lost to an update failed back to the model) is told to the
conversation and in its manager's report, never to the place. An upgrade deletes the resumed-turn
lines (`harness-resume-<conversation>-<block>`) harness once wrote in bound places, finding them
through conversations' `TextSearch` as harness reads it, and nothing else.
A call a harness update or a node restart cut off stays where it was.
A model call has no deadline: it waits until model answers it, which ends it with the
provider's answer, as failed, cut, withdrawn, or as lost with its node once halo no longer places
model there, each told to the conversation as it ended. A harness update cuts the run that waits on
the call; the update's first run for that conversation waits on the same call again with model's
`Rejoin`, so its end, however it comes, still reaches the conversation. A turn whose reply streamed
whole is recorded as it is, and a turn or a summary whose call model no longer holds ends with the
cut, asked again. Closing a conversation withdraws the call it waits on, unless a call of that very
reply closed it as it ran, as one that sets its task done does: the reply goes on to its end then, for
only there does its provider say what it used (`under_way::is_its_own_doing`). `Close` of the
conversation, closed as it is, withdraws the call then. A retry whose
booking the scheduler refused (a frame at the kernel's nesting cap) keeps its row, and
the next op harness runs books it. The conversation keeps its model
and provider. `Query::Route { thread }` and `Query::Routes` record the last answerer, not
a placement preference. harness sends account-bound content (Codex reasoning, server-tool blocks
and citations) as it was said, whichever account the call goes to, and the lane says who wrote it.
The node that answers judges what its account reads of it, by the lane rule (`crates/traits/model-adapter`). `Query::Answerers { thread,
page }` records each turn and summary's service, account and move, and usage records the
cache-write cost. `Query::Agent` answers what harness
resolves for an account: its configuration path, the configuration and its provider,
or what is wrong, and its current thread. What concerns an account harness acts for
is announced by the program at the notifications role, and harness subscribes to it at that role at
its init (`notifications_trait::heard_below`).

## What an agent hears

Whoever fills the `messaging` role announces
every post at the subscriptions role, which hands it to harness in the post's own block
(`messaging_trait::Posted`, never its words), and harness alone decides whom a post
passes its turn to (`turn.rs`), reading the post as its author wrote it. Both
subscriptions are at the role and not at a program (`subscriptions_trait::Place::Role`), and are made
at init, again as harness's code is upgraded, later where a role harness asks is still to be filled by
a program coming with it (`crates/sdk/moves`, `land`), and at each `CarryOn`, which any account may send. A tag hands it to
every agent tagged, whoever wrote it: all wake at once, each owes an answer of its own, and none waits
for another. A person's `@agents` or `@here`, at the top level or in a thread, hands it to every agent it
calls, which the `messaging` role answers (`Hearers`: those that take part in the place, in chat its seated
members, and hear it at all), and to those tagged beside it. An `@here` that calls no agent is said to the
place's people all the same, so it passes as an untagged post does; an `@agents` that calls none hands it
to no one. An agent's post that tags no agent hands it back to each agent whose tag gave its author a turn there (kept for each part in
`handers/`, and taken by the author's next post there), and no further: a turn handed
back is no tag, so an untagged answer to it hands nothing on. So an agent that tags two others
hears from each as it answers, and an agent two others tagged before it answered hands the turn back to
both with one post. A post that answers in several threads (one that links the buried ones, below) hands
back every turn it ends, each in the conversation that waited on it. A program's post that tags no agent hands it to no one, in a direct room as anywhere. Whether
an author or a tagged account is a person or an agent is what identity says of its nature (`Who`), so a linked network's
account counts as that network's card says, and as neither before its card came. A person's untagged post goes to the one agent answering its place:
at a room's top level the agent bound there first, else the listener that answered there last or
the first to listen, else the agent that answered there last; in a thread the agent that answered
it last (the first of those a person tagged there, until one of them answers), else the one bound there, else, for
what the person whose message opened it adds there, the one that message went to, until the thread has a last
answerer or another person speaks under it (`went-to/`); then the places around it, nearest first; then the agent the
place's program says hears it whole (a direct room's agent peer, a quickchat's agent). What an agent chose to
hear there (conversations' `Hears`) goes over all of this: `Off` passes it over, and `Mentions` (`Listen` with
`listening` false too) leaves it what is meant for it, the word after its own in a thread and the answer to its own
tag among it, but no word at a room's top level for having answered there last. Its own direct room and quickchat reach it
whatever it chose, since conversations answers `Whole` for it there. A notice passes the turn as its
text tags; its concerns only say whom it concerns. A relation from outside chat that another account made wakes
the agent through attribution: a `Mention` (a mention in a page's notes) as a mention, and a
`Result` (the outcome of a request it asked, such as an approval's answer) as a notice; a
relation a program makes as itself, or another reason, wakes no one. `@channel`, `@all` and `@everyone`
call no agent, and nor does any of these words where an agent writes it. An agent's `post` has no `ends`. A tag gives no turn to an agent that turned the place off, nor to a
suspended or revoked one (identity `Who`), and the agent that tagged such a stopped one
is told in the conversation its answer would have come back to. What a person wrote at a room's top level, with a tag
or without one, goes on once the conversation it went to gives up on its model for good (`src/left_to_listeners.rs`):
to the agent that listens there, the one that answered there last or the first to listen, with the reason beside it as
a notice by the agent that gave up. That notice says too where the first one called a tool since it heard the message,
or took it over from one that had, and in which conversation to read what it did, so that nothing is done twice; of
an agent of somebody else's making it always says so, since what that does in a turn shows on its own computer alone. The first one owes it no more
(`Went::Errored`), reads in its own conversation who has it now, and isn't asked it by `Retry` or `Resume`; what
the person adds in its thread goes to the other. Passed over are the agents the message tags, which have it
already, one that nobody runs or that doesn't answer its author, one that runs outside harness and so reads no notice, where the first had begun, and one
whose own conversation there stands failed, so a message never goes round; after
`@agents` or `@here` every agent there had it. What waits for a provider's account or is asked again by itself stays
where it is, and so does what the model itself refused, whose writer is told so. A handoff lasts until the agent it
was made to answers there, or until a person's post gives that agent a turn there, whose answer is then
the person's. A program's post that tags it, such as a task's word that a wait ended, ends no handoff,
for no program waits for an answer. The agent's
post hands the turn back, and `Answered`, or an answer closed by
another op's `owed`, only ends it, after which each conversation that made one comes to rest again
and is asked for what it still owes; one whose own turn gave up stays as it is until `Retry` or new
input. A wake
continues the agent's one current thread,
whoever wrote it (a user of a linked network too, named `harbor/mina (account N)`) and wherever
(any channel, direct message or chat thread; the input names its author and its place and
gives the message's text from its blocks, each link as Markdown `[text](url)`, as the chat read
tools, search snippets and a repass brief give it too, and the model answers each where it came
from), when identity says the agent hears its
author (`identity_role::Query::Refuses`, unanswered: its manager never, anyone else as its `Answers`
allows, a user of a linked network included, being an account identity issued them). An agent that answers few
hears beside them what comes back to what it did itself (`src/asked.rs`): whoever it wrote to, by a tag in that
thread or in their direct room (`wrote-to/`, kept as it posts), a result a program tells it, such as what
somebody answered to its request in approvals, and a program's notice at a place that is its own, one that it
or somebody it answers bound a conversation of its to (`own-places/`), such as forge's of a review of a change it
opened. A conversation anybody else opens for it somewhere makes no place its own. So it can ask a colleague and have its work signed and reviewed, and still nobody else can ask it anything. What a linked network's user
gets of an agent is the agent's judgement: the manual tells it to talk and to write down what is reported,
and to leave anything more until an account of this network that may do it itself asks for it. No program holds an agent to that, since its ops go as its own account whoever it heard, so an
agent whose rights nobody outside may come near is kept from hearing them (identity's `SetAccount`, `answers`).
A notice whose `link` names a message the agent may read gives that message's text after its
own, with its author and place, so an agent told of a post hears what it says. So does a message that
answers words of the agent's own which none of its conversations wrote (`posted::unwritten`): what its
manager had it say (`SpeakFor`), or what somebody posted with the agent's key.
A direct message from an author it doesn't hear reaches none of the agent's conversations:
its canonical conversation gets a notice naming who wrote and where, and the message's
text goes to the agent's manager in harness's manager report (`Report`, booked for the next
block as turn reports are, so a block's dropped messages reach the manager together):
into the manager's current conversation when harness runs the manager, else as a notice of the
manager's own (`told_managers.rs`), which opens the conversation the message was dropped from.
An agent that manages hears each dropped message by itself, from harness, as a notice at the room
it was said in, so it is read by whom that room lets in, and the turns reported beside them as one
post.
A mention or direct message from an author it doesn't hear is told to that author too: the
agent posts a failed chat notice (kind `delivery`) concerning its author in the message's thread,
or beside the message where the place keeps no threads, as a task does, so a tag the agent never
takes is never silent. A notice the place refuses (a members-only room the agent holds no seat in,
an id already posted) leaves the drop as it was, and the conversation is told the author could not
be told, with the refusal.
With no current thread, the first input opens one. A conversation opened bound to a
chat channel or thread (`OpenThread`) hears what reaches the agent there instead; opening
a place where the agent has one open answers that one.

## Places

A place is a chat channel, a thread there, or any other resource's conversation
(`Place::Resource { resource, root }`, one thread of it when root is given), or the
conversation at a part of one, such as a page's block (`Place::Part { at, root }`, `at` the
part's address); a room of the program at the `rooms` role named as a resource is its channel. The key of a place is
a room's id, or `/` and the place's root key, so a part is
heard, read and answered at that part. What an agent hears (a message, the message a notice
names or that it answers, or another program relating it to one of its objects) is kept as `Body::Heard`, a typed
envelope read when it is heard: who (`from="<name> (account <n>)"`, as a refusal names an account), the client it was signed from,
why (`why=mention`, `direct`, `thread`, `listen`, `watch`, `notice`, `agents` or `turn`; `waited`
and `reaction:<emoji>` stand in frames from when agents armed waits, and a reaction is told to no
one now), where, by the label the place's program gives
(its `resource`'s `describe`, `at="<title>"`), the address to post at
(`post=<program>:<kind>:<id>`, each part `/<kind>:<id>`; an object with no conversation has
`link=` or `of=` instead), its seq and thread, `owed=<id>` where it owes the message an answer, and `threads=off` where the place's program
takes no thread replies (the message's `place`). `wire::heard` alone renders it: one line of
the keys that have a value, then what was said. What the model is sent has one key more, `time=`,
the block clock as the conversation heard it (`wire::heard`). `Record` refuses it, since harness reads it
itself. What harness itself tells a conversation is kept as `Body::Harness { notice }`, the
facts of each kind of `HarnessNotice`: how work one of its ops started ended (`WorkEnded`), what an
agent waited for as the waits went (`WaitsGone`, and `WaitOver` and `WakeOver` in frames from
before), a booked
run's answer or refusal (`Ran`), a work conversation closed (`WorkClosed`), a place's rules
(`Rules`, which also carries those of another place that hold here too), the network's context whole
or what changed (`Context`, `ContextChanged`, in frames from before the system prompt carried it), the system
prompt changed or read as sent again (`SystemChanged`, `SystemRestored`), the tools changed
(`ToolsChanged`, which the model gets as the tools and no words), a renewal (`Renewed`),
a model change asked (`ModelChange`), what a streamed tool call said or how its end was lost
(`Call`), text another conversation of the same agent handed it (`Handed`), what another one posted in a thread
that belongs to this one (`SaidByAnother`, which gives no turn), that words this one wrote for a place where another
one talks went to that one to say (`HandedOn`, which gives none either), the messages a turn ended without answering (`Unanswered`), that a conversation given work rests with nothing left to wake it (`Resting`), that a turn a person's
message gave had done nothing but post (`OnlyPosted`, in frames from when that was asked after), that an agent it
tagged is suspended or revoked and never heard it (`NotTaken`), the status shown by a person it
tagged or wrote to directly (`Status`, once for each status in a conversation: an agent asked a colleague on
holiday five times over to pack a parcel, and nothing it read said that he was away. Who waits for the very
answer that tags them has just written, so nothing is told of them then), that work it was given is no
longer its agent's (`TakenBack`), that fewer of its agent's conversations are at work than the
agent keeps (`RoomForWork`), and what a voice it was asked over says once it is written down
(`WrittenDown`). `wire::notice` alone renders it: `harness <kind>` and the keys that have a value on one
line, `time=` the last of them in what the model is sent, then what it carries; a notice too large for the model reads as `LeftOut` with its kind.
It counts as heard input, as the posts it replaced did, and `Record` refuses it too. An agent opens a work conversation of its own with its `open_work` tool
(`OpenWork { thread, place, handoff }`, sent as the agent from one of its conversations): it is
bound to the place as `OpenThread` binds, its first input is the handoff, and when it closes the
conversation that opened it (or that one's heir) is told, with the topic it set. A `Renew` heir
keeps that tie.
`Hand { from, to, text }`, sent as the agent from one of its open conversations (`from`), gives
text to another conversation of the same agent (`to`), or to the heir of one that closed. It
hears it as `Handed`, naming `from` and the place `from` was opened bound to, and wakes with it
through a `Resume` harness sends itself. As with `OpenWork` and `Renew`, the sender's own call never
runs the other conversation's turn; a conversation
that is asking holds it until its turn settles. It is refused for another agent's conversation, for
`from` itself, for empty text, for a closed one with no heir, and for one kept outside harness
(`OpenExternal`). A place still admits only the conversation bound there: `Hand` addresses a
conversation by its number, not through a place.

## Ops sent from a shell

A tool used on a computer is called with two prefixes of harness's own (`AsAgent`): `sends`,
`carried_as(thread, call)`, for the ops of a command it runs, and `reads`, `reads_as()`, for its
queries. They go on the call a tool file's step makes and, in place of any it names, on the one an
agent writes itself with `network_call` to the program in the role `workspace` (`let_go::named`, by that
trait's `Acting`). One it books runs under no tool call, and from any other program harness hears no
command, so an op written for either is only sent on and goes with neither prefix, whatever it names. Which tools run a command, and so use
them, the program that has the tools knows: workspace's `bash` does.
While that program holds the call open (its command still running on the node it went to, whole
or streamed), an op the command sends (`ducktape call`, `ducktape blob put` on the node)
reaches harness from it as `Carried { thread, call, carried }`: only from the program in the role
`workspace`, only under a tool call that program itself was asked for (`call-asked-of/`, `streams-from/`), and
only into a conversation that is the call's agent's. Any program may fill the role, so the role alone lets
none act for an agent, and a command still running as the role goes to another program sends nothing more.
Whether the command still runs is that program's fact alone: a streamed call answers its turn at once
while its command runs on, so harness never reads it from the tool call's state. A query the
command asks (`ducktape query`) takes no block: the node it
runs on appends the query to `reads`, which reads as `CommandReads { read }`, and asks harness that
through its query door, signed by the node's key, so workspace names no query of harness's.
harness reads it as the call's agent the way `network_query` does, with the same readers check.
harness answers only the node that program says the command of that open call runs on (the trait's
`Command`), and only for a call harness itself asked for, so the right to read ends with the call and no computer
holds an agent's key. The key says which node asks, not which program placed there, so the node is
trusted whole: any program placed on it may read as the agent while the command runs. The node reads at its newest head, so a query sees every op the command was
answered for before it. Nothing keeps such a query: it is in no block. `Carried` with a query is
still read, for a call that went with no `reads`. An op to harness or identity, which keep who an agent is, is refused;
any other is sent as the call's agent the way `network_call` sends one, once per ask: the command's
ask heard again is answered what it answered the first time (or refused while that is still
coming), never sent twice. Asks a command makes side by side are answered side by side, so an op that
takes a while to land holds up no other, where its halo hands them over so
(`ProcessAsk::NextBeside`), and one after another where the halo is older; each `ducktape` waits for
its own answer, so asks made in turn take effect in turn. A commit to files that applied, a command's or `network_call`'s, leaves
the chunks it names held by files, so harness then sends blobs `Taken` for them as the agent
(`src/tools/left.rs`): the bundle `ducktape blob put` made for them ends there. Any other bundle an op of
the agent puts in blobs, a command's or `network_call`'s, is kept under the conversation that sent it
(`uploads/`, `src/uploads.rs`) and stands while that conversation is open, a call it made still
streams or a run it booked is still to come, so one upload serves any number of its runs and requests.
Then harness ends it as the agent.
Of the kinds `part` and `pack` it sends `Release`: forge takes a pack in the push that names it, and
egress and compute hold a part while a request or run that names it is open. Of every other kind it
sends `Taken`, which ends only what a program holds, since a chunk, a web app or a program's code may
still wait for a person or a vote to name it. An op that waits for a person in approvals keeps
nothing: a part it names has to be put again once the conversation that uploaded it closed.
Each op a command sends is kept, with what it answered or why it was refused, under that tool call (`Carried` query), and the answer goes back to the command.

## Which conversation hears a message

Each message reaches one conversation of the agent (`conversations::heard_at`). Its places run from
the most specific (a thread, then its channel or part, then the whole resource of a part), and at each
comes the conversation bound to the place itself, then, in a thread or a part, the one it belongs to
(below), then one bound to a resource that takes it in (below). Where none is found the canonical one
hears it, but in a room that another network reads.

What is said in such a room reaches a conversation bound to that room, or to the thread it is said in, and no
other, so that the agent answers one team with nothing before it that was said at home or by another one. It is a
room linked to one of theirs, or a direct room with one of their accounts: whoever keeps the rooms says so
(`audience::another_network_reads`, by the trait `rooms`' `SharedAcross`). The first word the agent hears there, or
that another of its conversations has for it, opens the conversation (`conversations::or_canonical`), also for an
agent that keeps a single one. A thread that the canonical one began before the room was shared is that
conversation's from then on. Neither the agent nor its manager binds one there that was opened for anything else
(`conversations::attach`), but one that was bound to a room before it was shared keeps it until it closes. The other
way round nothing is refused: the room's conversation may take on work here, such as a change it opened, and hears it.

This keeps words apart and decides nothing else. Whom the agent answers stays as it was, and so does which agent
answers there: a conversation opened so has its agent answer nothing it didn't before (`answers/`), since a guest
who tags one agent once would otherwise have it answer everything there from then on, in place of the one that
listens. `OpenThread` at the room has it answer. `Close` and `CloseQuiet` end such a conversation as any other bound
one, and the next word opens one that knows nothing of what was said.

A thread belongs to one conversation of the agent, so that whoever writes there goes on talking with the
one that knows the talk (`src/speaks.rs`): the one bound to it, else the first that wrote there
(`spoke-last/`, named for the one that wrote last, which it kept before), while that one or its heir is
open. A part whose program keeps no threads, as a page's block, goes by the same rule. Where it closes
with no heir, the next to write there has the thread. The conversation that has a thread, or any other
place, is the one that passes it on, by binding another there (`Bind`, `OpenWork`): sent from any other
conversation of the agent, those are refused, and for a thread `OpenThread` too, while the agent's
manager and whoever else may send them open and bind as before ("Binding, renewing and closing").
What another of the agent's conversations writes for it goes to the one that has it ("One voice in a room").
An agent that keeps a single conversation has nobody to tell apart, so none of this holds for it, but in a room
another network reads.

A place whose program says it is a talk with the agent alone (`apart` in the trait `resource`'s `Access`,
as a quickchat is) has a conversation opened for it by the first message there, so no two such talks
are ever answered out of one, and `CloseQuiet` leaves it: such a talk goes on where it stood however long
nobody wrote in it, and its agent still knows what was said.

A resource may take in what is said elsewhere, as a task does the talk its links name: its own
program says so (`resource`'s `taken_in`), asked, as a message comes, of each program that ever gave
an agent work (`covers.rs`):
a conversation bound to the resource whole hears the place as above and posts and reacts
there as at its own, even where another conversation of its agent is bound to it. A room people talk in
is taken in by none: what is said there reaches the conversation that talks there.
A message heard through coverage
and a notice whose `link` names that message reach the conversation once, whichever comes
first: the second of the pair is not told, and the message heard again (an edit that relates
it anew) is told as before.

## One voice in a room

People who talk with an agent in a room talk with one conversation of it, or whoever answers it is
answered by one that doesn't know what was said. So in a room with people in it, its threads included, one
conversation of the agent speaks (`conversations::talking_at`): the one bound to the thread, else the first
that wrote there, else the one bound to the room, else the canonical one; where another network reads, only one
bound to that room or thread. One that was opened for something else that has to do with that room, such as a
task that links a message in it, is none of these, unless it is bound to the whole room too: bound to one thread
of it, it has that thread alone. That is asked as something is said there (`speaks::may_have`), so it also holds
for a thread such a one wrote in first while agents alone sat in the room.

What any other conversation of the agent writes there, at the top level or in a thread, is not posted
(`src/errands.rs`), whichever way it was sent: by a call, booked, or by a command on a computer.

1. The one that talks there gets the words whole, in the Markdown `post` takes, with the attachments and the
   citations listed under them. They stand for it as an answer it owes at that place (`owed::to_say`,
   `heard owed=N why=to-say`), so they wait while it is busy, and go to its heir, or to whoever talks there
   next, as it closes. Where the agent has no conversation that would hear the place, one is opened.
2. The writer is told where its words went (`HandedOn`; a booking and a command have it in their answer). It
   is told so as of something done, since one that was refused would look for another place to say it. What
   it owed at that place goes along, so one post answers the question. The words are read out of its op by the
   trait `deeds` (`ByTrait`), so harness knows no program's posts; one whose words can't be read, as a sealed
   one's, is refused, and named the tool `post` to write them with.
3. The one that talks there says them as its own, and hears what is answered to them. An ordinary post of
   its there closes nothing of this, since it may be about something else: only one that names them in `owed`
   does, or `LeaveUnsaid` with their number, where they were said already or are of no use by now. `Answered` closes
   messages by their seq and none of these, which have none. A `Hand` that names them leaves them where they are.
4. What stays unsaid, also where the model refused, is said to it once more whole as its turn ends, since a
   summary may have dropped the words and an heir never heard them. If that ends so too, the agent's manager
   is told, and the room is not: nobody there knows that there was anything to say.

Words for a thread anywhere else that another conversation has, such as a comment on a page, go the same way.
Words at the top level that link a buried thread are for whoever has that thread, unless the writer talks at
the top level itself.

| Where any conversation of the agent still posts itself | why |
|---|---|
| a room of agents alone (`src/audience.rs`, by the trait `rooms`' `HasPeople`) | their work goes on there, and no person is talked with. A linked room, one that another program than whoever fills the role `rooms` keeps, and one of a network where nobody fills it count as having people |
| a room its settings name in `also_posts_in`, unless another network reads it | it is a log, whose lines each belong to whoever did the work |
| a direct room whose conversation with the agent is encrypted ("An encrypted conversation") | the one that talks there may have to wait for an app of its person before it says anything, and so would what another says there. It stands there in the clear, at once |
| edits, deletes and reactions, where it may write at all (below) | they are no new words |

In these the conversation that has a thread hears what another one posted there as `SaidByAnother`: the whole
text, who wrote it and what that one was opened for. That gives it no turn, since nobody asked it anything,
and it is held as any input is while that one is asking. Such a post answers what its writer owed there and
nothing another owes: which conversation writes a message is kept by its id before the op goes out,
whichever way it is sent, and taken back where the op is refused (`post-origin/`, `speaks::Sending`).

The one that talks in a room may pass the room on whole, to any conversation. It gives none of its threads to
one that was opened for something other than a room and is not bound to that whole room, since that would be
a second voice there (`speaks::taking_refused`); `OpenWork` on a thread, with a brief for whoever writes
there next, is a split it makes on purpose. The agent's manager binds what he likes. A room another network reads
goes to no other conversation by either of them (above).

## What a bound conversation does

A conversation bound to a place posts, reacts and listens there alone:
a tool call of it that writes such a chat op (directly or booked) for another channel is
refused naming its places (a change room it opened counts as its own, and so does a thread that belongs
to it, above). It also posts, edits
and deletes messages (no more) in each part of a resource it is bound to whole, in each place
a resource it is bound to takes in, and in each channel its agent's front matter lists in
`also_posts_in = [channel ids]` (default empty), such as a network's release log. The
canonical conversation speaks everywhere else. Whichever conversation writes it, an edit or a
delete in a place bound to another open conversation of the same
agent (a thread's binding first, then its channel's, as inputs route) is refused naming that
conversation, and so is a post in a room of agents alone. A post anywhere another one talks to people goes
to that one ("One voice in a room"). Three things are never refused so: a conversation's answer where
it holds a record still open (below), the post at the top level that links a thread that is buried
(below), made where the conversation might post in that thread if it were not, and a post into a room whose
conversation is encrypted, which stands there in the clear ("An encrypted conversation", below). An agent that keeps a
single conversation is never refused either, but in a room another network reads. A forge review of a change (`ReviewSubmit`, directly or booked) is the agent's act, not a
place's: any of its conversations submits it, whichever is bound to the change's room.
`Renew { thread }` closes a bound conversation, or the current conversation of an agent
that keeps a single conversation (below), and opens its heir at the same place in one op (a current conversation's heir becomes current) (the agent, its manager, or whom its claimed conversations row's policy lists, as
for `Close`, since the heir starts a model turn): the heir takes over its work under way and
unanswered messages and starts its turn with a post naming the one it renews. A whole turn the old one
is at ("An agent whose turns are whole") is withdrawn, and the heir
answers what it had not. When the single conversation of a coding agent starts afresh, the heir hears the
unanswered messages themselves after that notice. A conversation that is neither is refused and stays as it is, so a renew never leaves its
place without a conversation. One closed already answers the heir that took its place, so two who
renew one conversation are answered the same heir; with no heir it is refused.
An agent whose front matter says `single_conversation = true` (default false) keeps one
conversation, its canonical one, beside those of the rooms another network reads: every input it hears
anywhere else goes there, whatever the place (a
room another conversation is bound to, a Forge review request, a chat thread), and harness
refuses `ForkThread` and `OpenWork` for it, and `NewThread` while it has a current
conversation with anything in it; `Renew` of that conversation starts it afresh. `OpenThread` for it binds
nothing and answers that one conversation, opening it if the agent has none, so what reaches
the agent from a place that opens a conversation for it (a quickchat) goes there, and `Bind`
leaves it as it is. Binding nothing, it makes the agent answer nothing there: a place whose
untagged words are for its agent says so through its program's hearing hook (quickchat does). A
conversation bound before the setting was turned on hears nothing more, and what it
holds unanswered moves on when it closes. In a room another network reads, `OpenThread`, `OpenWork` and `Bind` do
what they do for any agent, and what such a room's conversation writes for a room here goes to the one
conversation, as the other way round ("One voice in a room"). `Agent`, `Card` and `Cards` answer the setting
as the configuration's `single_conversation`.

## Binding, renewing and closing

`Bind { thread, place }` binds an open conversation bound to a place to one more chat
channel or thread beside those it has (the agent, its manager, or whom its claimed conversations row's
policy lists, as for `Close`): what reaches the agent there goes to it, its manual names
every place it is bound to, and it answers each input where
it came from. A place that belongs to another open conversation of the agent (`speaks::holding`: the one
bound there, else, in a thread, the first that wrote there) goes from that one to the one named
(`conversations::passed_on`), which has the thread from then on as if it had written there first. The
giver stays bound to its other places, and in the lists of a room while one of them is in it. Work given
to it at the place goes along, and so do the answers it owes there: harness says those messages to the
one that hears them now. A thread of a room passed on that the giver wrote in first stays the giver's with
what it owes there, but where people talk in the room and the giver was opened for something other than a
room: with the room it gives up its say there, so that thread goes along too. What it waits on stays with
it, since a wait is a conversation's and no place's, and so does a post it booked, which goes out as it was
booked. `OpenWork` from the one that has a place takes
it the same way, but that the brief tells the new one of what is owed, and the thread comes back to the
one that wrote there first as the work closes. The place a conversation was opened for is not passed on: its title, who reads it
(`private_work.rs`), the talk a coding agent's own program keeps for it (`whole_turns::talk`) and its end
all go by that place. Closed, it leaves the place to the next one bound there. A conversation that hears
the place already is left as it is: one bound there, one bound to
no place (the canonical one hears every place no other conversation is bound to), or the one
conversation of a single_conversation agent. A room another network reads takes none but a
conversation opened there, so a `Bind` of any other is refused, whoever sends it, and names `OpenThread`: what
that one knows from elsewhere would stand before the model as it answers there. The canonical one is noted
(`canonical-bound/`, `given.rs`): work its agent gives itself at that place next goes on in it, as it does in a
conversation bound there. Work somebody else gives the agent there still opens a conversation, whose first turn is
what tells the agent of it, and so does work the agent gives itself once another conversation is the
canonical one. The note ends as work there goes to any conversation of the agent, or is over. A
`Bind` takes over the work under way of the closed
conversation last bound there, as an `OpenThread` there would. `BindFor { account, thread, place }`
is `Bind` sent by the program the place belongs to, as itself (an older task, for its `Hand`), for
the account that sent it that op, and is refused where another conversation is bound: harness can't tell
there which conversation asks. harness judges `account`
as `Bind` judges its sender. The agent itself passes, and so does a member of the owners group
on a program agent's conversation, as for `Bind`; anyone else needs the write of
`harness::thread_key(thread)`, which harness judges for `account` by the access role's rule where a
program fills that role, over the lists kept there and the owners harness itself answers for its
keys (`access_role::judge_own`), and once the agent's conversations are claimed, that row's policy must admit
`account` (ownership's `Record`, then `Admits`); with neither, `account` must be the agent's manager. Sent by anyone but the place's program it is
refused. An agent's current conversation that is bound to no place stays unbound under `BindFor` and
carries the place as given work (`given.rs`), so work given there finds it and opens no
second one, and the end of the work leaves the conversation open. `Close` lets every place
of a conversation go, `Renew` moves every one to its heir, and `Bound` lists a
conversation once for each place it is bound to. `BoundPlaces { conversation, page }` names
every place one conversation is bound to: the place it was opened bound to (null for one
opened unbound) and a page of the places `Bind` and `BindFor` added. A place has one key
however it is written: a chat channel or thread given as its room's resource address (`chat`,
`room`, the channel, with a root for a thread) keys as the channel or thread itself, so a bind
and what is heard there meet. Each place a conversation is bound to is a place its
agent answers, kept by harness (`answers/`) as `OpenThread`, `OpenWork`, `Bind` or `BindFor` binds
it, for an agent whose standing is active, and let go as `Close` lets it go whatever the agent's
standing (`Renew` keeps it, and so does a place passed on), so a suspended or revoked agent never answers past its binding. The
turn reads it for a person's untagged post. An agent a forge change names as its reviewer answers
nowhere at that change: the review request is where it hears the change, and the change's
questions stay its author's. A place in a part of a resource (a page's block) is not one an agent
answers. `CloseBound { resource }` closes every
open conversation bound to a resource's conversation or a thread in it. Sent by the
program the resource names (the kernel's origin of the frame), as it finishes the resource
(task, as a task is done), it closes them whatever the bound agents' lists say, with no
access need and no write of their claimed rows, but one with something left for it stays open; from
anyone else each closes under `Close`'s own check. A refusal of any refuses them all.
Something is left for a conversation (`given::goes_on_after`) while it carries work given it
(`given.rs`), while the place it was opened for is another one, unless that place's program says
(`LinkStandings`) that the work there is over too, and while a resource of the same program added to it
since is one the program says is not over. So a conversation opened for a task ends with the task,
whatever room was added to it, and one opened for a room, which is never over, goes on when a task it
took on beside it is done. One that stays lets go of a resource that was added to it
(`conversations::let_go_of`): the place is no longer its own, so where the resource opens again its
agent is given a conversation of its own there, which takes over nothing of the one that let go.
`CloseQuiet { agent, before, limit }` closes an agent's quiet conversations in one call: each
open one opened bound to a place (never its canonical one, nor one kept outside harness) whose
turn is idle, with no tool call out and no input unseen, and that has not moved since block
`before` (its newest frame, or its opening when it has none, is below it). One kept for a talk with
the agent alone (`apart`, above) stays open. Any account may send
it; each conversation closes, through the path `Close` takes, only if `gate::admits` admits the
sender for it (the agent, its manager or whom the thread's list names, an owners-group member,
and a claimed row's policy), and the rest stay open. It reads at most `limit` of the agent's open
conversations (`open-by-agent/`) a block, newest first, and closes at most one of them a block, so a
block carries one conversation's teardown, never a page of them. It keeps its cursor, its sender and the block
and scheduler entry of its next booked run under `quieting/`, and books itself for that block until
it has read them all. A run goes on as the sweep only when its cause is that very entry
(`Cause::Scheduled`); every other send, an agent's tool call included (which reaches harness from
harness itself), starts one. A start while that booked run is still to come is refused; once the
block has passed and the run did not go on (it was refused), any account may start afresh.

## Opening a conversation for a resource

A program gives an agent work by saying whose it is: it reports the account at the work's own object
to the notifications role as `Reason::Assignment` (task, of each open task's owner), as it would for a
person, and names no agent runner. Harness hears of each change at the role (`given.rs`) and opens a
conversation for the agent bound to the resource's conversation, as `OpenThread` (open to any account)
would, and starts the agent's turn there with the handoff itself: one input heard from whose act gave
it, as a notice at the resource. It changes nothing for an account that is no active agent harness
runs, an agent that keeps a single conversation or already has a conversation hearing that place
(bound there, bound to a resource that takes it in, or the canonical one, where `BindFor` handed it the
work or the agent gives itself work at a place it bound that one to),
or an agent that does not answer the account whose act gave it (identity `Refuses`; an agent always
answers its own act, as when it opens a task for itself). Only an account's act gives work: a program
that reports again what stood before gives nobody anything.
The conversation hearing the place, the one opened or one already there, carries it as given work
(`given/`, `given-at/`) until the conversation closes or the report is withdrawn, and one that takes a
closed one's place takes it over. Withdrawn while the resource still takes posts, the work is no
longer the agent's: the conversation hears so once (`harness taken-back`), unless the agent itself gave
it up, and stays bound there. That the work is over the place itself tells: whoever keeps the
conversations announces that its access changed, and where its posting is then `Closed` and its
program's `LinkStandings` says it is over, every conversation bound there closes, given the work or
not, or lets go of the place where something else is left for it, as with `CloseBound` above
(`given::place_changed`, `given::goes_on_after`). `LinkStandings` and `LinkSizes` are asked by the link the
program itself says the resource opens at (its `Label`'s `path`, `messages::link_path`), since a resource's id need
not spell one: a page's translation is `7.ko` and opens at `7/in/ko`. A room
that is archived says nothing of work, so nothing closes with it. Whatever else happens at the resource its program says there: a
notice whose text tags the agent gives it the turn, in the conversation that hears the place.
`Give`, `TakeBack` and `Covers`, by which a task program made before that told harness itself, do
nothing now, since such a program reports the same; its `Tell` and `CloseBound` stand.
A program that asks an agent for one part of something still running, as forge asks a change's
reviewers, posts a `Running` notice at the resource whose text tags the agent: harness opens or reuses
that agent's conversation bound to the resource's, by the same rule (`asked_there`), and its turn starts
there without visiting the canonical conversation. Identity hearing and answer rules still apply before a conversation opens.
The conversation that opens a change with `forge_change_open` is bound to it too:
the tool file asks forge's `Conversation` for the change's conversation, then sends `Bind`
with `$conversation`. Other input in a room where
no conversation of the agent is bound goes to the current thread.

## Starting afresh

The agent, its manager or a member of the network's owners group starts a fresh one with `NewThread { agent }`
(a current one with nothing in it yet that runs the model the agent's file names now stands, and is
answered),
or one that begins from the current thread's context with `ForkThread { agent }`, which copies the
current thread's frames (its summary included) and leaves out a last turn whose tool
calls are not all back; either becomes current. The agent, its manager or a member of the owners
group closes, renews or binds a conversation, canonical or bound to a place, or changes its model
(`ChangeModel`) or leaves that to the size of its work (`FollowSize`), too. harness checks
this itself in each of these ops (`gate::stewarded`), so it holds where no program fills the access
role. An agent handed to another manager takes its open conversations along while they are
unclaimed; a claimed row and its policy (below) stay with the account that claimed it until that
account transfers the row (ownership `Transfer`), and the new manager's own claim changes nothing.
Where a program fills the access role, the kernel asks it first. The owner there of an
agent's and its conversations' keys is its manager, and
a user's is the user. Every key harness names defaults to its owner alone. A list at
`harness::conversation_key(agent)` or `harness::thread_key(thread)` in that program takes the
default's place, naming whom besides the owner these admit. The agent's own ops always pass there,
and so do a member's of the owners group on a program agent's keys other than a kept one
(`threads/<n>/kept`), whatever a list says. That group is the network's owners (ownership's `Owners`, which the
validators' vote names with `NameOwners`): harness keeps none of its own and asks ownership's
`GroupWith` whether the sender (for `BindFor`, its `account`) is in it at each op.
While ownership names none, the group the vote named to harness before
ownership kept that fact (`owners`) still passes; where it named none, none does, and the refusal
says which vote is missing. `Owners` reads the group for anyone. Its manager may also claim its
conversations (`ClaimConversations { agent }`): the ownership role then records the row
as theirs (kind `harness.agent-conversation`, the key `ClaimKey` answers), and its policy decides each later
`ForkThread`, and each `NewThread`, `OpenExternal`, `Close`, `CloseBound`, `CloseQuiet`, `Renew`,
`Bind`, `BindFor`, `ChangeModel`, `FollowSize`, `Record` and `Ask` but the agent's own and a
system frame's, whether or not a program fills the access role. The last two write and ask as the
agent, so whoever that policy lists speaks for it in the conversations it keeps outside harness, and
`SpeakFor`, judged the same way, speaks for it anywhere.
`Query::MayStart { agent, account }` answers whether all this admits `account` to `NewThread`, and,
for anyone but the agent itself, to `ForkThread`, which a view asks before it offers either. It judges
as `BindFor` does, never by asking the access role's `Judge`, which would ask harness for the key's
owner while harness is answering, and the kernel refuses that. A thread that `NewThread` or
`ForkThread` replaced closes once its loop is idle and its calls are back, and stays
readable. `Query::Threads` lists an agent's threads newest first, and `Query::ThreadAt`
names the thread an input
from a place last reached. An agent with no current thread on record takes as current
its open thread whose loop is idle and that moved last (its newest frame at the highest
block), so on a network whose harness is swapped for this one the agent carries on in
the thread it was last in; its other threads stay open and readable as they were, and a
thread whose loop was running when the program was swapped lost that loop with the swap
and is left as it is. A configuration that is missing, malformed or names a provider
model serves none of is told to the thread once as a notice, and the next message tries again.

## The loop of a conversation

Each thread runs as one awaiting loop: harness puts the model's request for the thread
as blob parts in the harness wire (`docs/harness-wire.md`; one per message, so earlier messages are reused;
each part is held
on a line: a thread's own under `<thread>/` (`header/<n>`, `summary`, `last`, `sealed/<n>`,
`picture/` for the pictures its request shows, `picture-blob/<blob>` for each sealed picture its
frames name, and `tool/<call>/` for a tool call's request body until its answer comes back or its
stream ends, and for what a read answered it), let go once the thread is closed and idle, and the close and summarize
parts on `const/close/` and `const/summarize/` lines named by their wire and target;
a summary, or a turn asked in another wire, only starts the count of
sealed parts at 0 again, and each part sealed then lets go of the one it is sealed over, so a
block lets go of as many old parts as it seals new ones and what is left goes once the thread
closes: its close only puts it in `leaving/`, and harness's own run (`LetGoClosed`, booked for the
block `leaving-booked-for` names) walks 64 rows a block across every thread there: the bundles its
agent put (each counts as 8 rows, and a thread whose call still streams or whose booked run is still to
come keeps them until that ends), a thread's sealed parts, then its calls, then its frames' pictures, letting go of each one's lines, `leaving/` keeping
where it stopped. What one request alone holds goes with the last page, so no block's work grows
with how long a closed thread was. Any account may send `LetGoClosed`, which does one more page; where a booked run was refused, that
or the next close books it again. An upgrade puts parts an open thread sealed before lines on that
thread's line, and sets a closed idle thread's sealed parts leaving, one thread a run) and calls the program bound to the egress role (`env.roles.egress`) with
an HTTP request to the model's service. A turn's request asks for a streamed reply
(`Delivery::Batches`, delivered as harness's `StreamedBatch { thread, events }`):
egress hands harness the ready events from each delivered frame the elected node relays once and in `seq` order, in the block that
carries it or the one that fills the gap before it, and harness folds it, in the model's
wire, into the thread's partial reply (`Query::Partial`). A turn asked of model in the harness wire lands
whole (`model_wire::forming`, a header of the ask): what came up to the end of each whole tool call, for
that call to run, and the last reply in one op with the end, a delivery like the others, so a reply that
ends while harness's code changes is in the partial when its conversation is picked up. No block is
spent on words that only move on a screen; those are heard beside the chain (next section). Where the node that
answers can't say them there, its halo being older, they land as they come and a view draws them from the
chain. A view that holds the draft asks `PartialSince { thread, after, page }` for the
head and the pieces written after the `PieceAt { reply, seq }` it holds, and grows its draft
with them (`grown_partial`). The reply number rises with each new draft, a new turn, a
recorded external one or a restart, and never repeats, so a piece of an older draft is never
taken as one after what is held. Growth of the same forming block is folded and persisted together within
the callback; completed tool calls, restarts and other state transitions remain
separate boundaries. Existing per-event `Streamed` callbacks remain readable for
in-flight requests. A repeated event is dropped, an event back at `seq` 0 starts the reply over,
and a gap breaks it. When the stream ends, the partial becomes the model's turn, the
same turn the whole reply would have given; a broken stream or an `error` event is told
to the thread as a notice. A tool call starts as soon as its block of the streamed reply
is whole (`content_block_stop`), while the rest of the reply still streams; its result
waits until the turn is recorded, and the thread's frames always read the turn, then its
results, then the input held behind the loop. No tool writes anything before its call is whole. A
`post`'s run posts the message `harness-<thread>-<call>` once, whole (a run that
finds it already there edits it to the exact text, or, if the call's place changed,
deletes it and posts `harness-<thread>-<call>-moved`), so a call posts one message and
its notices carry the whole text. A mention in a post is heard once the post
lands, with its final text.

### What one run does

A run that spends its fuel keeps nothing it did since it last waited, and nobody asks again for what was
to come of it. A conversation whose run ended so, right as the model's answer came, would wait for that
answer for ever. Two things hold of every run, so that none does (`src/own_runs.rs`).

**A run does no more on a network that holds more.** Where there may be any number of something, a run
takes a page (`store::LISTED`) and books the run of the page behind it: the answers a conversation owes as
it comes to rest, those that are over and still to be told of, what a conversation heard while it was
asking (`held/`), of which the model is asked once all is taken in, the places that hear that the model refused,
the conversations that wait for a provider, what was said to an agent while it heard nothing, and the
conversations an upgrade cut off. Of a conversation's frames, any one of which may be long, a page is
bounded in bytes as well (What is stored). A turn that goes on for hundreds of steps is written down a page at
a time while it goes on ("An agent whose turns are whole"). What may be too much by itself, or may be refused by another program, has
a run to itself: each conversation that a message, an answer or a change wakes, so a post stands whatever
comes of who hears it; each tool call; each answer that never came; each program's line in the list of
programs. A run still reads every row of what one conversation or one place is owed, which is a small
part of what telling of one costs.

**Whatever waits on a run hears that it was refused.** The scheduler tells harness of a run it started that
was refused before it first waited (`Unran`), but of what comes after a wait nobody tells. So an entry of
harness's own only sends harness the op it is booked for, as a message whose end harness hears
(`own_runs::begin`, `Program::reply`; `own-run/` holds the run by the message's number), and a refusal comes
as `Broke`, in a run of its own again. A run cut off as harness's code changed is not refused: the new code
picks it up (`## After an upgrade`). Either way:

| The run | What a refusal does |
|---|---|
| goes on with a conversation | the step gives up with why, its model call and the calls of a reply not yet recorded are taken back, `FinalErrors` lists it and the manager hears of it; what was heard since is asked in the next run |
| a tool call | the call fails with why, and says that what it sent may have run if it had begun to write |
| a stream | it breaks off with why |
| a run an agent booked | it ends as failed with why, and wakes its conversation |
| a report to a manager | it can be booked again |
| an answer that never came | it is let go of, and the manager hears that nobody was told |
| a page of owed answers | the manager hears why, and the next rest looks again |
| a page of what is told as over, or a place told that the model refused | it is passed, and the one behind it goes on |
| a program's line | the line says why the program's declaration does not read |
| a page of what waits for a provider, or of what an agent has not heard | each asks at its own time; the rest comes with the next thing the agent hears |

A step that gives up is not asked again by itself: the same work would be refused the same way and spend
the account it asks. The next input, or `Retry`, asks.

## A reply heard as it is written

The words of a reply reach a reader beside the chain. The node that asks the model says the reply's events, in the
harness wire, to whoever opens a stream to it, and `LiveFeeds` answers where: for each conversation asked, while its
reply is under way, the lane, the node and what to ask there, just as model gave them (`LiveFeed`), so a view that
follows them knows nothing of model. `LiveReply` is the one reader of what comes: it folds the events as harness
folds what lands and answers each post being written, under the id its message will have, so no view
knows a tool's name, and none shows a thought or a tool's input as words. Anthropic's adapter
asks for each tool's input as it is written, so a post's words come as the model writes them. A feed is kept nowhere
and harness never reads it: the reply harness keeps is the one that lands, and a reader who hears
nothing sees the answer when it is posted, or as it lands where its node has no feeds. With a feed comes
the number of the reply it is of, the one `PartialSince` answers, which tells the reply the chain is at from the one before.

Harness writes who hears it as it asks the model (`heard_live.rs`), and tells it as it tells every other
word of that work ("Who reads what an agent does"): to everyone, or to those who read each private place
the work is for, and to nobody where such a place does not say who reads it. That goes with the ask, stands
for that one reply, and model's node holds each listener to it (`docs/harness-wire.md`). Where a reply
posts is known only once it is written, so a post to a private room from work asked in public is heard by
whoever hears that work. No screen draws it but the room's own: a room draws the posts written to it
(`LiveReply::posts`), and a conversation's record names the tool.

## Calls made together

The model can call `gather` with `calls: [{tool, input}, ...]` when independent
calls should all land in one model input. Harness runs each child as a call like any other,
beside the others, retaining their individual authorization, write identities and lost-answer
handling. It returns `results: [{tool, text, failed}, ...]` in input order only after
every child has an outcome, including refusals and failures. Successful writes are not
rolled back when another child fails: this is result batching, not an atomic transaction.
A gather of no calls is refused: small models send one to wait for calls they made before it,
which answer by themselves, so the refusal says that a turn ended with no call waits for them.
What came of a call that streams is how its stream ended, by whatever way it ends: what the service
said, or as a failure that it was refused, broke off, never started, was let go or was lost to an
update. A command that ran and exited with an error has not failed: its exit code is in its text. A
call with `detach: true` contributes the answer that it started, and its end is told by itself. The
gather is an open call until the last of them ended, so one that may take hours belongs outside it.
Meanwhile the conversation rests as it does beside a stream (`gather::no_call_runs`): a message or a
stream's note is asked at once in `sync` too, and begins a new turn, no room shows the agent at one,
and an idle compaction comes when it is due. `LetGo` of the gather's call ends each stream it waits
for, and of one stream's watch that one alone. Where the reply that made the gather was taken back,
or its conversation closed, each end is told as a message instead. A restarted parent suppresses the
batch result and prevents children that have not started from running; already-issued writes keep
their ordinary lost-answer semantics. Ordinary calls no longer open a timed or one-block result
window. The old `Settle`/`Settling` wire tags are retired; no timing window, booking or
compatibility route remains.
A gather is a result, which asks once the whole of it is in, unless its turn ends with every call it
holds and none of them says more than that it applied. A gather in a gather is a call like any other.

Read children retain their result blobs and snapshot heights. A completed batch containing
reads is projected through the same `$reads` worker into one blob-backed aggregate;
the recording frame does not decode the child payloads.
If projection itself fails, the failed aggregate still contains every completed outcome;
read outcomes identify their held `blob` and `read_at`, alongside the projection `error`,
rather than rerunning child tools or silently discarding successful siblings.

Chat reads harness's sanitized projection (`Marks`) for the chat input's place and
any forming public `post` destination. Rows are identified by conversation, not
agent, and report preparing, retrying, answering, tools or stopped from the existing loop and call state. Only a public
`post` contributes answer text; model text, thinking, tool arguments and results are not included.
Within a permanent binding, a heard notice supplies its display destination;
held inputs change that destination only when consumed. The queries accept page limits and cursors.
Where a `post` goes is settled by the start of its input: once its
`at` and `reply_to` are whole, or its text begins, harness files the call's place once in
`post-place/` (none when text came first), and keeps it until the call ends; the draft's text
is read only for the answer `PostedWork` and `Drafts` show, never to find its place. Calls keep a private execution position under their existing identity so a completed or restarted newer call cannot revive an older answer; public CallRow bytes remain unchanged.
A conversation with a permanent binding publishes activity within that binding, and every
conversation, bound or not, also publishes it at the exact input place that starts its turn,
where its answer goes: a direct room, a place its bound resource covers or a page's block as
much as any other. Where harness posts a conversation's text, the words being written show where
they will be posted, also in a thread under a top-level message that asked. Input with no place cannot establish this origin, and
consuming input from a different place clears the active origin rather than moving its work. Incidental reactions
and tool destinations never grant visibility in another room. A continuation, including a notice
of an output limit, keeps the place of the unread input it accompanies, otherwise the active
origin. A held wake cannot revive an origin that later input has cleared. The same place shows
where the agent stopped after a second cut.
A settled
turn discards its projected tool history, including while work it started goes on.
An unread tool-result continuation is still the same turn, including while gathering
its next model request; its destination and tool outcomes remain visible.

## When a turn rests, and an agent's own folder

A settled turn clears its activity row, while actual waiting (work under way or an open stream),
scheduled retry and terminal failure remain visible until the owning lifecycle changes. A reply that starts over (`seq` back at 0) takes
back what its calls showed or posted (the message is deleted, the reaction removed), and
says so in a notice; a call that had not run yet never runs, and a call of another tool
that already ran is named in a notice, since what it did stays. A reply that breaks or
fails leaves nothing of a call still forming; calls already whole keep their
results, recorded after the part of the turn that was whole. A refused write,
provisional or final, is the call's failed result. A reply the service sends whole (a
refusal such as a 429) is read whole. Only the program bound to the egress role may send
`Streamed`, and only for a thread waiting on its model. While no key serves any
service the call may go to, a thread tells itself so and does not ask the model. Each
tool call is a run of harness's own, `RunCall`. A read begins at once, since it is answered as the block
ends and a run booked behind that would cost every step a block; any other is booked
with the scheduler for the end of the block it starts in (`When::ThisBlock`, or the next block beside a
scheduler that does not know it; a call of a reply read whole starts when the reply is recorded). No
egress request and no member node is involved, so egress carries only real external I/O (model calls and HTTP services). The
run performs the call only while the call is still the one booked (in flight, with the same
`made` height) once the files it reads are taken, a gather's with those its calls read, so a run a
recovery's rerun left behind does nothing. A call taken back before it did anything is waited for no
more from then on, and what still runs for it does nothing; a
booking the scheduler refuses runs the call in the block that started it. An agent cancels a
run it booked (`Unbook`) until it starts: one still waiting for the answer of what it sent is
refused, since what it sent went out. A run that is refused says why to whatever waited on it
(`### What one run does`). When
it runs, harness runs the call: the steps of a tool file, a program's own among them, a read of the
identity role as a query, a search or read of the thread's own transcript, a post as a call made as the
agent, or any program's own op or query through
four tools that read the program's borsh schema (its `Op`, `Query` and `Reply`, and
what each op returns, which founding packs as the `ducktape.schema` section of its code,
found through the programs role, which also finds a renamed program by the id it had
before: a tool file or a call naming that id reads the code its new id runs): `network_schema` gives the program's shapes as JSON
(all of them at once with, under `does`, the first sentence each op and query says of itself, since a shape alone does not say what it does)
(an op or a query that does not read as its program's is refused with why, what it does and the example its
program declares, one that came as a string of broken JSON with where it broke,
unless the object is whole in it with only closing brackets left over: that one is read),
`network_query` writes a query from JSON, asks it and reads the reply back to JSON (a
program other than harness is asked through `$reads` itself, so harness is not on that
query's stack and the program may ask harness in turn; harness's `Replied` then reads the
held reply back off the block path; every query harness asks for an agent names that agent, so the
program answers what it may read: harness's own reads by a trait, and a query of any program, a tool's
or a named tool's, in the SDK's `reads_for`
envelope where the program's schema declares it, else bare; that schema is read once a question, by
whoever writes the query, and handed on, since to read one is dear and a search asks a program six times), and
`network_call` writes an op from JSON, sends it as the agent and reads what it returns
back to JSON where the schema names its type (an output, or a query's answer, that does not
read so answers `unread`, why, with its `len` and `sha256`, never the bytes themselves; a refusal
that names the agent's own account says it is the agent's, `told_which_is_it`, and one whose sentence
says who signs the op (`Env::ask_to_sign`) ends with the approvals request that asks them,
`tools::sign`, ready to send: the voters or whoever asked the agent (the person it still owes an
answer, else the one who gave it the turn) are its signers where the sentence says so, and bytes that
are text stand as that text; where a signer entrusted the agent with that op, the op is written out as
identity's `ActAs` instead, and a vote as valset's `Propose`, `tools::entrusted`, and an `ActAs` reads
back what each op it sent answered), and `network_encode` writes an op from JSON
the same way and answers its bytes as hex without sending it, beside the program and the op they
are, so the answers of two calls are told apart, and says that nobody is asked by it; given
`payload`, such bytes, it answers the op they are. An op that carries another program's op as bytes
(an approvals ask's payload, a validators' vote's role op) takes that op as JSON in their place
(`tools::inner_op`): where the codec finds JSON for a field declared as bytes, the one text beside it
that names a program that runs, or a role one fills, says whose op it is, that program's live schema
writes it, and `holds` in the answer names each op so written. A reply of `network_query` stays as its
program shapes it, and `holds` beside it reads each op it holds as bytes the same way
(`inner_op::held`), so what a request or a vote does is seen by whoever reads it. Each write, a named tool's or
`network_call`'s, is a call made as the agent and sent by harness, which the program
allows where it allows the agent's account or harness (in `files`, any path no guard
covers, and a guarded path whose policy admits the agent or
harness; not its configuration file, which harness-view proposes at
`/shared/agents/<name>/agent.md`, makes, and then guards for its manager's account alone).
A call whose thread closed, or whose agent no longer runs here (its script was taken back, or it is not
active), does not run.

## When the model is asked again

By default (`tool_continuation = "async"`), harness asks the model again as soon as a
result, a refusal or a message arrives, while other calls may still be outstanding;
with `tool_continuation = "sync"` it waits for every outstanding call to finish, fail or
be refused before another model request, unless a message that gives the agent the turn (one it
owes an answer) is unread: that one is asked at once, and the calls still open go on being waited
for after it. An encrypted conversation waits so whatever the settings say, since the text its turn
ends on is its one answer. A call whose result is in before the next model
request is answered in place by that result, with no acknowledgement; a call still open is
acknowledged and its result follows as a separate input. The acknowledgement only pairs the
call in the transcript: in neither mode does it ask the model by itself. Neither does the answer
of a call that only started something, a stream that opened, nor that of an op the turn ends with
(`ends_turn`) which says only that it applied; an op of the same reply that doesn't say it asks, whatever
the last call says, since it may have run before the reply reached that call. It enters the
transcript in its call's place, and the turn rests until something with news in it arrives: a note
of the stream (but one of how a run goes on, "Running on a compute machine"), its end, another
call's result, a message, a handed text. Nothing
that arrives is held back for a stream still open, in `sync` too: the answer that it started ends
the call, and a `gather` that waits for streams alone holds nothing back either. A stream that did
not open answers with its failure, which is a result and asks. So does the first answer of an op
whose work goes on: it says what the op did, and that how it ends comes by itself. `calls.rs` marks
an answer that asks nothing (`RESTS`)
until it enters the transcript, where `turns.rs`'s `append`, the one place that makes the model
due, reads the mark. A stream counts as listened to from the block it is registered in, so a
conversation resting on one is never told that nothing is left to wake it; one that cannot be sent
as that block ends, when harness asks for it, ends there as `not-started`. A tool's schema offers
`detach: true`. On a result call it acknowledges the call at once and leaves it out of the `sync`
wait; under `async` no call waits for another, so it changes nothing there. On a call that only
starts something it asks the model again as soon as that has started, for an agent that goes on
with other work beside it. A nil tool (`post`, `chat_react`,
`thread_topic`, `files_remove`, `files_move`, `forge_change_comment`,
`forge_change_close`, `schedule_cancel`, or a tool file with
`answer = "nil"`) is answered at once with a fixed text in both modes, never holds the wait,
and says nothing more unless it fails; its failure arrives as an input. A nil tool's fixed
answer is input like any result, so a turn of nil tools alone asks the model again at once,
unless the last of its calls to say whether the turn ends (`ends_turn`) says that it does: it ends there
(it records as settled) and the model is asked again only when a result, a failure or a message
arrives. A result, a notice or a harness line arriving
during tool work never bypasses that wait; only a message the agent owes an answer does. Recovery records real terminal outcomes before releasing it; a
pending call is not silently marked completed. Input that arrives while the loop runs is
held and follows the results. A person's message among it does not wait for the whole reply: the
reply ends at its next whole tool call (`src/room_for_a_person.rs`), the turn
keeps its whole blocks, whose calls run, a notice tells the model that the rest was not done, and it
is asked with the message at once. Whoever writes the reply ends it, asking harness at each whole call
whether it had enough (the `asker` trait), and lets nobody read a word of what follows that call before
it knows. So an answer somebody already reads as it is written is always finished, whatever they
write meanwhile. A model program built before that trait asks nothing, and its replies go to their end.
The turn's usage counts the tokens reported until then. Behind a turn the model paused (`pause_turn`, mid server
tool), input waits until the continuation is answered, as the continuation goes on from the
paused turn's last block. Behind an input the model refused, which is asked again, it waits
until that one is answered or given up (`## A model call that fails`). A paused turn whose
continuation is given up keeps no server
tool's use that no result answers (a turn left with nothing else is a notice), so the
input behind it is sent with nothing dangling ahead of it.

## An agent whose turns are whole

An agent made elsewhere, such as a coding agent on somebody's computer, brings a loop of its own: it keeps the
conversation, decides its steps, runs its own tools, and says when it is done. harness still runs it as an agent of this
network, and what differs is in `src/whole_turns.rs`. Whether an agent is such a one, the program that answers its
provider says (`Turns::Whole`, by the `harness-provider` trait); no setting and no product's name does, so nobody turns it off by
editing a file.

- **One talk per conversation.** As for any agent, the current conversation hears messages in rooms, direct rooms,
  threads and comments unless another conversation has the place. `single_conversation` applies as usual. The name
  the provider gets (`cache_key`) is `everywhere` for the original shared talk and the opening place for a bound
  one. Opening that place again, including by `Renew`, resumes its talk. Closing the shared conversation lets the
  next message resume its talk. `NewThread`, `ForkThread` and `Renew` of the single conversation instead start a
  distinct session (`everywhere/<first conversation>`). A fork can carry network records, not the provider's memory.
- **Moving old discussions.** `conversations::shared_talks_page` walks the open conversations once. It recognises
  the old automatic binding by the first message in the opening block, after any room rules, at exactly the place
  opened. A manual opening in that very block with the same first message left the same record. It leaves work,
  talks a program keeps separate and bindings with additional places alone. A turn in progress may finish; its
  heir gets the work under way and what still needs an answer.
- **It is told what is new, and once** (`whole-turns-told/`): what was said to it and results that came late. The
  tools go whole each time. harness summarizes nothing of it.
- **A talk keeps the system prompt it began with.** That goes whole with each turn, word for word the same, and what
  changed of it since is told beside the next message, as any agent's conversation is told (`src/kept_system.rs`): some
  agents add a changed prompt to the one they have, so that every edit and every program that is Set would stand in the
  talk once more in full. A change alone starts no turn. A talk that is not known begins with the prompt as it is now,
  and so does the next conversation at the place of one that closed.
- **What was said before.** The shared talk gets the network record of a discussion the first time it hears from
  there. A direct room counts as one discussion, a thread as one, and a comment under a paragraph without threads
  belongs to that paragraph. `canonical-talks/` keeps the talk's name and the last 50 places heard. If a session
  is gone (`knows_the_talk` false), harness tells the agent the room rules and records again, sharing 120,000 bytes
  among the places. A bound talk gets its opening place and the others bound to it. When the agent has lost a talk
  it spoke in, it is told to say so in its first line.
- **Its calls run while it goes on.** A `tool_use` runs as its block ends, as any agent's. The result is handed to the
  turn (`Returned`). Once the turn says that its agent took it (the wire's `had`), it is in the transcript and told no
  more (`whole-turns-had/`). Every other one is told with what comes next, a post's too: a turn may end between the
  two, and an agent that never hears that something was done does it again.
- **It is written down while it goes on** (`src/turn_pages.rs`), since a turn may take hundreds of steps and one run
  takes in only so much ("What one run does"). As it takes a step and its reply is over a page (50 blocks, or 64 KB of text),
  all before the step its agent is at becomes a turn in the transcript, which stops at `pause` and counts no usage, and
  the reply goes on with the rest. So it reads like an agent asked reply by reply, and the run that takes in the end
  takes in no more than a page.
  - The thoughts and words that lead up to a step go with that step. So what stands behind the last step, which may be
    the answer, is in no page before the turn ends.
  - A page ends where no step of the agent's own runs, so that a step and its result stand together, and not right
    behind a post, whose next part may follow it. Where no such place comes within a second page, as beside a command
    left in the background, it ends at a step all the same.
  - Behind a page stands what came of each call whose result the agent took by then. Any other call has its receipt
    there, and what comes of it stands behind the page in whose time the agent takes it, or is told with the next turn.
  - `whole-turns-before/` keeps how many blocks stand in pages, so that a call keeps its place in the turn
    (`whole-turns-had/`, the calls that run), in which page the newest words stand, and which calls there posted the
    answer.
  - What the turn used is said as it ends and stands with its last words. So the details of a post made in an earlier
    page name no model and no usage.
- **It waits for a call as `tool_continuation` says.** Its own loop waits for every call it makes, and many such agents
  make one after another, so harness says as a call starts that the turn may go on without it (`Returned` with no result):
  of each under `async`, and under `sync` of one with `detach: true` alone. It says so of no nil tool and of none that
  only starts something, whose answer is there at once. Whoever does the turn still hands over a result that is there
  within a few seconds, and lets go of the others. What comes of one it was let go of is told to it in the same turn:
  while it works, where it can hear then, and otherwise once it has nothing left to say. Which calls it goes on without
  the turn says (the wire's `under_way`), since whoever does the turn may let go of one by itself, as acp does after 45
  seconds.
- **It stays open for what its calls bring.** An agent that has nothing left to say while calls of its still run is not
  done, and what it writes once it is told is part of the same answer. harness is asked whether such a turn may end all
  the same (the `asker` trait's `Enough`). It may once a message or any other news waits for the agent, which then hears
  that first, and once the calls that still run all had `detach: true`. The results come with a later turn then.
- **A turn that ends its own work goes on to its end.** An agent that sets its task done closes the conversation it is
  at from within the turn. What the turn used is said as it ends and nowhere before, so it is not withdrawn
  (`under_way::is_its_own_doing`): the calls it makes from there on are refused, it may end with calls still out, since
  the closed conversation hears nothing they bring, and what it used counts as any turn's. Closed by anyone else, it is
  withdrawn. An agent has one session of a talk, so where another conversation goes on with the talk meanwhile, the turn
  is withdrawn then (`whole_turns::lost_its_talk`).
- **It says when a talk is over** (`docs/harness-wire.md`, "A talk that is over"), since whoever does the turns may keep
  the agent open between them, and ends it then. That is as the conversation closes, unless its heir goes on with the
  same talk, as at a place that is opened again.
- **A turn that has begun is not asked for again.** Its first event says so. Whatever breaks after, what was
  said stands in the transcript, and the message is asked once more only if nothing answered it.
- **A turn that broke off through nothing its agent did** (the wire's `pause`), as where its computer takes a new
  core, is asked on once (`whole-turns-asked-on/`): the text it ended on is not posted, the words
  before it stand on, and the agent hears that it was broken off and goes on from there. The two are one piece of work with one answer, so where a post of
  the first had answered already, the text of the second goes nowhere. Where the agent had not done a thing yet, it
  hears its message again too, which may never have reached it. One that breaks off again is over, and its last words
  say so.
- **A person's message** ends the turn once no step of its runs and at least one was taken, or a call was answered, be it
  that it goes on; the next turn starts with the message, and with word that nothing written in the one before was posted.
  Where that is, whoever does the turn knows and not harness, which hears of a step once it lands: it asks there (the
  `asker` trait's `Interrupts`, `src/room_for_a_person.rs`), has its agent stop, and ends the turn itself, at the wire's
  `tool_use`. So what the turn used until then is counted as any turn's, which only its end says. A step is not cut
  in two: to stop at once, close the conversation. Nor are words somebody may be reading (`unsettled-words/`): an answer that
  stands in its place as it is written goes on to its end and is posted, and the message is answered after it.
- **The text its turn ends on is its answer**, posted as a light agent's is ("A light agent's text"). Where a person
  wrote behind it before its first words came, the turn ends there too, with those words, which nobody has seen, and the
  next one answers all of it. The text is what the turn wrote since it began its last step or call. A step may end behind those
  words, such as a command the agent left running, and takes nothing away from them. Words a step follows were a note
  on the work and no answer: they are not posted, and stay drafted until others take their place ("A light agent's
  text").
  The instruction after the network's own words says which rule to follow when those words ask every
  agent to call `post` with `owed`. For this reply, write the answer and stop. Harness chooses the
  thread, moves a late reply above a buried thread and settles the messages that were waiting for
  that same reply when it asked. An agent with `post` can use it for another thread or place. Its
  tool description and the `owed` field on `post` and `network_call` say so too. Unlike a light agent
  asked reply by reply, a whole turn can answer with a post of its own: even an acknowledgement there
  can settle what was owed, leaving no message for its final text to answer.
- **The text of a turn that answers no message** goes where the work began (`src/light.rs`). Harness notes the
  place as it asks, and keeps it with the turn that made a call or the entry that booked a run. A result can then
  return to that thread even after somebody asked something elsewhere. A mention in the text of a document names
  where to post, even without a message number. A post the turn made there itself takes the place of its final text.
- **What its context holds, and how much fits,** is what the agent last said (the wire's `Over.context`,
  `whole-turns-fits/`). A turn's usage sums every model call the turn took, so it measures nothing here: where the agent
  says nothing of its context, none is shown.
- **A turn its computer has not taken** is on its way (`TurnNow.is_on_its_way`), which a reader says in place of
  `thinking…`: it lasts a moment where the computer is on, and as long as the computer is off. Where one computer alone
  may take it, the reader says which: the program that takes the turns names it as it answers `Waiting`, harness
  asks identity what it is called, and `TurnNow.computer` holds that. No AI account is waited for meanwhile, so
  `WaitsOnProvider` leaves it out.

**What harness never sends for it.** An agent reads what strangers write, and this one works where nobody here looks. So
beside its `tools`, which its file could be made to lengthen, some ops are refused wherever they stand (a tool, a tool
file, a gather, a booked run, a stream): those of a program that starts something on a computer, which halo's grants
tell (`process`, `confined`, `shell`, `screen`, `input`, `command`), so a program added later is held too; those of
identity; and those of harness but the ones of its own waiting (`Book`, `BookAt`, `Unbook`, `NoteToSelf`, `Answered`, and `Bind` of a
conversation of its own, so that the review of a change it opened reaches the talk that wrote it). It can still ask
another agent for any of it, who answers whom its own manager says.

## The context window

A thread follows the model's
context window: harness learns the window from the models endpoint, counts the tokens
each answer reports (a reply whose server tools ran it in several passes counts its last
pass, which `usage.iterations` reports under the compaction beta every turn sends, and
which the harness wire's reply carries as `context`), and when that count reaches the
agent's `compact_at`, or the next answer would not fit, or the model says the request
was too long, or it has 200k tokens or more and the account that holds it gives way to another (`takes` names another
first), which would store anew all it is sent (a summary leaves about half as many, so for a shorter conversation it
saves too little for what it loses), it has the model summarize the thread so far in its wire (Anthropic's
compaction of its turn's own request, tools and all, so it reads the context its turns cached;
Codex's with no tools) and sends that summary in place of the messages it covers; a summary frame
names the wire that wrote it, and another wire is handed only its text, as every reader is of one that
covers a tool change, since the tools sent after it hold that change. A conversation due to compact
folds into that summary, or, where none can be made, into a note. A summary asks for
streamed delivery and is answered in one event, the completed summary, which harness
commits after the stream ends successfully. A
summary the model refuses (its failure is of model-wire's class `refused`, or the request is too long or
too large with nothing left to take out of it) would be refused again for the same words, so harness
(`src/unsummarized.rs`) leaves the frames it would have covered out of the context: a harness summary frame stands in
their place whose words name those frames and say to look in the transcript before relying on them, a
notice says why, the manager is told as for a final error, and the turn is asked from there. The
summary that stood before stays in front of the note, and a second refusal widens the note that stands
(`unsummarized/` keeps where it began) and adds no other. An idle compaction and a model
change have no need to shrink the context, so a refusal leaves nothing out there: the first is passed over
with a notice, no error (one its earlier asks left listed goes too), until a later turn runs, and the second is a failed change. A summary no answer came for (cut, broken,
unreadable, or a failure of any other class, an unpaid account's and a timeout's among them) says nothing of the words and leaves nothing out. A call that ended
with no answer (cut, lost, unreached) is asked again on the path a turn's is (`resume::again`). So is one
whose stream failed or can't be read, unless a turn can go on without it: where the context only reached
`compact_at` and the next answer still fits, a notice says why, that one turn is asked uncompacted, and the
summary is asked again before the turn after it. One the provider turned down for good, with no such turn, leaves
the conversation idle with a final error, and the next input compacts again; it is not treated
as a context overflow. Nor does a person wait behind a summary the next answer does
not need: while a person's answer is on its way and can still be given where they asked
(`owed::a_persons_answer_is_on_its_way`), one due by `compact_at` or by its account giving way alone is passed over, and it is
made at the first step where none is, or as the conversation rests, below. An answer is on its way from
when the conversation hears the message, or is asked for it once more, until a turn that read it ends.
What such a turn left is owed an answer still, but holds no summary back: an agent may well judge that
no words are wanted, and one whose work never lets it rest would carry that record, and its whole
context, for good. Nor is an answer on its way to a
message that is gone or that the agent reads no more, nor at a place that takes no posts by now (a
page removed, a task finished, a room archived) or whose program does not answer. The text of either names what the provider said of a refusal
(its `stop_details`, as for a refused turn) and the provider's request id
(`request-id`, `x-request-id`) when the answer carries one. A summary refused with HTTP 429/5xx or a
retryable egress failure keeps the model-call retry path. Only an actual overflow
retries a smaller settled prefix.
A summary ends after an input, never between a tool call and its result, nor between a server tool's
use and a result the API sends in a later turn, however the results of the calls beside it came
in: the cut reads which server tool uses a request keeps from `pairing`, which also writes the
request. A read tool's result answers its call as any result does. A thread due to compact with nothing settled since its last summary says so
once in a notice and compacts at the next settled input. Anthropic caches every
breakpoint for an hour (`ttl: 1h`), so a wait shorter than that wakes on a warm cache. A
conversation that ends a pass idle (no turn, unseen or held input, nor an open call but a `gather` that
waits for streams alone) that work under way, a
watched stream, its place or being its agent's current conversation will wake, with a context
of at least 100k tokens and no failed ask unresolved, books a check for the moment 5 minutes before its
provider's cache expires after its last model call (Anthropic's `ttl: 1h`; OpenAI's 30-minute
minimum lifetime); if it is still idle then, it compacts, so
the summary reads the context from the cache, and the wake that ends the wait caches the summary
instead of rewriting the whole context. Where the account that answered it last takes no more by then, the
summary would have another read the whole context anew, so the conversation is left as it is. Any
input first runs a turn, which refreshes the cache, and the check moves to the new expiry. A
compaction once due stays due until its summary lands, it gives up, the model changes or the
conversation closes, so one whose call is withdrawn or lost, or whose request the model
refused for its length, its size or its images, is asked again, ahead of input that came
meanwhile. One that fails with such input waiting says why in a notice and the input is asked
uncompacted; with none waiting it is asked again, or gives up, as any step does. One with nothing settled to cover
just ends. A server tool use that a later turn or input
leaves unanswered is left out of requests, with the reasoning it leaves last and with its turn where
that held nothing else, and no longer holds a summary back; if the API finds the summary request
itself too long, the next one covers less. When nothing the model already answered is
left to summarize and the request is still too long, harness leaves the largest new
input out of the model's view, one at a time, and puts a note in its place naming its
frame and size. The transcript keeps every frame whole, and the model reaches it, but for what it refused, with
`thread_search` (a literal string, over the whole thread or one frame, a page of matching
lines at a time: each line, a long one cut from its first match, its frame, line number and
offsets; what these two answered before is passed over) and `thread_read` (a frame, whole or a byte
range), so neither a left-out input nor what a summary or a note covers is lost to it. A failed
model call is told to the thread as a notice and not repeated until new input arrives.

## What will wake a conversation

`Query::Wakes { thread }` lists what will wake a conversation again (an unseen input harness
will ask the model with, a turn, open tool calls, a model call in flight, a retry, an explicit gather, work under way,
a streamed tool call, a booked run); none means nothing will. `WokenBy { thread, page }` answers the
same a page at a time, as `HeldInputs` and `WithheldFrames` do what `Held` and `Withheld` answer whole:
those three stay for readers from before the pages. `Holds { thread, page }` answers it for whoever wants to know what
the conversation sits on and not only that it will wake (`src/holds.rs`): the answers it owes first, then each command
in its tool's words, each piece of work under way, each agent it handed a turn, and each booked run with the words it
left itself, all read from the rows that keep them. A reader outside a private conversation sees
that a call is running or a run is booked, without the tool's words or the note. A compute run or a workspace
call is judged by its own program alone: harness sets it no deadline and never ends it, and
the run that awaits it hears how it ended (passed, failed, cancelled, expired or its node
lost). Once a harness update cut that run off, a compute run's events still bring its end, since
compute tells every end on them; a workspace call is waited on again with workspace's `Rejoin`,
so its end reaches the call however it comes, and one workspace no longer holds is told cut. An egress
stream whose listening run a harness update cut off is still heard through its events; once
egress no longer holds its stream (checked as new code picks the conversation up and at the stream's
deadline, never by the deadline alone), harness ends it with a notice that its end went
unheard and how to read its result.

## Work that goes on after its answer

**Every op an agent sends reports back by itself.** A program answers a call once, and says at that
answer whether the work goes on (awaits' `Later`); it says how the work ended with one `End`. Before
harness sends an agent's op, from a tool call, a command under one or a booked run, it asks awaits
to bring that call's end (`Hold`) to `Op::Brought`, whose `Waiter` names what sent it
(`src/under_way.rs`). Harness reads neither the program nor the op, so work of a program written
tomorrow reports back with no change here. A first answer that is the end is the call's result, and
nothing follows it. One after which the work goes on is answered with `under_way`, which says so,
and is kept as a row of the conversation (`under-way/`, `under-way-in/`; `Query::UnderWay`,
`UnderWayOf` an agent, and `Wakes` lists it) until its end comes as one `WorkEnded` notice: the
work's own `duck://` address, whether it is done, failed or withdrawn, and the program's one
sentence. An op that carries one of another program beside whose it is, as crosspond's `Send` does,
runs that one: harness reads it before the op goes out, keeps it until the end (`under-way-runs/`),
and reads what the end brings as its answer, by that program's live schema. The op of a command is
answered to the command alone, whose script reads that answer, so its end is all the conversation
hears of it. An end that comes while that command still runs is kept
in the conversation and asks the model nothing (`watches::streams`): the command's own end does, and
the two are read together. Harness polls and rereads nothing: which calls are open is awaits' to
know, and what the work is, its program's.

Harness's own code changes under calls still out. A call whose run went with the old code
(`resume.rs`) is asked of awaits once: one awaits still holds is answered in place when its answer
comes, as `CallCame::Answer` of the same op, and one it holds no more is told lost. What reports to a
conversation that has closed reaches its heir, which takes over what is under way as it opens. A
conversation that takes a closed one's place is its heir: for a canonical one, the next canonical
(`NewThread`, `ForkThread`, or the fresh one an input opens after a `Close`); for a bound one, the one
`Renew` opens there, else the next `OpenThread` or `Bind` at its place. With no heir an end or a booked
run's report goes to the agent's current conversation, and is a notice on the closed one only where
the agent has none open. `Wakes` lists a pending booked run under the open conversation its report
will reach, following closed predecessors through their heirs, not under them.

An agent waits for nothing by asking harness: there is no op, tool or row for it. What someone else
started is waited for by the program that keeps the agent's work (task `Await`), and work due
later is an op booked for it, for a block (`Book`) or a moment of the block clock (`BookAt`, whose
moment `BookedFor` says until it ran). `NoteToSelf` answers its own text, so booked it is how an
agent wakes itself with words of its own. Until this, agents armed waits, each kept here and most
backed by an alarm in wake. The upgrade walk `waits cleared` (`src/waits.rs`) tells each open
conversation that had some once, in one `WaitsGone` notice, how each thing it waited for stands now
or that it is no longer watched, and removes every row of them. It runs before every walk but one,
since until it has told them a wait never fires and its agent goes on waiting. The one before it,
`calls shown before their input was whole` (`src/earlier_calls.rs`), is a single page and has to run
in the block of the landing, so the waits are told at harness's next turn in the network's one line of
walks: the block after, or later where other programs' walks stand in it. A run that is refused is not
booked again and keeps every later walk from starting, so this one sends nothing another program would
refuse: nothing as an agent that is suspended or revoked, and no end of a watch on a room that
nobody knows. Such a watch wakes no one.
wake went with them: what a network that still runs it tells of an alarm wakes no conversation.

## What reaches a closed conversation

An agent's late word goes where people look (`buried.rs`). A chat thread is buried **10 minutes** after
any person last wrote there, or after the opening post if no person wrote. Messages elsewhere in the
room make no difference. Neither notices, deleted replies nor agents' replies restart the ten minutes.
Harness compares the block time as it sends the post, not when a draft appeared. Send the parts of
one answer to the same thread in consecutive calls in one model reply. If the first part lands in time,
the rest can follow it there across the ten minutes. Another call in between, even in an agent that
works through many calls in one reply, breaks that sequence, and so does a first part sent inside a
`gather`, which may hold work of its own. An agent's “on it” before it starts work
thus buys no time for the result. Harness reads the call behind a post from `POST_ORIGINS`, its frame
and position from `CALL_POSITIONS` and any intervening blocks from the reply, finished or still forming.

Outside chat, a thread or a part of a resource such as a page's block is buried once `NEWER_POSTS` (5)
posts started at the resource's top level since a person last wrote there, or since the thread opened
where none did. Automatic notices, replies and deleted posts start nothing.

In either case harness checks an agent's `Post`, `PostText` and `Notify` just before sending, even
for a booked post. If the thread is buried, harness refuses the post and says what to do instead:
post at the top level with the thread's link. A link to a thread of that resource carries it on only
if the thread was buried when the top-level post landed. It answers what the agent owed
in it and takes the turn a tag gave there. A post with no tag hands back each turn it took so, in
every thread it links and at its own place, and each conversation that waited on one hears it once.
One with a tag passes the turn on in all of them, as a tag does in one, and each agent it tags hears it
in the conversation that hears the thread. The link is all that says so,
to the reader and to harness alike. Where the thread was the agent's to answer (it owes there, was handed a turn
there, or the message over it went to it), such a post makes it the thread's last answerer, so what is written there
next reaches it; any other link may only cite, and leaves the answerer as it was. An edit, a reaction and harness's own `ended-unanswered` notice land in the thread as before,
and a person writes anywhere. harness judges what it sends for an agent by a call or a booking, not what
a key of the agent's signs elsewhere (`connect`) nor, but for whose words they are ("One voice in a room"),
what a command on a computer sends (`carried.rs`).

## Answers owed

A message that passes an agent its turn is owed an answer where it was said, and harness records
it (`records/`): one record for the agent, held by the conversation that heard it, or for an agent
harness doesn't run by one it keeps itself (`### Turns of an agent harness doesn't run`). A notice, a
sealed place, one that takes no posts or one the agent does not read holds none, since the agent
could never answer there.
harness shows the record's id as the conversation hears the message (`heard owed=N …`). Any post of the agent answers by where it is: in the message's
thread (the one a top-level message opens included), or at the room's top level for a message said
there, it closes every record of the agent at that place up to that post; a place with no threads
is answered in place. A notice whose status is `Running` says that the work goes on, so it answers
nothing: the records stay open, and the turn an agent handed it stays handed. One in which harness says, as the
agent, that a message gets no answer (the model refused it, its turn ended without one, or the agent hears nothing
of its author) is about that message alone: the agent's other records there stay open, and it hands the turn back
only to an agent that waits for none of them. A post at the top level that links a buried thread answers there too. Words
another conversation wrote for this one to say are such a record too, which only a post that names them closes
("One voice in a room"). In a thread that belongs to another
conversation of the agent, either answers only what the one that wrote it owes, and hands a turn back
only to an agent whose question that one held.
`Answered { at, seq }`, sent as the agent, closes them the same way without
a post. One that closes no record and ends no handoff is refused, naming the records that stand in that
resource (`owed::owes_nothing`): an address one part off would else read as answered while its record stands.
A `post` or `network_call` naming records in `owed` closes those its post answers. A post in another
conversation than the message's (another room, page or task) is for whoever reads that one: it is sent and the
record stands, so the turn's end asks for the answer where it was asked. A post beside the thread in the
message's own conversation is refused whole, nothing sent, naming the thread to answer in, or where that is
buried the top level with its link. An op that posts nothing answers nobody, so records it names in `owed` stand
too: it is sent, and its result says so (`still_owed`, `owed::left`). What an op of the agent's does (says something
at a place, takes it back, sets something of whoever sends it, asks somebody to sign) harness reads itself where the
op is sealed by the trait `messaging`, and else asks the program it goes to by the trait `deeds`
(`src/tools/deeds.rs`), so it knows the ops of no program by their names. The result of a `network_call` whose op names no
account and so sets its sender's own (`set_for`: whom it blocks, what it hears or saves, its seat in a room, its default
policy) says, while a person who wrote here waits for an answer, that it set the agent's and not that person's
(`sent_by`): blocking someone for them would block them for the agent alone. One that has an account listen says which
agent is given a message there that tags nobody (`heard_by`), since that is one of them and not each. `Owed { agent, page }`
pages an agent's open records, those of an agent harness doesn't run included. `OpenWork` bound to a place moves the opener's records there to
the work conversation, `Bind` to a place another conversation has moves that one's there and says the
messages again (`owed::passed_on`), and a `Hand` sent with records named in `owed` moves them to the
conversation it hands to; each answers them from then on. When a conversation's turn ends (nothing asking, no call open,
nothing due, no failure unresolved, not closed or external) with a record it holds still open and
nothing to move it again (no wake; a run booked for later is none for a person's message, since a
booking tells the person nothing), harness tells the
conversation once (`harness unanswered`, each record by its id, who and where), which starts a
turn; when it ends that way again, with no run booked either, harness posts an `ended-unanswered` notice as the agent where
the message was said, tells the manager once in the manager report, and lets the record go. An agent that was away
for days may owe any number: it is asked for the newest page of them, then, as those are answered or ended, for the
page before (`owed::looked_through`). Each that never came ends in a run of its own, so a room that refuses to hear of
one leaves the others to end. A conversation that carries
given work and whose turn ends the same way with nothing to wake it again (no wake; a tag that handed the turn to an agent
that still acts, whose answer comes back here, is a wake, `Wake::Handed`, read from `handed-by/`) is told once (`harness resting`, each
place it was given by `given=`), which starts a turn: it takes the work's next step, says what the
work waits on, or finishes it. Whether a piece of work waits on someone or something else is its own
program's to say, so harness first asks each program that gave it (the shared `link_standings`
query its interface names) and tells nothing where one answers that it waits. It is told again only
after it hears something new (a post, a heard input, or a notice of harness's other than this one and those that
tell what the conversation runs on, as each summary does again); a record still owed is asked
first. Nothing asks an agent whether it did all that its posts told of. harness once did, after a turn
that had only posted, and models came back to people over nothing, with a turn spent at each short answer.
harness reads all this but the records in a message it
sends itself as the turn ends (`Rested { thread }`, from
harness alone), so the posts the turn made, and the turn each one handed on, are heard first. A
record whose message is gone, or was said where the agent no longer reads (a page since filed in a
personal folder), is let go, and an agent that handed it that turn waits on it no more. One whose
place takes no posts by now is asked for once more like any other, since the agent may say it
somewhere else, and holds no summary back (`## The context window`).
When the conversation closes first, harness
hands what is still owed to the agent's live conversation for each place (a closed bound one's
place goes to the canonical one, a fresh one if none is open), as one heard input holding each
message's envelope as the agent first heard it, each with its id, the conversation that heard it,
who closed that and the block (`heard owed=N closed=C by="…" block=H …`); an agent not running
then gets them with its next input, a fork carries what its source held, and a record whose
message is gone, or no longer the agent's to read, is let go the same way.

### A light agent's text

An agent whose settings say `light` answers with the text its turn ends on. harness posts it by a `post`
call of its own, `answer-<frame>-<height>` for the newest frame the model was asked with and the height the
words came at (`answer-<frame>` for a reply that was not heard as it was written), so a restart, a refusal
and the facts kept of a post are as for any other. The transcript keeps the text as the model wrote it.
Text cut off at `max_tokens` is no answer, even in an encrypted talk. The next complete text goes
where the first was to go (see “A model call that fails”). Text beside a tool call is no answer,
nor what comes before a tool its provider ran. For a light agent
asked reply by reply, a post by a tool on the way leaves the message waiting for the text. For whole
turns a tool post can itself be the answer ("The text its turn ends on is its answer").

- **What it answers** is settled as the model is asked: the newest message that waits, and those whose
  answer goes to the same place, since everybody there reads the one text. The post closes these
  records and no other, for a message that came while the model wrote was not read.
- **Where it goes**: the message's own thread, or the top level with the thread's link once that is
  buried. What a person says at the top level of their direct room is answered there at the top level,
  as people talk.
- **A text a person wrote behind is held back**, unless somebody may have read some of it by then
  (`unsettled-words/` keeps the block its first words came in): that one is finished and posted. Where a person wrote
  to the agent at the place it goes and nobody could read a word of it, it is not posted. The agent is told
  that nobody has read it, and its next text answers all of it, so whoever writes twice reads one answer. A
  message has that once, so somebody who keeps writing is not left without a word. Another agent's message
  holds nothing back: it is answered next.
- **Until it is posted** the conversation is asked nothing more, since the message still looks open. A
  post that is refused is told to the model, which may write it once more. A second refusal is
  noted and starts no turn.
- **A text that is written again** goes where the first was to go (`writes-again/`), and the agent is told
  so: words meant for one room never end up in another, whoever wrote there meanwhile. What was heard
  elsewhere is answered after it.
- **What is left**: when the conversation comes to rest with messages that wait, harness puts one
  place's to it again as they were heard, in place of `harness unanswered`, which names tools it may not
  have. Each has that second chance once; then it ends as for any agent.

The text is drafted in its place while it is written (`Drafts`), from what the stream brings to the
chain. Until the turn is over nobody can tell it from a note on the work, since a step, a call or a post may
come behind any words, and only those the turn ends on are posted. So harness never says of such words that
the agent has said them (`src/unsettled.rs`, `unsettled-words/`):

- Each draft of them says `may_give_way`, and a reader shows it as words that are no message yet.
- Each stretch of words, up to the next step or call, is a message of its own
  (`harness-<conversation>-answer-<frame it was asked at>-<height its first words came at>`), so what a reader
  holds of one is never taken for the beginning of the next.
- Words that a step or a call came behind stand on: `Drafts` answers them and `PostFates` says that they form,
  until the next words, the answer or a post of the agent's own at that place stands there, or the agent is
  done. A person's message that ends the turn takes them away no more than a step does. So their place is
  never empty while the agent works, and nothing that looked like its answer is taken back.
- The words the turn ends on are posted under the id they were drafted with. Their draft may give way no more
  from the block they are posted by.

### Announced

harness announces each record at the subscriptions role, in the words of what was asked for
(`crates/app/subscriptions/README.md`) and in a run of its own in the next block (`owed::announce`), at
`@ducktape-industries/harness/owed/<agent>/<who>/<n>`. Where one post answers more than a page, the rest are told of a
page a block (`records-over/`), so an answer costs its writer no more however many it is to. `<who>` is `people` where a person of this network
waits for the answer, `linked` where an account of a linked network does, and `others` for the rest, such
as an agent, which hears from another only once the work is done. It is read from what never changes of an
account, so an answer is over at the address it was asked at: what a linked network's account is may be
learned only after it wrote.

| Kind | When | Settles |
|---|---|---|
| `asked` | the message is heard, and its answer owed | no |
| `ended` | the agent posted where it was said, or marked that no words are needed | yes, closed |
| `errored` | the turn ended twice without an answer, or the model refused what was asked | yes, closed |
| `withdrawn` | the message is gone or no longer the agent's to read, it was heard anew, which asks again, or an agent harness doesn't run closed the last conversation it kept itself | yes, closed |

So how long people wait for a first word from an agent shows here, whatever kept it: its provider's
account, its computer or the agent itself. What the agent then takes on is the task it opens. A record
that moves to another conversation says nothing: the same answer is still owed. The announcements name
no account and say neither who asked nor where, since a direct room's messages are its two people's
alone; `Owed` lists what stands. harness answers no `LinkEnds`, so no task waits on an answer by this
address: it waits on the message, with the agent named.

## A room's rules and the network's context

When a conversation hears its first message from a place it gets the rules of that place ahead of
it. A message it does not hear brings none. A conversation also gets the rules of the places it is
bound to as a turn begins, even with no message. That is how an agent given a task gets its rules
before it starts. A rule is something to read, not a message to answer. Changing it wakes nobody.

Each place answers `resource`'s `access` with `rules`, the text or the path of a file in files.
`keeps_to` says whose rules hold there too, as a task names the room it was opened in. An older
program has no such answer. Harness asks each place for its own rules, skips one that does not
answer and takes rules from another place only if everyone reads it. Harness puts a sentence over
those words that says where they hold, and that they win over that place's own where the two differ.
A conversation told rules that are no longer lent, because the place is gone, sealed or no longer
read by everyone, is told none.

A conversation hears a change or removal the next time it would get the rules, never the same
words again unless the file changed, the conversation was summarized or a provider lost its
session. A file that does not read is said so once, and its words follow once it reads. A path
naming no file is itself the rule text. `src/room_rules.rs` keeps what each conversation heard
by the place the rules came from.

The network's context (`SetContext { root }`, sent by
the validators' vote or an account holding harness's name, `programs_role::Query::Names`) is the files folder whose
`context.toml` lists `[[section]]`s, each a `name` with a `file` (its text) or a `folder` (an
entry per agent, `<account>.md`; an agent whose identity standing isn't active, suspended or
retired, is left out until it is resumed). It is a block of the system prompt, the last ahead of the
conversation's own words. Each model call asks the folder's tree and each entry's
standing, and reads what the context says only where the prompt was not made of just these
(`network-context-read` counts the readings, `prepared-context/` keeps the one a conversation's prompt was
made of and who was left out). `src/kept_system.rs` alone keeps what a conversation was told of it, as of
the rest of the prompt: one that is new, or summarized since, begins with every section,
one that goes on is told the lines that changed, and nothing wakes for it. A folder gone missing
leaves the last context read, and an agent with no entry of its own is asked to write one, save one whose settings say `light`.
Before the prompt carried it, each conversation was told it as an input. What an open one was told so
(`network-context-told/`) counts as told with its prompt (`src/context_told_before.rs`), so that it hears
none of it a second time.
An agent whose settings say `light` and whom `context.toml`'s `untold` names is told none of it
(`network_context::goes_without`). An `untold` that is neither a list of accounts nor `"light"` leaves nobody
out, so a slip in that line never takes the rules from the others; `Revise` refuses to write one.
An agent that writes a `context.toml`, in the network's folder or in one that is to become it, reads in the
write's answer which sections no agent is told (`network_context/written.rs`): one whose file isn't there, one that
names neither a file nor a folder, all of them while `SetContext` names another folder. So does one that writes a
file in the network's folder that no section names.

## Prompts, and revising them

Prompts are plain files. harness reads an agent's configuration, its opening files and the
network's context wherever the agent's script and `SetContext` point (a settings file is parsed once
for the file it is, and its row, `settings-of/`, leaves the prompt's words in the copy), and checks nothing about who
wrote them: who may write one is its files write list's to say, as for any file, and an agent
writes its own prompt with `files_write` where its list admits it. Any write reaches each
conversation that reads the file the same way, whoever made it: before its next turn as the lines
that changed (`kept_system.rs`), and whole after its next summary.
`Revise { path, source, reason, model_of }` is one way to write one: harness reads the source
message itself (as the sender reads it: `channel` is a chat room's id, or any other place's key,
`/<program> <kind> <id>`), the rule it is rewritten by (the context's `revise.md` whole, or harness's own
where the network keeps none, `src/prompts/revise.md`) and the file, asks the
model of `model_of` (else the sender) afresh, the rule its system prompt and none of the asking
conversation in it, and commits the answer's text before its `=== note ===` line as the new body,
the front matter byte for byte, as the sending agent on the snapshot it read (stale otherwise), so
the file's write list judges it; the commit names the source, the reason and the note, and Revise
answers the snapshot it read as `replaced`, and in `note`, below the model's, what the answer to a
`files_write` of that file would say of it. An agent harness runs sends Revise; a person, whom
harness can't act as, writes with files. A Revise of a file not there yet writes it new from an
empty text.

## Summaries

A thread is summarized with one instruction: the text of the context's `compaction.md`, then
the agent's own `compaction.md` beside its configuration file, joined by a
blank line, each trimmed and left out when blank. An agent the context's `untold` leaves out has its own alone. Both are read as the summary is asked, so an
edit reaches every conversation's next summary and never one already asked. With neither, the
summary is asked with no instruction and the provider's default applies (Claude: Anthropic's
own, which `compaction.instructions` replaces whole; any other: the words its adapter asks with).
No prompt reads a `compaction.md`, so writing one sends no conversation a new prompt.
Beside its own tools, harness offers an agent each tool file
in `/shared/tools/`, in `tools/` of its home, the folder files' `Homes` answers for its
account, and in the code of each program that runs ("Tool files", above): TOML
naming its input, scoped boolean branches, finite-list iteration, and the queries and ops
it sends as the agent in their programs' own
shapes, checked against the live schemas whenever its folder or what runs changes, before the
next model call; a file that fails is
left out and the system prompt says why, and `Query::AgentTools { agent }` lists every
tool an agent gets with its source

## What is retired, and who takes it away

Promises are retired: no obligation creation, acknowledgement, repeating reminder, native promise tool,
or post-compaction obligation list remains. Old promise op/query tags are vacant; surviving tags
are unchanged, so pre-existing serialized callbacks cannot execute or rebook. An upgrade deletes their
records and debtor and asker indexes a bounded page a run. Retirement makes no kept/dropped claim
about the underlying work. Ordinary booked runs, note delivery and
per-agent summary directives are unchanged.

`EndReadCustody { from, to }` (an account holding the name harness runs under, as for `SetContext`)
has blobs let go of the reads harness was answered, in its own bundles numbered `from` up to
`to`, a page a block. The kernel now ends each answered read's custody itself; the bundles put
before it did keep theirs until this is run once over them. `to` names a bundle no later than that,
since a read still being answered needs its bundle. It is refused until the walk `reads held by
their frames` has ended: a frame written before frames held their reads has only that bundle to
keep its answer readable.

Two keys of a settings file are retired: `service`, which named the model account that answered an
agent until `provider` took its place (December 2026), and `branches`, which said whether an agent had a
conversation for each thread (October 2026). Neither does anything, and the guide names neither, so that
nobody writes one again. A file may still set them, whatever the value (`config.rs`, `RETIRED`): an unknown
key makes a file malformed and its agent answers nobody, and on a network founded back then a file may have
one.

## Links to a conversation

`LinkPreviews` answers the `link_previews` contract (`store::labels`) for harness's own links: an
agent's link (`<agent>`, `create/<agent>`, `<agent>/<tab>`) reads as its account's name, and a
conversation's (`<agent>/<place>`) as its topic, else its title, else its agent's name.

`LinkGlances` answers the `link_glances` contract (`store::glance`), what stands in harness now in the
few words beside its name: for the empty path, how many agents are at work and which, by the rule
`AtWork` answers; nothing for any other path or while nobody works.
Each table harness keeps is named in its `TABLES`, so schema-diff marks a variant dropped from any
kept row's type `!` before code that drops it ships.

## Files and pictures

An agent writes files with the tools files brings, or with an op of files' own through `network_call`. Before
harness sends any of them it asks the program in the `files` role what the op would leave at which paths
(`src/tools/left.rs`, the files trait's `Leaves`). A text that an agent or the network is run from is judged
first: one that would stop the agent that writes it is refused, and of any other the answer says in `note` what
it comes to. Blobs an op names are files' own once it applied, so the agent's custody of them ends there.

Native `image_generate` asks a model as the agent that draws, as Revise does as the agent it revises. The run that performs
the call selects an image-drawing provider (`provider` when given; else the calling conversation's
provider if the `harness-provider` trait's `Answering` says an account that draws answers now, else the first its
`Providers` names for that need and the agent that draws), asks that provider by the trait's `request`, its
`needs` the capability to draw, for its models
(`GET /models`), has the trait's `Draws` name the turn's model of those, and sends
one turn carrying model-wire's `ImageGeneration`, delivered whole (`Run::Model`).
harness knows no provider: what it has to know of one, such as how long it holds a conversation, it asks
by the trait's `Provider`. The call's options
(provider, size, aspect_ratio, quality, background, action, model, moderation, input_fidelity,
output_format, output_compression) go to that tool as given, each optional. The call's `references`
and `mask` are files paths at the call's `snapshot`, each sent as the file holds it and named by the
file's chunks, so its bytes cross no block: the references as pictures ahead of the prompt, the mask as the
tool's `input_image_mask`. Before anything is asked the first bytes of each are read as the agent, off the
block path, for its format; one that is not a png, jpeg, gif or webp fails the call naming it. The call holds
the chunks from the drawing's ask to its answer, and fails where files let one go before that. A list that
offers no drawing model fails the call naming the service. A call whose ask, for the models or for
the drawing, ends with no image says which way it came to nothing, then the provider's own code and
words, then what the model said: the provider refused the request (a `Failure` of class `refused`,
`pictures` or `overflow`, a 400, 404 or 422, an `Undrawn` block of class `refused`, a reply that
stopped with `refusal`), it turned the account away (401 to 403), it failed to draw it (any other
failure or `Undrawn` block, a timeout among them), the connection broke off (class `dropped`), the
model answered without drawing, or no answer came back at all, in the words of
`ducktape-industries/model`: no ready account draws, or the node or its connection was lost. It is
`invalid_input` where the same request would be turned down again, and `wrong_state` or the pool's
own code otherwise.
The model node keeps the drawn image as files chunk
blobs, held as its bundle before it answers, and the reply's `Kept` block names them (model-wire
README); harness commits those chunks as the agent at
`/shared/images/<UTC date>/<first chunk id, 16 hex>.<the reply's media subtype>`, and the result is
`{path, snapshot, name, size, content_type, revised_prompt, provider, model}`, `model` the turn's. The image never rides an
op: a reply that carries its bytes (`Image`) fails the call naming it.

## Who works now

`PostedWork { channel, thread, page }` is available to anyone and selects only conversations in the
middle of a turn (`public_activity::mid_turn`) in the exact channel timeline (`thread: None`) or thread
before applying the page limit: waiting, stopped, held and off-place conversations do not consume its
output page. One whose ask failed and is asked again by itself (`Retrying`) is in the middle of its turn
however long that goes on: what it was asked is still to be answered, and the place it was asked in is
where a person looks for why. It is not at work, though, so `AtWork` leaves it out. Each item is the
conversation's public answer text with at most one running tool, and the latest
successfully written post's message id in that exact place, or
null before a post succeeds, and `posting`, the id of the `post` call writing
that place's answer now (its tool use's id while the input streams), or null when
no answer is forming there. The identity is kept by the writing conversation,
not inferred from the author or message text. It clears with that turn's activity,
including a terminal wait, close and new-turn boundary. No tool input or result is
published.

`Marks { at, page }` is available to anyone and answers how agents stand at one conversation,
named by its conversations address (a message anchor in it is dropped), in it or in any thread
under it, over every place in that conversation rather than one (`public_activity::is_marked`): who is
in the middle of a turn, as `PostedWork` has it, and who stopped with what it was asked there unanswered,
since whoever asked learns only there that no answer comes, and asks again there (`Retry`). That one
stands until its model is asked again or it closes. A compaction that failed after the answer leaves
nothing unanswered, so it shows nowhere, and neither does a conversation that only waits for work it
started. Each item is the conversation, its agent, the place it answers (a thread's
root is the message answered; none answers the conversation itself), its state (Answering while
a post is being written, else Preparing, Retrying, Tools or Stopped; Held where a conversation busy elsewhere
holds input said there, which it reads once its turn settles: one item for each place it holds
input from, kept apart from where it works (`HELD_MARKS`, and `HELD_PARTS` for a part's
resource), and left out only at a place it is marked at already; they follow the working items in the
same page), and never the post's text: a draft growing (partial, piece and frame keys) moves no mark,
so a block that only grows an agent's post asks its readers nothing. chat-view, conversations-view and
pages-view read only these. A conversation
bound to a place that is given input with no place of its own (a handoff, a run's result)
keeps the place it last answered in its bound conversation, or works at its bound place when
it has answered nothing there.

`TurnsNow { conversations }` answers, for each conversation asked that has called a tool
this turn, in conversation order, how many tools it has called and what the last one does: the words the tool gives itself (a built-in
tool's `DOING`, which every one must say, a tool file's `doing`), or, when a tool file gives none, what
its workspace or compute step does, else its name as words, so a network's own tools read as well as harness's and no reader holds a table of them; a
`network_query` or `network_call` says which program it reads or changes. harness
writes them in the conversation's row where a call is first made and clears them with the turn's calls,
so a reader shows the running tool and the count without reading the turn's tools. A turn handed to an agent whose
turns are whole, which no computer has taken yet, is answered too, with `is_on_its_way`, the name of the one
`computer` that may take it, if there is one, and `tools` 0. One
conversation's link by its number is `<agent>/~<conversation>` (`conversation_path`,
`conversation_of`), beside the place links `<agent>/<place>`; `LinkPreviews` labels it as it
labels a conversation at a place. The list of agents, where a person sets one up, is at `agents`
(`AGENTS`), so whoever finds no agent to talk to leads there.

`TurnsNow { conversations }` answers the same with the kind of act the last tool's call is
(`ToolKind`), so a reader draws one picture for all that only read (`Looks`), one for all that change
something (`Writes`) and one for all that run work on a computer (`Runs`). The kind is read off what
the tool sends and never named by its file, so a tool file a network writes tomorrow has one without
saying it: a tool file's is the strongest of its steps (a query or a `GET` looks, an op or any other
request writes, a workspace or compute step runs), a built-in tool's its `KIND`, which follows `WRITES`
unless the tool says otherwise, and `gather` has none. It also answers the icon the tool
says for itself, by its Lucide 1.x file name: a built-in tool's `ICON`, which every one must
say, or a tool file's `icon`, and none for a file that says none, so most calls, which only read, do not
all look alike; a reader draws the kind where there is no icon. Nothing checks the name, and one Lucide
does not have draws nothing. Both are kept
beside the count and go with it. A turn that ends while a call it made still streams (a command, a
build) leaves its conversation doing that call, so the call's words, kind and icon are kept by its watch for as
long as it streams, in the conversation's row, and `TurnsNow` answers those of the newest, with `tools` 0, where
the turn itself says nothing.

`AtWork { page }` answers who works now, of every agent, by agent and newest first: each open conversation
in the middle of a turn, by the one rule every reader here asks (`ThreadRow::rests`), and each whose turn is
over while a call it made still streams. A turn goes on while its model is asked, while a call it made
runs and the model is asked nothing (`asking-by-agent/` lists all three), while a
picture is shown to it (`looking/`) or a voice it was asked with is written down (`hearing/`) and where a busy model is asked again in the next block (`retry/`), so
no step between two asks says that the work has ended. Each comes with the place it is bound to, its topic and the message that last asked
its agent for something (`asked-in/`, kept as a conversation hears one: who wrote it, where it stands and its
thread; a notice asks for nothing). A topic is an agent's note to itself, so
a reader names work that is bound to no named thing by the words that gave it. One that only waits for an
event, or for a time at which its model is asked again, is not at work. It names no step of a turn, so it moves only as work begins, ends, is
asked for or is named anew; `TurnsNow` for the conversations it names says what each is doing. A reader that shows who
works follows these two, and asks no agent one by one. `WorkOf { conversations, page }` answers the same rows for the
conversations it names, in the order named and at work or not, for a reader that shows only those of one place
(`Marks`): it moves by them alone, and not as every other agent of the network begins or ends.

`WaitsOnProvider { conversations }` answers which of those it names wait for an account of their provider, each with
that provider: the ask failed and is asked again with nothing landed of its reply yet, or model holds it and has
named it to no node, which model is asked, never supposed: of all the conversations at once, by the
`harness-provider` trait's `Waiting`, so the question is asked again as one of model's requests begins or ends to wait and not at each answer. One
with some of its reply landed, one that asks its model nothing, or one that another program than model answers, which
holds no accounts, is left out. A reply in words alone lands as it ends where its node says it, so a screen that hears
one form (`LiveFeeds`) knows before the chain does that an account answers it, and says no wait of it.
Why no account of the provider answers, and who ends that, is model's `Standstill`, so whoever shows an agent at
work reads the two together and tells the person what they wait for. The question itself goes on by itself: model
gives the ask it holds to an account as that account can take it, and one that failed is asked again within a minute
(A model call that fails, above).

An agent whose settings file sets `keep_at_work` hears when it has room for more work
(`src/at_work.rs`). As one of its conversations comes to rest (`Rested`, above) and fewer than that
number have work in hand, harness tells its current conversation once (`harness room-for-work`, with
how many are at work and how many it keeps), which starts a turn. A conversation has work in hand by the
rule `AtWork` answers, and also while it waits to ask its model again, so nobody is told to start more
because a provider limits every account. A current conversation in the middle of a turn is not told: its
own rest asks again. Whom harness told is kept (`room-told/`), and it says nothing more until a
conversation of the agent opens. One opens where there was work to start, so an agent with more of it
is told again whenever there is room, and one that was told and opens none has said that nothing can
start: it is not woken for that again, however its other conversations rest, close or hear. Harness
does not see when work that could not start then can. Such work waits on what holds it, where the end
of the wait wakes the agent (a task of its own and `await`, under "Later, and when something happens").
`KeptAtWork { agent }` answers the number, how many have work in hand now, and which conversation was
told and when.

## Who reads what an agent does

Harness's queries answer anyone, and tell each reader the words they may read. Whose a place is to read is
said by the program that keeps it (`Access` of the `resource` trait: `Readers::Anyone`, or the `Peers` of a direct
room, a quickchat or a page of a personal folder), and work an agent does for what was said there is read
by the same people (`src/private_work.rs` notes which work that is, `src/sight.rs` tells it). Harness asks
that for itself and not for its reader, so the program tells it of a thing the reader may not know of
(`resource_trait::asked_by_a_program`); one the program says it has not is kept from no one. Where that
program cannot say, implementing no `resource`, nobody but the agent reads it. Harness adds no
reader of its own: not the agent's manager, not the network's owners, and two agents in a direct room have
it to themselves too. An agent reads all of its own conversations, and the chain itself reads everything.
Anyone else is told that the work went on: where, since when, with which tools and how many tokens, which
calls came back and which were refused. In place of every word stands `SAID_PRIVATELY`, and of what an agent
does now `WORKS_PRIVATELY`. A frame is told that way in its own shape (`Seen::frame`), and `Gists`,
`GistsBetween`, `Moments` and `CallEnd` are read from the frame so told, so none can say more than another.
A topic is left out, a booked run's payload is empty, and `Partial`, `PartialSince`, `Drafts` and
`LiveFeeds` answer as if nothing formed. So does a public reply for as long as it says a post with no place
yet. `ReplyForming` tells anyone the number of the reply being written and no word of it, so whoever is told
no more of one knows whether it is over, and `PostFates` what became of a post its asker can name. A reader
with no account is told what everyone may read.

This keeps words off a screen and makes none of them secret. The chain holds them unsealed: a frame, a call
and a post are in the blocks and in a node's store for whoever reads those, and five queries answer bytes for
a machine and no screen, to whoever asks them (`Tool`, `Replied`, `Look`, `CommandReads`, `Searched`). What is
to be secret is said in an encrypted conversation (below).

Work belongs to what woke the agent. A frame that wakes it at rest says where it was asked, and what it then
says and does belongs there until its turn ends with nothing to come (`Toolbox::ends`). A note of how a run
goes on wakes nobody (`read-later/` keeps which frames were heard so): it belongs where the run was asked
for, and what is asked next does not go there with it. What is said to it
in private in the middle of other work makes the rest of that work private, since one turn answers both. A
call's end belongs where the call was made, however much later it comes, and so do a run it booked and the
end of work it started. The end of a call made in a conversation that has closed since is told to the one
that took over or to the agent's current one, and `call-made-in/` keeps there which made it
(`private_work::told`). A notice kept before `HarnessNotice` is words, which open by naming what it tells of
(`Origins::of_words`), and belongs where the same notice would now. A summary belongs to every private place
its conversation ever worked for. A conversation opened bound to a private place, or kept outside harness at
one, works for it alone. One no place was given has none of its own, though its row names the first it heard
at. Four things are judged by themselves, whatever work they are in: each message heard, by the place it was
said in; a post, by the place it goes to, and with it what its turn said and thought beside it; words from
another conversation of the agent (`Handed`, the handoff of `open_work`, the topic of `WorkClosed`), by that
conversation; and a booked run with what it did, by the conversation it was booked in. A run booked in none is read by its agent alone. So words the agent
chose to hand to the conversation of a public task are hidden there, and the work done for them is not. What
a conversation was not told, as it was closed or the call was reported lost, it keeps as words alone in a
`Body::Notice`. That is judged as it is read, by the work it stands among and by what its words name
(`private_work::of_unheard`; `end_told` and `said_in` read them, beside what writes them), and where nothing
says whose that is, its agent alone reads it.

`private-from/` keeps those places by conversation, block and frame, a row only where they change, so one
read says of a frame, a call, a booking or a topic (`topic-set/`, the block it was set at) which work it is;
`private-work/` keeps whom a conversation works for now, written as that changes and not at each frame, and
`handoff-from/` which conversation each work conversation was opened from, for as long as its frames are
kept. Who may read a place is asked anew by each query, since a room's people change. A walk (`work of
private conversations noted`) notes the frames kept before, the conversation opened last first. Of one
opened bound where everyone reads it takes only what the conversation was asked (`Moments`' index) up to the
first thing asked in private, and every frame from there; of any other, every frame. So work such a
conversation did for private work elsewhere, told to it by a notice and never asked of it, stays as it was,
and so does a notice from before `call-made-in/` of a call made in another conversation. Until the walk is
through with a conversation, all of it is told as if it was asked at the place its row names, the one it was
opened bound to or first heard at (`place_till_noted`): so one that names a private place is hidden whole,
its public work too, and one that names a public place or none tells what was heard and posted in private by
place, but the agent's own words between are answered as before. An earlier build of that walk took every
notice kept as words for everyone's, so before it goes on another (`private work told by notices kept as
words noted`) notes each conversation that ever worked for a private place once more. What stands is told
until the walk comes to it, and a frame stays work of every place it was noted as work of, so nothing is
told to more people meanwhile or after. `private-work-again/` keeps how far the walk is with the
conversation it is at. On a network that went back to older code and took this one again it clears
`private-from/` and `private-work/` first and notes every conversation anew, since nothing says which frames
the older code kept in between.

What an agent reads or repeats in work asked in public is that work's: a tool's result that quotes a direct
room, or a message sent there by `network_call`, is told to everyone.

## An encrypted conversation

A person's direct room with an agent is encrypted as their first post there goes, wherever harness answers
`SealedTalk` for it (below). The agent then has a conversation of its own there, also where it keeps one for
all else, apart from what was said in the open before, none of which it takes over: its manual says to read
the room for that, where it still stands in the clear. That conversation is worked as any other save
in what follows (`src/talks`), and harness reads no word of it: what is said stands in its frames as `sealed-words` has it, each
part encrypted under the key that `encryption` keeps for that room, which the person's devices alone have.

**No computer has a key.** harness asks the model by `RequestOwn` of the `sealed-asks` trait, naming the
person, the agent, the room, the conversation (`Own::talk`) and what the names of the answer's parts begin with
(`talks::own`, no two requests the same). The computer that answers waits until an app of the person's told it the
words, past the chain, and encrypts what it answers by the public half of the room's key. harness keeps no state for
that: a request waits as one waits for an account, and is delivered whole, by a name it is withdrawn with
(`turns::deliveries`). A provider whose program answers no such request answers no such conversation: `SealedTalk` is
null, as it is where no program fills the role `encryption`, so nobody encrypts for that agent, and where its settings
came to name such a one later the turn ends saying so (`talks::TOLD_BY_NOBODY`).

**That computer has the words until nothing goes on there** (`src/talks/held.rs`), in its memory alone, so the person
closes the app once it told them and the agent works on: it is asked again after each call, hears how a build it
started ended, and answers. What the person writes while the model is asked is only in the next request, so harness says
it to the provider at once (`OwnSaid`), and their app tells it while it is still open. harness says when that is over, since it alone knows what goes on in a conversation
(`resting::rest_of`): once nothing is left to ask it and nothing it started is under way, once the model was given up on,
and as the conversation closes, it sends `OwnRests`. A booked moment holds nothing, since it may be days away and a
computer that had the words until then would keep them. The person's next message then holds words no computer has,
and the app they wrote it in tells them all.

**The text a turn ends on is its answer**, as a light agent's is (`src/light.rs`), with every tool still there.
It goes to that room and nowhere else, whatever else waits, since nobody could read it anywhere else, and harness
posts it as the agent by `Post` of the `sealed-posts` trait. A person who writes again before it is done gets
both answered, one after the other: their app shows the words as they come, and what somebody may be reading is
finished. What a message heard from elsewhere is owed is answered there with `post`. A turn that ended on
no words is asked for them once more, and `SealedTalk` then says `silent`, since the room takes no notice in the
clear.

**What comes once no computer has the words waits for an app** (`src/talks/news.rs`): a moment the agent booked came,
somebody answered what it posted elsewhere, or the computer started again in the middle and asks for the words anew. The
person may have no app open by then, so once the model is asked, no computer has the words (`OwnHeld`) and they have done nothing
here since the conversation last rested, a notice stands that rings their phone. harness words it (the `notifier`
trait's `Words`): the agent has news, and nothing of what. harness cannot tell whether an app is open, so it comes
either way, and it goes as the conversation rests. No compaction for a conversation at rest is asked there: it
would wait for an app and stand before the person's next message.

**What the agent looks up is encrypted too** (`src/talks/looked.rs`). A tool that only reads (`Act::Look`,
`Act::Read`, a tool file of queries) is looked up by the computer that answers the provider: harness hands it the
call's encrypted input with the start of its own query `LookUp` (`LookUpOwn`). That computer has what the input
says among the words of the talk, asks harness `LookUp`, which stands on no block as any query, and encrypts what it
found, a refusal too, since it repeats what was asked. No app of the person's has a hand in it, so what the agent finds
is what the network holds. harness answers only the node that has the look-up (`AnsweredAt`), and only until the
call ends, since it reads by the agent's rights. As with a command's reads, the key says which node asks, so any
program placed on it may. One that takes more than a read has the fuel for (`network_search`, `Act::Steps`) goes in
steps (`LookupStep`): harness answers which reads it needs, that computer asks each as a query of its own, all at
once, and asks on with what each answered and what harness knew so far. So one program that runs out leaves the
others' answers standing, no step stands on a block, and harness keeps nothing between them. Harness is on the
stack of what it asks there, so a query of a program that asks harness in turn is refused.

**What the person attaches is read by the computer that answers.** What opens the files stands encrypted beside
the words, so harness sees that there are some and nothing of them. The computer puts each in the request where its
message has it (`files.rs` of model's halo): a picture or a PDF as itself, the first 128 KB of a text, and for a
voice or any other file a line that says it can't be read here. Once the model refuses a request over them, or it
has no room for it, every file so far is told as words (`talks::files_left_out`), and what is attached later is
shown. What the agent makes for the person it commits to files, in the open, and links.

**What the agent does stands open** (`src/talks/offered.rs`), as what it does is for others to see: a tool
that does more than read runs as in any conversation, with what it is called with in the clear. The request
names those tools (`Own::readable`), the description of each says so to the agent, and a call of
one that came encrypted is refused, to be made again. A few have no place there (`ABSENT`). It posts
nothing into the room itself. What it writes for a room where people talk is said by the conversation that
talks there ("One voice in a room"), also of an agent that keeps one conversation: whoever answers there
might else wait for an app of the person, and talk with one that knows what they said here. What that one
is answered it hands back (`Hand`). Another conversation of the agent's
posts into the room as it writes, where its words stand in the clear, and this one hears that it did.

**An encrypted text opens only where it was said** (`talks::of_others`). Whatever is encrypted stands on the chain
for all to copy, so somebody answering what the agent posted elsewhere could hold a part of this conversation, and
it would open as their own words, which the agent may repeat to them. So the request names the frames that hold
what others wrote (`wire::Beside::of_others`), and every part in those is written apart (`sealed_words::shut`),
which no app opens.

The person sees the answer as it forms. The computer says it on the reply's live feed, which `SealedTalk` names and
whoever hears replies in the clear is never told of (`heard_live`), encrypted under a key that it drew for this answer, and each part goes by the agent, the conversation and the call that posts it
(`21/9056/answer-12`), so whoever opens that key knows the message the text becomes. Nothing of it stands on
chain before the whole, so `Fates` answers `Forms` for it for as long as the conversation is at work
(`talks::is_answering`).

Three tools are its alone. `keep_notes` writes its notes anew as one text of at most 16 KB, encrypted as the call
was, and is offered whatever tools the agent's file names. The person reads them and clears them (`ClearNotes`),
after which nothing is kept until the agent was told so. They are told anew after a summary. `wake_me` books a
moment and takes no words, since a booking stands open: what it is for goes into the notes. `name_conversation`
is there only when the program in the `questions` role keeps the talk. It names the talk by that trait's `Name` as
the agent, and is told where the program keeps no encrypted names. What the talk is called tells what was said in it, so this one act's input stays
encrypted (`Tool::STAYS_SEALED`) and is handed on as it came: the program that keeps the name reads it no more
than harness does. It goes in the reply that answers, whose text is the answer all the same
(`turn_end::goes_with_an_answer`), so a name costs the person no wait. The manual says of every other call that
the text beside it goes, so wherever this tool is offered the conversation's own words end on what it is for and
that this text stays (`talks::name_words`); told by the tool alone, agents left their talks unnamed. What would take
the conversation from its place or end it with its notes is refused: `Bind`, `Renew` and `Close`
(`talks::stays`). It ends when the agent is gone.

`SealedTalk { agent, resource }` says how the agent stands there, to the two of them alone: the provider that
answers and the computers that may (`OwnAnsweredOn` of the `sealed-asks` trait), since whichever does reads
the conversation meanwhile, the agent's notes as they were encrypted, for the person's app to open, and why their
newest message has no answer: the agent is `paused` or does not answer them (`unheard`), what `failed`, which
`AskAgain` asks again, that the model `refused` it, or that the agent stayed `silent`. What failed is said by its reason
alone, and not while the model has the message before it again. A view asks it by the
`sealed-talk` trait, whose two ops are what the person does there: `AskAgain`, which is `Retry` of the conversation at
that place, and `ClearNotes`. Both name the place, and are refused to anybody but the person. Asked by the trait
with no place, it says how the agent would stand in a conversation that is not opened yet, so that a program asks
before it makes one. No notice says any of that in the room. Every other query answers a frame, a call or an
error of it with `SEALED` in the place of encrypted words (`src/talks/shown.rs`), to the agent too, since it has no
key either. What shows to whoever may read the work of a private place is when it ran, the kind of each part, which
tools were called and what an act was called with, that notes were kept, why the model stopped and its tokens.

## What was done, step by step

`Gists { thread, from, page }` answers the frames `FramesFrom` does as a person follows the work
(`src/gists.rs`): who said what to the agent and where, each call it made in the words and the kind
`TurnsNow` gives it, a `gather` as the calls it holds, what it posted and where, where a turn ended and
the words it ended on, which calls came back or were refused, and the duck:// links a call that writes
answered, each once and under the id its program runs under now (`runs_as`), which is what the work has
made so far. A call whose answer says only that its work started (a stream) comes back in the frame that
says how that work ended. Even an interruption ends the step for readers of the agents trait. Record also
gets the notice of the interruption. `Noticed` and `SummedUp` tell what reached it that nobody said.
`Nodded` with an emoji means a reaction to a message, not an answer. Without one it means harness's
own `Answered`. A refused post or reaction remains a call, not an answer, even if the refusal came after
the frame asked for. `Unsent` follows that call in place of the post or nod. What a turn did before
its first attempt to answer goes with the work before the message; what it did from that attempt on
follows the message. A refusal does not move that boundary to a second post in the turn. If none got
through, there is no boundary and the work on both sides stands together.
`Posted.with` names attached files and the questions the post singled out. The outcome belongs to
`owed::over`, not the sender: when it releases a question it keeps `Settlement` by the obligation's id,
without words. Moving an obligation keeps its id and does not settle it. `Asked.heard` tells a reader of
the question whether a reply came (and when), it was marked answered without words, nobody answered or
it was withdrawn. No outcome is inferred for old records or from the absence of an open obligation.
The last event of a stream tells harness whether it refused the call. For an end from a runner or a
shell it also reads the outcome or the exit status and signal. `record-stream-end/` keeps that decision
by conversation, call and part before the result reaches the agent. `CameBack.ended_badly` gives the
part number and up to 1,000 characters saying why. A refusal in a gather also stays a `Refused` part for
the agents trait, counted once. Each nested gather stands as one step, with the first bad end in call
order. An old stream has only its recorded answer to go by. A query's result
is never read as a command's exit. A booked run tells what it returned. Apart from those excerpts and
links no tool input or result crosses, nor model text but the words a turn ends on. What the agent
does for its own affairs (its topic and bookings) and the rules and tools it is told are left out, so a reader can
go back over a long piece of work to the ask that began it. The words are the tools' of today, whenever
the call was made. Those of a tool file come of its text alone, so they are found in what a model call
last kept of the files (`tool-file/`, `tool-brought/`, `src/tools/file/shown.rs`): naming a call
opens no tool file and reads no program's schema unless a file changed since. For a tool given an
emoji, harness also resolves its file once on the page to check the write it sends: only a `react` to
a message on the program holding the messaging role is a reaction. Neither
the name of the tool nor a write of that name to another program says that.

Two of harness's own rules cross with them, so no reader guesses at either. An ask names every place where
a post answers it (`answered_at`, by the rule that closes its line of `Owed`, `src/owed.rs`), and none
where no answer is owed: a post answers it where its `at` is one of them, or, made at the top level, where
a thread it links is (`linked`, by the reading that carries a buried thread on, `src/buried.rs`). That the
thread was buried just then is kept nowhere, so it is not told: where it was not, the ask stays owed and
the post that answers it comes later, in the thread. A turn is told ended where nothing it called brings
an answer back (`turn_end::after`, by each tool's `ANSWER` and the word a call may give, `ends_turn`): what
comes after is another turn, for something new or for what the agent waited on.

`GistsBetween { stretches, page }` answers the same gists for what led to a post, newest first: each
`Stretch` names a conversation, the post it ends at by its message id (none for where the conversation
stands now) and where it begins, an earlier post or a time. A post's frame is found by the call that made
it (`post-origin/`, `call-position/`), so a reader that shows a few answers of a long conversation is told
the frames between them and no others, walked back with each run they lie in opened once
(`Transcript::back_from`); one another conversation made begins the stretch at the time it was made, since
an agent whose conversation was renewed goes on in a new one. A post harness kept no origin or position for
answers nothing. How a call ended is often said after the post it was made beside or
before, so a frame that makes calls tells their ends too where a frame after the stretch says them
(`call-end/` keeps which frame does); a call that has not ended tells none, and a reader that shows
such a post asks again. A good end harness keeps quiet, and one from before `call-end/` was kept, is
told from the call's own row, with no links.

The `agents` trait's `Steps` answers one count per stretch, in order, from those same ends and the
running counts below. It counts calls, including refusals and posts, but not either post named as a
boundary. A time or frame is inclusive. Only the turns sharing a boundary's timestamp can need opening:
a single turn may make several calls, including several posts, even inside one gather. No count is told
where either post is unknown or the conversation is still being noted. No words of a turn are returned.

`Moments { thread, kinds, page }` answers what a person follows a conversation by, newest first,
without the frames between (`src/moments.rs`): what was said to it, what it posted, the links its writes
answered, what was refused or ended badly (`Refused`), with what that did and why, the words a turn ended on, and
what reached it that nobody said (`News`). Where the words it ended on cite sources, `Ended` names them
once each, in order, without the provider's private references. `came_at_work` says whether the agent
was working when the frame came. A call harness could not make at all is told as refused and as news, since nothing else says it
was tried; one that was made and answered with a refusal is work that went wrong, and so is a command that ended
badly, whose end tells it, with the last of what it wrote. A call that streams is answered as it starts, so its end
is the notice that ends it (`moments::ended`), which `call-end/` names in place of that answer.

Each moment says what the conversation did from it to the next one asked for (`Work`), so a reader draws a page
whole from one answer: how many calls of each kind `Called` names, what it thought in words or wrote beside its
calls for nobody, refusals, commands and runs that ended badly (`ended_badly`), how often its rules were told to it,
and when the last of it was done. harness
keeps the sums from the conversation's first frame up to each moment (`stood-ats/`, `src/stood.rs`) and answers the
difference of two, so it holds whichever kinds are asked for and however many frames lie between. What a frame did
before what makes it a moment, such as the thought beside a post, belongs to the moment before. The sums are the same
for every reader but one: how a command ended is part of its result, so who may not read all a conversation did is
told of none that ended badly. `StepsAt { thread, times }`
says how many steps a conversation had taken by any time: a step is one call `Gists` tells, posts and
refused ones too, so the steps between two times are the difference of two counts and never change once
told. It names the last frame by then that took a step as well, so a reader finds the steps of a stretch
of time in `Gists`. `CallEnd { thread, call }` answers the frame that says how a call ended, wherever it
stands, so a reader that opens one step reads what came back without the frames between.

harness keeps only which frames hold a moment, by kind and time (`moment/`), and the count by time
(`steps-by/`), as each frame is kept (`Transcript::append`), where it also keeps which frame says how a call
ended. The words are read from the frame by the code that answers `Gists`, so neither can say other than
the other; a post is told once its call is known not to have been refused, whenever that was said, and a
forked conversation answers as the one it was copied from. Its row keeps how far each conversation is
noted: a frame kept before harness noted them is left, with all after it, to a walk (`moments and steps
noted`), which takes the conversation opened last first, since those are the ones people open. A
conversation noted less far than its frames go answers `WhenNoted::NotYet` to `Moments`, to `StepsAt`
and of a call's end it does not know, never a part of them, so a reader says that it is still to come and
keeps nothing from it. A forked conversation is noted whole as it is copied. News and `Work` have a walk of their own
(`work by each moment noted`) and their own row of how far they are noted (`stands-at/`), so what was noted before
them is answered while it runs: `Moments` says `NotYet` only where news is asked for, and leaves `work` out of the
other kinds.

A turn woken by an object that is not a chat message (a block's mention, say) works where the
object's program places it (its `resource`'s `describe`), and with no answer it works as a placeless input does. `MarksInParts { resource, page }` answers every
part of one resource at once (a page's blocks), the same rows `Marks` answers at each part, so
a view of the resource asks once rather than once a part; `activity-part/` keeps each part's
working conversations under their resource as `activity-place/` keeps them under a part.

`Drafts { held }` answers the posts that stand in no message yet: of a conversation kept outside harness
as its recorder writes it, and of harness's own from when it lands until it is posted: from the block its
call is whole in, what comes before that being heard live (`LiveReply`), or from its first words where its
node can't say them. A view that draws one
names, for each conversation, the message and how many bytes of its text it
holds, and is answered the text after them, from byte `from`, 0 when the post is another one or nothing
is held. Each draft carries the place it answers, which is the place `Marks` shows it at, and the id
its message has once posted (`harness-<thread>-<call>`), so a reader that keys its row by that id keeps
the row when the message lands. Only a `post` has a draft, and the text of an agent whose text is its answer, which
says `may_give_way` while other words may still take its place ("A light agent's text"): no thought, no model text of
another agent and no tool input is in it.

`PostFates { posts }` answers what became of posts somebody read as they were written, by the rows of one block
(`src/post_fates.rs`): each still forms, is posted, failed, was withdrawn, or broke off with its reply, and
the last three become no message for good. A post is named by its message and by the `LiveFeed` it was heard at,
or by none where `Drafts` or `PostedWork` told of it. Whoever shows such words asks this and nothing else whether
to go on showing them: two questions of two blocks, and above all one of harness and one of conversations, can
together say that a post is gone while it lands, since a node answers each program's standing questions apart. So
a post harness calls posted is shown until its message is read, however late conversations answers it. While the
reply the post was heard in is still written, or is one this node has yet to come to, the post forms. Words that may
give way form until others stand in their place. A reply the
chain begins anew has another number at the same feed, so a post heard there forms too.

## Interval usage evidence

`Usage { agent, from, to, page }` reads canonical lightweight evidence in the half-open
`[from,to)` interval of Unix milliseconds. It pages with the store's normal default limit and
scoped cursor. An agent view uses the same query for Monday-based UTC weeks or custom UTC dates;
conversation, reported model and call-kind grouping never allocate a response's tokens among
its generated tools. Generation counts distinguish provider-side tools from harness executions. Refused attempts are separate from executions and do not rewrite a reused call’s real outcome. Records retain the conversation, optional transcript frame, source block,
time, stable event and execution identity. Full request bodies, tool arguments, model reasoning
and output text are not copied into this index.

Model records carry the actual reported model and four token counts once per response. Tool
records exist at acceptance and update at completion, even when gather children or held output
never enter model input; later result frames attach evidence without another execution count.
New tool records belong to the start interval; historical result-only records have their
result-frame time and no invented start or elapsed time. Summary records preserve optional
reported model and billed usage, never compacted-context size. Retry attempts and final model
failures retain their own execution clock where recorded. Their classification comes from
the actual retry/failure decision, never notice wording. Historical notices without typed
outcome evidence cannot reconstruct those counts. Unknown token usage or outcomes are
not zero usage or success. Execution durations may overlap; they are not wall time or prices.

Actual HTTP egress requests are separate events at answer time, including execution that never
posts a message. `UsageEgress { conversation, call, page }` follows the record's execution
identity to the same canonical request evidence: service, method, target, start/answer time,
optional status and outcome. A stream-registration response without an HTTP status has an
unknown outcome. Its round trip does not measure completion of the streamed work. Egress
round trips are not added again to execution durations, and never carry extra model tokens.
Only requests harness makes itself are measured (a tool file's `service` step),
not one an agent sends egress as an op of its own, whose words are egress's, nor unseen downstream
requests within a remote service.

An upgrade indexes the transcripts kept before usage was, one bounded page a run, and
then sets `history_complete`. This flag means traversal completed, not that historical providers
reported every cost. Conversation creation/copy persists its inherited sequence cutoff so
forked history is not new usage, including same-block forks. Historical conversations without
that provenance exclude earlier-block history; equal-opening-block records remain inspectable
with `attribution_known: false` and are excluded from additive totals. New own opening-block
work remains countable. Old request clocks, egress, cleared final errors and unreported summary
usage cannot be reconstructed. The UI makes these gaps explicit and refreshes on command;
it never presents lifetime or loaded-conversation tallies as an interval total.

The records are kept under `usage/` by agent number, packed (`store::Map::packed`) as the other
tables that keep a small row of each frame, call, post or request are. An earlier build kept each provider's usage
window under the same prefix, by the provider's name, and no code reads those rows. An upgrade's
walk lets them go before it fills the sums below, since a row keyed by a name refuses every read of
the records whole.

Every saved attributed model or summary record with reported tokens is also added to hourly sums, by the
hour of its time: per agent and model (`usage-hour/`), and per agent's conversation
(`usage-thread-hour/`), each with the summed tokens and the count of records. A model's provider
is learned from a conversation's kept model (`ModelChange` state) whose model it is.
`UsageHours { from, to, page }` answers the agent-and-model sums of the hours that meet
`[from, to)` (milliseconds), oldest hour first, each with its provider when known;
`UsageThreadHours { agent, from, to, page }` answers one agent's conversation sums the same way.
`UsageStretches { from, to, step, page }` answers the agent-and-model sums over stretches of `step` (a
whole number of hours) from the hour of `from`, for a reader of more hours than it tells one by one: 30
days by the day were 290 rows where they were 3,663 by the hour. Harness holds the prices beside the
hours, so it parts a stretch where a price of the model begins, and `hour`, the first hour of a row that
anything was used in, says which price all of the row costs. A page holds whole stretches, as one of
`UsageStats` with a `step` does (`src/usage/stretches.rs`). All are paged and open to anyone. The sums
start at the first record saved by code that keeps them, and an upgrade adds the records saved before
that, each counted once. The per-conversation sums are the hourly meter's (below) kept agent first, so
one agent's hours read as one range, and filled back to the first record.

## All there has been of a model

`UsageTotals { page }` answers what each model was asked since harness began to count it: its answers,
the asks that failed (each try counted), its tokens, how long the timed answers took together and, by the
buckets of `abi::spread`, how many of them took how long (`src/usage/totals.rs`, `usage-total/`). Each number
only grows, so what came of any time is the difference of two reads. It is what the figures harness says of itself are read from (`src/figures.rs`, the `figures`
trait), beside `AtWork`: a figure's query is fixed text, so it cannot ask for the hours since a time, and
adding up all the hours at each reading would cost more with every hour there is. An unattributed record
counts in none, and the count begins with the code that keeps it.

`UsagePaces { page }` parts that time by who took it, of each model on each computer that received its
answers (`usage-pace/`). A computer is named by the key it is a member of the network with, its node's, or its
halo's where it runs no node (`halo_role::computer`), as `metrics` names it. An answer says in a header how
long its computer waited until it began and for the last of it (`docs/harness-wire.md`, "Answer header"); a
conversation keeps that beside its row until the answer's usage is saved, which counts it once. `first_us` and
`written_us` are the provider's and the way to it, and `ours_us` is the rest of the time by the blocks: the wait
for an account, the way to the computer, and back. Beside each sum `spread` holds how many were how large, in the
buckets of `abi::spread`, so that the figures say also what 95 of 100 stayed under. The time of a token is
the average of its answer, counted once for each token, as the mean does, so a long answer weighs more than a
short one. The
three figures made of it are of the same things, so that a trigger can lay one beside another. A computer that
is no member of the network is in them too, since they are told by the answer and not by the computer. A
summary, and an answer of a computer that cannot tell, count only in `UsageTotals`.

## All there has been of a tool

`ToolTotals { page }` answers, by the name of each tool agents called, how many calls of it ended and how many of
those failed (`src/usage/totals.rs`, `tool-total/`), counted as each ends. A call refused before it ran, of a
tool there is none of or with an input that does not fit it, counts in neither, so an agent's slip of that kind
does not look like a broken tool. A call that goes on after it answered counts by that answer. The figures
`tool-calls` and `tool-failures` are these, of the same things, so a trigger can say `tool-failures` over a share
of `tool-calls`: a tool whose every use fails is broken for everybody, and each agent that meets it only sees
its own call fail. Which agents called it, and when, is in the stats below.

## Usage stats

Every saved usage record is also counted in usage stats (`usage-stat/`), per agent, per UTC hour and
per UTC day, once overall and once under each facet it belongs to: its model (responses, or
summaries apart), its tool, its egress service and method, each failure or retry reason with where
it happened, and its conversation. A stat counts responses with their tokens and the tool calls they
asked, summaries (those without a token count apart), tool runs with failed and unknown outcomes,
refusals, retries, model failures and egress requests with their outcomes and statuses, and times
responses, tool runs and requests as a count, a total and a spread of duration slots (exact under
16 ms, then eight slots each doubling) from which percentiles read. An unattributed record counts
only overall, as unattributed.

An agent that works saves a few records a second, each in six sums or more, so no record writes its
sums as it is saved. An agent's newest records wait (`usage-unsummed/`, `src/usage/unsummed.rs`):
one small row per agent and hour says which record is the first that no sum holds and how many wait
from there on. They are added together, each sum written once, when 128 of them wait
(`SUMMED_AT_ONCE`) or when a later hour of that agent begins. Every read of the sums adds the
waiting records of its hours from the records themselves, at most 127 for an hour, so it says at
once what was saved, and a read of hours that are over reads no row that a newer record writes. A
record saved with a time before the first waiting one, and an agent's very first, which puts the
agent in the listing `UsageByAgent` walks, are added at once.

A tool record that finishes or attaches its outcome while it waits moves no sum. Once it is counted,
the old record is taken out and the new one added in the same write.

Code older than this adds each record as it saves it and knows of none that wait. A network that
goes back to such code and takes this one again has those left behind added by the walk `usage left
unsummed`.

`UsageStats { agent, from, to, facets, step, spreads, page }` answers the stats of the hours that meet
`[from, to)`: without `step`, one row per facet over the range (whole days read from the day rows,
the edges from the hour rows), the most tokens then the most calls first; with `step` (a whole
number of hours), one row per facet and bucket of `step` from the hour of `from`, oldest first, each
bucket read as a range is and a page holding at most its limit of buckets, fewer once their rows spend
what a page may (`store::Budget`, each at `FUEL_OF_A_ROW`: 5,093 live rows fit one question and about
6,000 did not), so its work is bounded however long the range or busy the agent.
`complete` says the records saved before the stats began are in them and the usage index is done.
`UsageSums { sums, spreads, page }` answers sums named one by one, each an agent, one facet and a range,
as `UsageStats` answers that facet over it, or zeros where it has no records, so a reader that holds
sums is sent again only the ones that moved. An hour that has passed still moves when a tool run that
began in it ends. `UsageNames { agent, from, to, facets, after, limit }` names the facets of one kind used in
those hours and no sum, so it moves only when a new one is used: a reader of a range that is still running
reads the hours that are over once, then follows the current hour's names and each one's sum.
`UsageByAgent { from, to, page }` answers every agent's overall sum of the same range, one row per
agent by account number; a page walks at most its limit of agents, leaving out one with nothing in
the range, so it may hold fewer and still have `next`. Its timings carry no spread. A `from` more than an hour
ahead is refused with the time it is: what has not come would read as nobody having used anything.
Each timing's spread of slots comes only with `spreads: true` (harness-view asks for it, to read
percentiles); left out, every spread is empty and its count and total stand.
`UsageCalls { agent, from, to, facet, page }` answers the records of the range newest first, those
of one facet or all; a page walks at most its limit of records, so it may hold fewer and still have
`next`. The stats start at the first record saved by code that keeps them, and an upgrade adds the
records saved before that. All five are open to anyone.

## Hourly meter

`Meter { hour, agent, page }` answers the tokens each conversation spent in one UTC hour
(hours since the Unix epoch), as input, output, cache read and cache write, for every agent or
one. Each row grows as harness saves a usage record: an attributed model answer, or a summary
whose usage was reported. Records with `attribution_known: false` stay out, as they do of every
additive total, and the upgrade that indexes older transcripts adds a historical record into its own hour once. One read of an
hour covers every agent, so a monitor needs no `Usage` read per agent. Anyone may read it.

## What fills a context

`Context { thread, largest }` answers what a conversation's context holds now, in tokens, from
its frames since its last summary. Each call's prompt grew over the call before by what was added
between them: the turn before it, which takes its own output tokens, and the frames that arrived
since, which share the rest by size. The conversation's own measure, the one it compacts on
(`measured`), closes the last growth. A turn's usage sums every pass of its reply, so a reply that
took several passes (server tools), as a whole turn does, is no measuring point and its frames join the next growth; a
prompt that fell (a frame withheld or images turned to words after they were sent) starts the
measuring again. `start` is the prompt measuring starts from less the frames it carried: the
system prompt and the tool list. With no call since the summary, the measure is the summary's own
size and goes to it. The frames before it and those after the last call (`unsent`)
are estimated at the tokens per byte the other frames measured; `other` is what no frame accounts
for. It answers the tokens by kind (summary, posts, light posts, replies, thinking,
tool calls, results), by tool (calls and results), and the `largest` frames, each with its kind and
tool. A withheld frame counts as the note that stands in for it. Anyone may read it; the Agents
view shows it on a conversation.

## Conversations kept outside harness

An agent whose loop runs elsewhere (a Claude Code cloud session, Codex, another CLI) keeps its
conversations in harness so a list of agents shows them beside the ones harness runs.
`OpenExternal { agent, place, topic }` opens one for `agent`: the agent itself, which may be any
account, or else its manager, or whom its claimed conversations row's policy lists, as for
`NewThread`. `place` is where it happens, written as a thread's place (`chat/<channel>`), or
empty; `topic` is its line, or empty. harness writes nothing it hears into it: it is not the
agent's current conversation, nor bound to its place. An agent harness doesn't run learns of its
turns through it all the same (`### Turns of an agent harness doesn't run`).
`Record { thread, from, bodies, forming }` appends frames in order (posts, turns,
refusals, results and notices; a summary, receipt, arrival or read names harness's own calls and
blobs, and a light input is retired, so either refuses the whole op) while the conversation holds `from` frames, counts each turn's usage
in its tally and usage records, and then shows `forming`: what it is forming now, as `Partial`
shows harness's own streaming, marking it running, or with `null` nothing, marking it idle. A
conversation holding other than `from` frames refuses the op and says how many it holds, so a
record sent again after it landed is never counted twice. A recorded post's author is the agent's word, and so is a recorded turn's
`config`: one asked with no configuration harness keeps names the zero sha256. `Record` takes the agent itself, its manager,
or whom that row's policy lists, and no one else (the owners group speaks for no agent), and is
refused for a conversation harness runs or one closed. `Close` closes one as any other and ends what it was forming. harness runs no model turn
for one: `Resume` does nothing there, `Retry` is refused, and new harness code wakes none.
`Agent` and `Cards` answer an account that keeps one with `Configured::External` and no current
conversation.

### Turns of an agent harness doesn't run

An agent whose account calls no script of harness's, because a program somewhere else reads and posts
with a key of its own, takes its turns by the same rules as every other. harness decides whom each
message passes its turn to without looking at who runs the agent (`turn.rs`), and only as it hands the turn
over does it look (`agents::posted`): an agent it runs is asked, and for one it doesn't run it
writes down the answer owed (`## Answers owed`) and does no more. So whoever writes such a program
writes no rule of when to answer. It does this:

1. **Say that it takes turns.** Send `OpenExternal` once, as the agent or as its manager. harness
   writes down what the agent owes while it has such a conversation open, and nothing for an agent
   without one, since nobody would read it. The program may record what it does there (`Record`), or leave it empty.
2. **Read what is owed.** `Owed { agent, page }` is the whole list, so a program that was away asks it
   once and has missed nothing. Each row names a message by its `message_id`, which conversations'
   `MessageById` reads. Which rows it has begun on is the program's own to remember.
3. **Hear of a new one.** Stand the same query on a node's `/v1/watch/<harness's id>` (core's README): the
   node answers it at once and anew in each block that changes the answer. Ask it again whenever the connection
   is made anew. A program that holds no connection asks `Owed` from time to time and hears the same, only later.
4. **Answer where it was said**, by a post signed with the agent's key. That takes the message off the
   list and passes the turn on as any agent's post does. `Answered` takes off one that needs no words.
5. **Stop.** `Close` that conversation. Another one the agent keeps open holds what it still owes; with
   none left the list is emptied, and an agent that waits for one of those answers waits no more.

A message that isn't the agent's to hear (`src/asked.rs`: from somebody it doesn't answer and didn't write to
there), or said where it can't answer, is on no list, and an agent that handed it on with a tag doesn't wait for it. harness can't post as such an agent and
sees none of its turns begin or end. So it doesn't tell the author that nobody hears them, remind the
agent of an answer it forgot, or post that none is coming, and a message deleted meanwhile stands on
the list until `Answered` takes it off. A notice, and a mention in anything but a message, owes no
answer and is on no list either: attribution's `Notices` has both.

Once harness runs the agent, a conversation it kept itself hands what it still owes to the ones harness runs
as it closes, as any closing conversation does.

### Asking a model through a sealed gateway

A conversation kept outside harness may ask a model without any node reading its words. A sealed
gateway is an egress service that opens a turn sealed to its key (core `node-seal`: a one-time
X25519 key and ChaCha20-Poly1305), asks its model on the accounts it holds, and seals the answer
to the one-time key the turn names (model-wire `SealedTurn`, `SEALED_TURN`).
`SetGateway { name, service, key, model }` names one, `model` being the model a turn through it
names: an account holding the name harness runs under (programs
`Owner`) sends it, as for `SetContext`, since a person's device seals its words to the key a gateway names;
`name` is lowercase letters, digits, `-`, `_` and `.`, and `service` a registered egress service,
not `http` or `relay`.
`Gateway { name }` and `Gateways { page }` read them for anyone.
`Ask { thread, gateway, sealed }` puts `sealed`, the sealed turn (the 32-byte one-time key it was
sealed with, then the ciphertext), as a blob and sends it to the gateway's service whole
(`POST /sealed-turn`), for a conversation kept outside harness that is open: the agent itself, its
manager, or whom that row's policy lists, as for `Record`. The answer becomes the
conversation's `SealedAnswer { thread }`, numbered from 0 in place of the one before and naming
the turn's one-time key; a gateway that gave none (egress failed or expired) leaves status 502 and
why, so every Ask ends in an answer. The usage the gateway names in the clear (`x-harness-usage`,
model-wire `Usage` as JSON) goes into the conversation's tally there: Ask counts the turns it
asks, and `Record` the `Turn` frames it is given. `Close` lets its sealed answer go.

### Extensions: programs told as a conversation's frames settle

`ChangeExtensions { add, remove }` changes which programs harness tells as a conversation's frames
settle, one by one: an added one joins the list or takes the place of its program's own row, a
removed one leaves it, and the rest stay, so two who each add theirs both have it.
`SetExtensions { extensions }` replaces the whole list. Either is for an
account holding the name harness runs under (programs `Names`), as for `SetContext`. Each extension is a program and its
`deliver` prefix, the tag of its own op that takes a `Settled { thread }`. A conversation settles
as it records a `Compaction` frame (the frames before its `base` are settled), as it closes, and
as a closed one still records a frame (every frame is settled). Then harness schedules `deliver`
followed by that `Settled` on the program for the next block, through the scheduler. The
extension runs in its own frame then, reads the conversation's row (`Thread`) and its frames
(`FramesFrom`); harness never waits on it, reads it or hears whether it was refused. A fork
copies the frames of the conversation it forked, which settles as it is retired; `Inherited {
thread }` names the last frame a conversation inherited (0 for none), so an extension reading a
conversation's own frames starts after it.
`Extensions` reads the list for anyone.
