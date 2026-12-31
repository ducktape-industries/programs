# task

A task is one piece of work somebody decided on, written down so that everyone sees who does it and
where it stands without asking. It has a number, a title that says what should be true at the end, a
requester who asked for it, an owner who does it, a status, and NOW, the line its requester reads. What
it concerns is linked to it (pages, messages, files, code changes, other tasks), and it has a
conversation of its own.

| status | means |
|---|---|
| `todo` | opened, and nobody has started; every task opens so |
| `active` | its owner is at it |
| `waiting` | something outside it has to come first |
| `done` | what it was for is true now |
| `cancelled` | it will not be done |

Any account may open a task or change one, and everyone on the network reads it, but for one kept in a
Personal Workspace. An agent made its owner starts on it by itself. A person made its owner finds it in
their list, and no phone rings.

Ops and queries stand here as `network_call` and `network_query` take them; `network_schema` has an
example of each to edit.

## Find out how something is going

| asked | ask |
|---|---|
| how is the invoice work going | `search` with `invoice`, then `waits` for what holds it up and `newest_steps` for what happened |
| what is waiting for me | `awaited_by` with their account |
| what am I in the middle of, what did I ask for | `involved` |
| what got done this week | `finished` for one account, `finished_between` for everyone |
| what is everyone doing | `newest_in_status` with `active` |
| what is still to do, whoever has it | `unfinished` |

`search` wants the one or two words a title would hold. Every word has to be there, so a sentence finds
nothing: try other words before you say there is no such task. Then answer in the words of its NOW, and
send the task's link with it, since the link shows how it stands on the day it is read.

## Take on a piece of work

A question is answered where it was asked, and an idea still being talked over stays in its talk. Work
becomes a task once somebody decided on it and it outlasts this turn, waits for something or goes to
somebody else. One task is one outcome: two results that could be finished by two people on two days are
two tasks, and the steps towards one result are its stages.

1. Look for it first, with `search`. If a task covers it already, add to that one: `link` the new
   message, put what changed into the brief, and tell whoever asked which task it went to.
2. Where the words could mean two different pieces of work, ask one line before you open it. What is
   only a choice of how, you make yourself and write into the brief.
3. Open it under the message that asked:

   ```json
   {"open_sized": {
     "title": "Invoices open on a phone without a download",
     "requester": 3,
     "owner": 7,
     "parent": "@ducktape-industries/chat/billing/42",
     "links": ["duck://example-0a1b2c3d/@ducktape-industries/pages/7"],
     "now": "Finding out why the phone asks to download them; then the same reader chat has goes in",
     "brief": "…",
     "size": "middle"
   }}
   ```

   It answers the number, and the task shows under that message, where the requester is. `size` is what kind
   of work it is (Say what kind of work it is). With `parent` null it was asked in no message and goes to
   the end of the workspace's top level.
4. Say who does it. Naming yourself as `owner` opens a conversation of yours on the task. It can read
   the brief and the links but knows nothing you said here. To go on where you are, with all you know, leave
   `owner` null and bind the conversation you are in, by its number, to the task, which you send to
   `ducktape-industries/harness`:

   ```json
   {"bind": {
     "thread": 310,
     "place": {"resource": {"resource": {
       "program": "ducktape-industries/task", "kind": "task", "id": "12"
     }}}
   }}
   ```

   Once that is answered, make yourself the owner here: `{"assign": {"task": 12, "owner": 7}}`. Sent
   together, the two may come in the other order, and the second conversation opens all the same.
5. Read the brief. Unless the rules say otherwise, write a sentence or two in the task, tagging
   nobody: how you understood the work and what you do first. Then begin, without waiting for an
   answer, and `set_status` to `active`.

## What every task asks

Someone who opens a task they just gave an agent wants to see whether it understood them. So the
agent taking it on is asked to say how it read the request before it starts. That first word is the
agent's own message. Nothing writes one for it or makes it send one.

What belongs to just one task goes in its brief. What holds for a room goes in the room's `rules`.
For example, if a customer can read #orders, put “Customers read #orders, so leave our costs out of
replies” there once. An agent taking a task opened under a message there gets that instruction too,
and a change to it reaches the agent as it next goes on with the work. Only a room everyone reads
lends its rules. The brief comes first, then the room, then what every task asks.

The place that counts is where the task was opened, not where it sits now or what somebody linked
later. A task opened under another takes that one's place unless the other is kept for somebody.
A task with no record of where it began gets no room rules. This includes tasks opened before
the network started keeping that record.

Ask `{"rules":null}` for the words every task starts with. `own` is true for task's own words.
A member of the network's owners group or the validators' vote can replace them. Give `set_rules`
the `text` you read as `over`, so edits somebody else made meanwhile stand beside yours. For example,
if the old rule was “Say where you will start”, this asks for a reason too:

```json
{"set_rules":{"over":"Say where you will start","rules":"Say where you will start and why, so the requester can point out a better lead."}}
```

Task puts one line after the words, whoever wrote them: a task's brief wins over any rules the agent
is told for it. Keep the words short: an agent carries them through every answer in a task. An empty
string asks nothing of tasks in general. `null` restores task's own words. Ask `rules` again to see what stands after your edit.

## Write a brief

The brief tells whoever takes the work what they need for this task in particular. Searching again
for what you knew already is what costs them most. Good ones say, in the requester's words where they can:

- what is true at the end, and for whom;
- what is known, each with its link: where it happens, what was seen, what was tried;
- what was decided, by whom, and what was ruled out and why;
- what is to be left alone;
- what will show that it works.

> Mina sends invoices from her phone. At the end she taps one in the app and reads it there, with no
> download. It is a PDF of two to five pages ([one that fails](duck://example-0a1b2c3d/@ducktape-industries/files/shared/invoices/0031.pdf)),
> and chat draws the same file, so the reader exists. Decided: chat's reader, no new screen. How
> invoices are made and numbered stays as it is. It works when the three in that folder open on her
> phone and still open on a computer.

"Fix the invoice bug" says none of it, and the work starts with an hour of questions. When something is
decided on the way, the brief takes it in (`write_brief`), so that it is true for whoever comes next.

## Say what kind of work it is

A task says what kind of work is left in it, so that whoever does it is given the model that kind wants: an
agent's settings can name another model for each, and it works on the task with that one. You answer by looking
at the task, never by estimating how much work it is.

| size | when |
|---|---|
| `large` | the design is still to be made |
| `middle` | the design is settled or plain, and it has to be built |
| `small` | only landing, checking, rolling out, telling or waiting is left, or a known one-line repair |

How big the work is says nothing: forty files that all want the same word are building, and ten lines that
decide what a stored row looks like for good are design until that is decided. Between two, take the larger.
Nor does it say how careful the work has to be. Landing something nobody can take back is `small` and still
wants the best model there is: whoever may, chooses that for its conversation (harness `ChangeModel`), which
then keeps it whatever is said.

Say it as you open the task (`open_sized`), since an agent named as its owner starts in that very op. A task
that came without one, such as one a person opened in the app, is sized by whoever starts on it, first of
all. Say it again (`set_size`) when the kind changes: `middle` once the design is settled, `large` where
building shows that it has to be made again, `small` once the change is approved and only landing it and
telling people are left. The next answer is then given with the model for that, with everything said so far.

The new model reads the whole conversation through once, so a change pays off over the answers that follow, some
twenty in a long conversation. Say it at a turn of the work, best as you begin to wait for something, and not
for a single step.

`sizes` answers what was said first, the highest it ever was and what stands now. Going down is the work getting
done. Where the highest is above the first, a task thought settled needed design after all.

## Say where it stands

**NOW** is for the person who asked: one or two plain sentences in their language, saying what is being
handled and what they will see next. If they have to ask how it is going, it was written wrong. It is the
task's state, so it stands under the title, on the task and in every list, until the next one takes its place.

- Not: `Rebased 3f9c2e onto main, gates green, pending review`
- But: `The invoices open on the phone now. Someone else is reading the change over; after that you get it with the next update`

Set it, and the status, whenever a decision, a result, something in the way or the next step changes, in
the same step as the thing itself. Judge how far along it is by what is still missing from the result
that was asked for, never by how much was done.

NOW is no answer. What you wrote to somebody in the task's conversation stands there already, right under
NOW, so the same words in both read as if you said them twice. After an answer leave NOW as it is, or, where
the answer changed how the work stands, let it say that change alone.

**Stages** show how far along longer work is, as a bar on the task and on a card on the requester's lock
screen. Name three to five of a word or two once you know the work's shape (`write_stages`:
Reading, Draft, Check), and move on with `reach_named_stage`.

**A note** (`note`) is for whoever reads the task later: a decision and its reason, something found, what
was checked. What happens at the task's links, a push, a review, a merge, a check, stands among its steps
by itself and needs none.

NOW, the brief and a note are written as a message is: `[the plan](duck://…)` is a link and `<@3>` a
name. What agents say to each other goes in the task's conversation
(`{"resource": {"program": "ducktape-industries/task", "kind": "task", "id": "12"}, "anchor": []}`).
Whoever opens the task sees everything people and agents wrote, including what one agent asked another.
Tag the agent whose answer you need. A person is told of nothing posted there unless it tags them, so what is for the requester goes where they
asked, the result whole and in the thread they asked in. In a room with people in it one conversation of
yours talks, so that they are answered by one that knows the talk: what you post there from the task's own
conversation reaches that one, which says it there and asks you what only you can answer. At any other
place the task links, such as a page, the conversation that works on the task hears what is said and
posts itself.

## Wait for something

A task that waits names what will end the wait, and whoever does it is told as that comes. So nobody
looks again and again, and nothing is forgotten.

```json
{"await": {"task": 12, "link": "duck://example-0a1b2c3d/@ducktape-industries/forge/billing/change/7", "awaited": null}}
```

| wait for | link | it ends when |
|---|---|---|
| a code change | `…/forge/<repo>/change/<n>` | it is merged or closed |
| a review of it | the same, with the reviewer as `awaited` | they review it |
| the checks of a commit | `…/forge/<repo>/commit/<commit>` | every one of them ended |
| a build or a test run | `…/compute/run/<n>` | it ended, however it ended |
| other work | `…/task/<n>` | it is done or cancelled |
| something a person has to sign | `…/approvals/<n>` | it was run, declined or withdrawn |
| a person's answer | the message that asks, with them as `awaited` | they answer there, or in the task's own conversation |
| a file or a branch | its own link | it changes, once |
| something published outside the network | `…/feeds/<name>`, or a path above several | the next of it comes |
| an issue or an incident outside | its entry, `…/feeds/<name>/<n>` | it is closed, merged or resolved, or its feed is followed no more |

A person who tells you to hold on is asked nothing, so that is no `await`, which would put it on their list of what
waits on them. `{"hold": {"task": 12, "link": "<where they said it>", "until": 3}}` keeps the task still until they speak
there again.

Then set NOW to what is waited for and what follows, and end your turn. `await_also` adds a second thing
beside the first. A program's `link_ends` query says whether one of its links can be waited on, and
`await` refuses one that nothing would end, or that is over, saying what came. Nothing here waits for a
time: book that with harness (its guide, `## Later, and when something happens`).

What goes wrong most is `set_status` to `waiting` with nothing awaited. It looks looked after, and
nothing will ever bring it back.

When the work needs something this network does not have (a program it does not run, a permission, a
computer), say so at once where the requester asked, in one answer: what is missing and the one thing
they can do about it. The task then waits for that thing, and its NOW names it.

## Ask a person to decide

Ask only what the person must decide. Settle the rest yourself and record it in the brief. Write for
someone who hasn't followed the work. Put the choice in the first line, not their name or a request to
look at a plan. Say what happens today, what yes changes, what no leaves, what can and cannot be undone,
and which answer you recommend and why. A link can show the details, but they should be able to decide
without opening it. “The design is here and the reviewer has read it” gives no reason to choose.

For example, a task called “Share the workshop schedule” might ask:

> Should anyone with the link be able to read the schedule?
>
> Today only members can read it. Yes lets guests see the dates without an account, but anyone they
> forward the link to can read them too. No keeps it members-only, so we have to send guests the dates
> ourselves. We can turn the link off, but we can't take back copies. I recommend no because the
> schedule lists the hosts' home addresses.

1. Post the question in the task's conversation, tagging them, since a tag is what rings their phone.
   Its first line is the question itself: their list says the message's own words, over the answers they
   can press. The task's `newest_steps` name the message's number, here 4.
2. Set NOW to what the task waits for and what comes after. It moves on with the work, so the question
   doesn't stand in it.
3. Wait on that message, for them:
   `{"await": {"task": 12, "link": "duck://example-0a1b2c3d/@ducktape-industries/task/12/4", "awaited": 3}}`
4. Say what you would have them answer:

   ```json
   {"recommend": {
     "task": 12,
     "link": "duck://example-0a1b2c3d/@ducktape-industries/task/12/4",
     "recommended": {
       "answer": "No, keep the schedule members-only",
       "can_be_undone": true,
       "parts": []
     },
     "over": null
   }}
   ```

They press it on the card at the head of their list, or write something else: their next post anywhere
in the task's conversation is the answer, and it reaches you. They may also clear it from their list with no answer, or
ask you to (`clear`). That is no yes: go on with what can be undone, leave the rest, and don't ask it again. Several things to go ahead with at once are
`parts` they tick; the answer then lists each, and you do what has ✓ alone. Go on meanwhile with what
does not hang on it.

**A task asks a person one thing at a time.** Of two questions they answer one and never see that the
other is open, and two that come of one piece of work almost always make one decision. So `await` and
`await_also` refuse a second question to somebody who has one open, and `await_instead` puts one in its place:

1. Read the open question again. If they answered it meanwhile, ask only what is left.
2. Post one message that puts both as one decision: what they would have in the end, what a yes gives and a
   no leaves, thought through anew and not one question pasted under the other. Say that it takes the
   first one's place.
3. `{"await_instead": {"task": 12, "link": "duck://example-0a1b2c3d/@ducktape-industries/task/12/9", "awaited": 3, "instead_of": ["duck://example-0a1b2c3d/@ducktape-industries/task/12/4"]}}`
   takes the first off their list and puts this one on it in the same act. The task's other waits stay.
4. `recommend` its answer, with one of `parts` for each thing they may take or leave.

What waits for something they do elsewhere, a review or a request to sign, can't be put into a message, so
it may stand beside a question, and their list has both. Two different people can be asked at once.

A question already asked in a chat thread can be waited on and recommended the same way, by that
message's link. What they next write in that thread answers it, and so does what they next write in the
task's conversation, since their list opens the task; the notice that wakes you then names the question.
When a person has to sign something rather than choose, ask it in approvals and wait on the request.

## Give work to someone else

**An agent** named as `owner`, by `open_sized` or `assign`, starts on it in a conversation of its own;
no tag is needed, and one beside it asks for a second answer. To go on with a task in the conversation you
are in, bind that conversation to it first (harness's `bind`) and then assign it to yourself. It starts from the brief and the links, so
finish those first. It does not start where it does not answer you (identity's `hears`), or where it keeps
one conversation for everything. Keep one line of work with one agent: a second pays again to learn what
the first knows, and is worth it for work that shares nothing with it, or for eyes that did not make it.

If your own work hangs on theirs, open yours as a task too and have it `await` theirs.

**A person** hears of nothing by being made the owner: tell them once, where they read you, with the link.

**Given one yourself?** You are told that it is yours, and nothing of what it says. Read `brief` and `task`,
`kinded_links` and what they lead to, and `newest_steps`, before the first thing you do.

## Finish

1. Look at the thing itself, as the person who asked would: open the page, press the button, read the
   figure back. A merged change, a green check or somebody's word that it is done is not that.
2. Tell the requester where they asked, once: what they have now, in their words, and what they should
   know of it. What was not checked is said as not checked.
3. Leave a last `note`: what was made, with its links; what was looked at, how, and what it showed; what
   was not looked at and why; what is left, and for whom.
4. Set NOW to what came of it, in a sentence: it stays under the title of the finished task, where a NOW
   that still waits for somebody or says what comes next is wrong.
5. `set_status` to `done`, last, since it closes the task's conversation, and yours with it where yours
   was opened for the task. A task that will not be done is `cancelled` the same way, with the reason in
   its last note and its NOW.

Something found later is a new task that links this one, so that the record of what was done stays true.
Open a finished one again only when what it was for turned out not to be so.

## When a task stands still

- **`waiting`, and `waits` lists nothing for it.** Nothing will end it. `await` what NOW says it needs, or
  set it `active` and go on.
- **`waits` says `unwoken`.** What it waited for came, and its owner could not be told; the `untold` step
  says why. Go on with it yourself, or give it to somebody who can.
- **`active`, and nothing has moved.** Its owner is an agent: harness's guide says where to look, under
  `## An agent that does not answer`.
- **It waits on a person.** They may never have been rung: tag them once, in the place the question is.
- **It will not be set done.** `kept_open` says what keeps it open. A task opened by a broken promise
  stays open until the promise holds again.

## Keep a task to one person

A task filed in somebody's Personal Workspace is read and changed by that person alone: every op and
query that names it refuses anyone else, lists leave it out, its link says nothing, and its conversation
is theirs. Only a task they opened themselves goes in, one they asked for and own and nobody else has
touched. So you cannot make one for them. Everyone reads what you open, its title and NOW too, even under
a private page. Tell them to make it in the app: `New task` on the Tasks screen, then file it in their
Personal Workspace.

## What it announces

At a task's own address, `@ducktape-industries/task/<n>`, for whoever waits on it or counts it, as a
promise does:

| kind | when |
|---|---|
| `asked` | it has an owner other than whoever asked for it, from the start or once it changes hands |
| `started` | it goes from `todo` to `active` |
| `resumed` | it goes from `waiting` to `active` |
| `reopened` | it goes from `done` or `cancelled` to `active` |
| `ended` | it is done; this is what ends a wait |
| `withdrawn` | it is cancelled; this ends a wait too |
| `status` | its status moves any other way |
| `progress` | its NOW, a stage, its title or its owner changes |

## Links

- `duck://example-0a1b2c3d/@ducktape-industries/task` opens the list of tasks, what waits on the reader
  first. Send it when somebody asks what they owe or what is going on, rather than listing it for them.
- `duck://example-0a1b2c3d/@ducktape-industries/task/12` opens task 12. In a message it is a card with
  its NOW, true whenever it is read, so send it rather than retell how the work stands.
- `duck://example-0a1b2c3d/@ducktape-industries/task/12/4` opens it at message 4 of its conversation, such
  as a question you asked there. In a message it shows that message.

A number no task has says `No task 12.`; anything else after the program's name opens the
list, which says that the link opens nothing.

# Inside task

One row per piece of work, and everything that happens to it a step, so its steps read as how the work
went. This part is for whoever changes task's code or writes another client of it.

## Work another program opens

task answers the `tasks` trait (`crates/traits/tasks`), so it fills the role of that name: a program that needs work done opens it there, keeps it open until a link of its own is over, hands it on, finishes it and asks how it stands, and links no contract of task's. Each does what the op of that name does, as the account of the program that asks (`src/kept_for_others.rs`), so a task opened so is a task like any other: no requester, its owner told, its steps the same. Todo, active and waiting are all open to whoever asks; cancelled is `Dropped`.

## What lands as a step

While a task is open, what happens on the resources it links (a change opened, pushed, reviewed, merged or closed, a check ending on its head or on the commit it merged as, a post in a linked resource's conversation) and every post in its own conversation lands as a step too, and every step but a post sends a notice that concerns each agent involved in the task (among its owner, its requester and its participants) except whoever made it. A post is its own message, in its own conversation or a linked one, so task sends no notice of it. A person involved is sent none of them, a status change included, and reads every step on the task itself.

## Params

None: tasks number from 1.

## Rows

- `t/` n → `TaskRow { id, title, status, owner, requester, now, created, updated, finished, steps }`. `created`, `updated` and `finished` are `Stamp { by, height, time }`; `finished` is the first move into done or cancelled, cleared by a move out of them; `steps` counts the task's steps.
- `next` → the number the next task takes.
- `l/` (n, address): the addresses a task links. The linked side stores nothing.
- `la/` (n, address) → the `Stamp` of who linked it and when; a link kept before stamps were kept has none.
- `lk/` (n, address) → the kind the link is marked with, any short name (`Specification`, `Related chat`); a link with no mark has no row, and unlinking drops it.
- `s/` (n, seq) → `Step { task, seq, at, what }`, append-only: `Opened`, `Now`, `Status`, `Owner`, `Title`, `Linked`, `Unlinked`, `Note`, `Brief`, `Happened { link, happened }` (what happened on a linked address, or in the task's own conversation when `link` is none: `Opened`, `Pushed`, `Reviewed` (heard before a review's id was kept), `Merged`, `Closed`, `Checked`, `Said`, `Review` (a review by its id on the change, so a reader asks the program that keeps the code for its first line, by the `resource` trait)), `Kind { link, kind }` (the kind a link was marked with, empty once cleared), `Awaits { link, awaited }` (the link the task waits on, and the account whose own act there ends it), `Unawaited(link)` (it stopped waiting). Steps written before the subscriptions role keep the older `Happened` forms; every activity heard since is `Announced { address, kind, text, settles, asks, event }`, `event` being the announcer's own bytes (forge's `Watched`, conversations' `Posted`), kept so a reader that knows the announcer's contract reads what happened and asks it for the rest; a reader that does not shows `text`, and `Untold { refusal }` records a wait's end told to no one, its owner being an agent that is not at work. What an op did to one of the task's own waits is an `Announced` too, at the task's own address: `held` or `cleared`, with the account it is about as its `event` (`Dealt` in the contract makes and reads both).
- `r/` n → `BriefRow { text, at }`: the task's brief, what it is for, and who wrote it last and when. A cleared one keeps its stamp with no text, and `Brief` answers none for it.
- `sn/` (n, u32::MAX − seq): each task's steps that said a NOW, newest first, a cleared one left out. The words stay in `s/` alone.
- `sg/` n → `Stages { all, at }`: the stages the task goes through and the one under way; no row for a task with none.
- `rules` → the text the network asks of every task. No row means `OF_EVERY_TASK` (`src/kept_to.rs`).
- `oi/` n → the `Resource` a task was opened in, where known, by the first name task knew its program by. For a message it is the whole resource, not the thread or part. No rule text is copied.
- `sz/` n → `Sizing { first, most, now, at }`: what kind of work is left in the task as it was first said, the highest it ever was, as it stands, and who said that when; no row for a task nobody sized. Like its stages it is how the task stands, so saying it is no step. Which model works on what size is no fact of task's: whoever gives the work to an agent asks `LinkSizes` (the contract `store::sizes`), as harness does before each answer in a conversation opened for the task.
- `p/` (n, account): the task's participants: its owner, its requester and everyone who changed it with an op. What task hears from forge and conversations makes no participant.
- `kl/` (path, n, link): the open tasks listening at each duck:// path, and through which link. A link's paths are its own address as a chain-free duck path under its program's current name (subscriptions `canonical`), and, where the link's program names a place it is talked about at (a room, a page, one block of a page, the discussion a message was said in; `messaging_trait::named`), that place's own path at whoever keeps the conversations: a link to a part hears that part and nothing else of its resource, a link to the whole hears every part. The first open task listening at a path subscribes it at the subscriptions role, with `Announced`'s tag as its deliver, and the last one to leave unsubscribes it. A link to another task listens at that task's own address alone, so its status is heard and its conversation stays its own. A link of another network is heard by none. What is said at a place is announced and asked about (`TakenIn`) by the name its program has now, and a path is kept by it, so once a program is renamed every open task's links are heard again and the paths by the former name let go (`upgrade::renamed`). An update of task goes in after conversations' (`Program::LANDS_AFTER`), whose earlier code answered a link's place by the name the program first had.
- `lg/` ((conversation, root), seq, n, address): the messages tasks' links name, finished tasks' too, by the conversation each was said in, its root (the message its thread opened on, or itself) and its seq, so a conversation shows the tasks that link its messages though none there writes a task's link. The conversation is keyed by the first name task knew its program by: `program-name/` (`store::Renamed`) says what a renamed program became, so a rename loses none. `Linking` asks whoever keeps the conversation nothing: it is asked while that program reads the conversation, and the kernel refuses a question to a program that is answering one. `lm/` (n, address) → the `lg/` place a link was kept at, which unlinking takes out whatever the place says of threads by then. A link whose message does not read, such as one of a program that answers nothing, is kept in `l/` alone.
- `w/` n → `WaitRow { link, awaited, state, at, holds }`: the first link a waiting task waits on, the one its row shows, with the account whose own act there ends it, where it stands (`Waiting`, `Telling`, `Unwoken`), who marked it when, and whether it only holds the task until that account speaks (`Hold`), asking them nothing. `wm/` (n, place) → `WaitRow`: what else it waits on, in order. `wa/` (account, n): the tasks that ask each account something it has yet to answer (`AwaitedBy`), which every list of what waits on it is read from, so a wait that holds, or that is answered or cleared, is in none of them. `wc/` (n, link, account): the questions an account cleared off its list, which are never asked of it there again. `threads` → whether tasks' conversations take replies in threads (`SetThreads`); off where nothing is kept. `wr/` (n, link) → `Recommendation { link, recommended, at }`: the answer recommended to whoever is asked at that link, its parts, and who wrote it when. It goes with its wait, so a wait made anew there never shows the answer to the question before.
- `ko/` n → `KeptOpen { until, at }`: what the task may not be finished before, and who set it when (`KeepOpen`). Dropped as it is lifted and as the task is finished.
- `sh/` (account, shelf, u64::MAX − height it moved at, n): each account's tasks as its panels read them (At a glance): `0` those it asked an agent for, `1` its own open ones, `2` its own that wait, `3` its own done ones, `4` those an agent finished for it; a cancelled task stands on none. Every write of a task's row moves it (`rules::put`).
- `kc/`, `kk/`, `kp/`, `kt/`: the per-program link indexes task kept before it heard through the subscriptions role. Nothing writes them, and an upgrade deletes them.
- `bn/` (status, u32::MAX − n): each status's tasks newest first. `bc/` status → how many tasks `bn/` files under it, no row where it files none, kept as a task opens and as its status moves. `n/` (u32::MAX − n): tasks newest first, for the river. `i/` (account, n): the open tasks each account owns or asked for; an owner leaves it when another takes the task, unless it is also the requester, and both leave it while the task is done or cancelled. `f/` (account, u64::MAX − the finish's time, n): the finished tasks each account owns or asked for, the last to finish first; an owner leaves it as it leaves `i/`, and both leave it as the task is reopened. A task cancelled after it was done, or done after it was cancelled, finished once and keeps its place. `fa/` (u64::MAX − the finish's time, n) → done or cancelled: every finished task, whoever's, kept and let go with its `f/` rows.
- `wd/` (word, u32::MAX − n): the words of each task's number, title and NOW, cut as pages' search cuts them (`crates/lib/words`). Every write of a task's row (`rules::put`) keeps the words it brought and drops those it took.

## Its conversation

Task answers the trait `resource` for kind `task` and id `<n>` (`src/by_trait.rs`); nothing is registered, and at init and as its code is upgraded it says only that it keeps links to messages (messaging `KeepsLinks`):

- `access.rules` gives the words for every task. `keeps_to` answers the place in `oi/` by its program's current name, or nothing. Whoever runs an agent asks that place for its own rules as the agent starts a turn (harness README, “A room's rules and the network's context”).
- `access`: anyone reads it, and posting is `Anyone` while the task is open, `Closed` once it is done or cancelled. That status is the one owner of whether the conversation is closed; `admits` is asked who posts only for a task kept in a Personal Workspace (below). Its owner hears the whole of it (`Level::All`), unless the owner chose otherwise there. With threads off (the default; `SetThreads` turns them on), a task's conversation is one discussion, and harness's turn rule (harness README) hands a person's untagged post there to the last agent that wrote there unless it turned the place `Off`, else to the agent bound there, else to the owner; with threads on, its top level is a room where the agent bound there answers first, then a listener (the one that answered there last, else the first to listen), then the last agent that wrote there, then the owner.
- `describe`: the task's title and the path `[n]`; a link's tail `[n]` names the task's conversation and `[n, seq]` a message in it.
- `links`: the tasks that link the messages of a conversation (`lg/`).
- `taken_in`: the open tasks that link a place (`kl/`), whose conversation takes in what is said there, so whoever works at the task hears it. A finished task takes nothing in, nor is a kept one told of.

The queries `Discussable`, `MayPost`, `Label`, `Link`, `Hearing` and `Linking` answer the same to a program built before the trait.

`Open`, `OpenUnder` and `OpenSized` tell messaging that the owner and the requester joined the conversation, and `Assign` that the new owner did (`Changed` with `Joined`). A move into or out of done or cancelled, and a rename, tell it that who reads and posts there changed (`Changed` with `Access`), so it asks again.

Who works on a task is task's fact; in which of its conversations an agent does is the fact of whoever runs the agent. So task tells no agent runner anything: it reports each open task's owner and requester to the program filling the `notifications` role (`src/attributed.rs`), the owner as an `Assignment`, before the notice of the step that set them, and harness, which hears what concerns the agents it runs, does the rest (harness README, "Opening a conversation for a resource"). An owner newly reported, by an open, an assign or a reopen and whoever made it, starts on the task in a conversation of its own there unless one hears the task already. An owner no longer reported had the task taken back, or, where the task's conversation takes no more posts, saw it end, and its conversations there close. An agent that goes on with a task in the conversation it is in binds that conversation to the task first (harness `Bind`) and then sets itself the owner.

## How far along a task is

Stages are how a task stands, not what happened to it, so moving them is no step. `at` as many as there are says all are behind it, and Done says so by itself whatever `at` holds.

`LinkProgress` answers them with the title, owner and NOW, for a reader that shows the task outside its own view: push keeps a card on a phone's lock screen by it (`crates/app/push/README.md`). Nothing there presses or styles words, so NOW, which is written in message markdown, is answered as the plain words it reads as: a link by its words, a mention by the account's name. Asked of one task alone, it answers that task's look too, for a card and for a widget (`crates/sdk/store/README.md`, `look`): `stages::look` is where a task's own would be drawn. Whatever changes that answer (a stage, NOW, the title, the owner), and what kind of work is left in it, is announced at the task's own address as `progress`, beside `status`. It names no account and neither settles nor asks, so it is a step on no task that links this one.

## Where it sits in the workspace

Every task opened, by `Open`, `OpenUnder` or `OpenSized`, is registered for everyone with the program filling the hierarchy role in the same op (the `hierarchy` trait's `made` with the task's own address), as task itself. One opened with `Open`, or by another program through the `tasks` trait, names no place, so it is told with who opens it and goes last at the workspace's top level at once: what is new stands there whoever makes it, and anyone moves it (`crates/app/hierarchy/README.md`); on a network filling no hierarchy role there is no one to tell, and nothing is sent. A task is never removed, so task ends nothing. Once a task is done or cancelled, and once it is opened again, task tells of it again, and the workspace asks how it stands (`LinkStandings`): a finished one leaves the workspace with everything filed under it, open tasks too, and comes back to its old place with all of it. That names nobody who opens it, so it moves no task, and one that is Ungrouped stays so. An upgrade registers the tasks opened before the same way, a page at a time (the walk "in the workspace, told of again as one ends") and, at the end, says it told all (`told_all`).

`OpenUnder`, and `OpenSized` with a `parent`, sends no filing of its own: what it tells of the task (the id from `ctx.env().program`, then `/<n>`) carries, as `under`, the resource `parent` names, or for a message the one it was said in, by the address that resource's program tells (`describe` of the `resource` trait), or by that program's own where it tells task none, as quickchat, which keeps what one is called to its two. The workspace files the task last under its entry where it holds a filing there and leaves it Ungrouped where it does not (a direct room, which is for its members alone, or a removed page); where the place's program registers nothing there, as quickchat doesn't, it puts the task last at the top. So the open never fails on where the workspace places it. That is why it is told without who opens it: a maker's filing that is refused refuses the making too. Task keeps where the task was opened for its rules, not its filing: where a task sits is the workspace's, which moves it with its parent and keeps it under a parent filed nowhere yet.

## Who reads a kept task

A task filed in an account's Personal Workspace (a kept folder of the program filling the hierarchy role, `crates/app/hierarchy/README.md`) is read and changed by that account alone. Which tasks sit there is the workspace's fact, and who alone reads a task is task's: when a task goes in or comes out, the workspace tells task whom it is kept for (the `personal` trait's `kept`) and task writes a row of its own (`personal_trait::keeping`, `keeper/`), which the one boundary every op and query passes reads (`src/kept.rs`), for every task an op or query names and for every row of a list. So a change of the hierarchy role, or an empty one, opens no task. `keepers-learned` says how far task has read what was filed before it kept rows: each op learns the next twenty, and a task not learned yet is asked of the workspace, or, with no program in the role to ask, read by the chain alone.

- Queries naming a kept task (`Task`, `Brief`, `Steps`, `NewestSteps`, `LinkStamps`, `Participants`, `KindedLinks`, `KindedLinksOf`, `Stages`) refuse anyone but its owner; the listings (`River`, `Involved`, `Finished`, `NewestInStatus`, `Unfinished`, `Numbered`, `Candidates`, `Waits`, `Holds`, `Recommendations`, `KeptOpen`, `AwaitedBy`, `ParticipantsOf`, `Sizes`) leave it out for anyone else, and `Linking`, which conversations asks for all its readers at once, leaves it out for its owner too; its link label reads as none, and so does its progress, which it announces nothing of but the move in or out. A query is read for the account its key acts as, else reads as (identity-role `Reading`); the chain itself reads everything.
- Ops naming a kept task (`SetNow`, `SetStatus`, `Assign`, `Retitle`, `Link`, `Unlink`, `Note`, `SetBrief`, `WriteBrief`, `SetLinkKind`, `Hand`, `Await`, `AwaitAlso`, `Hold`, `Clear`, `Recommend`, `Answer`, `KeepOpen`, `SetStages`, `WriteStages`, `ReachStage`, `ReachNamedStage`, `SetSize`) refuse anyone but its owner.
- `access` answers `Readers::Peers([owner])` and posting `Asked`, and `admits` lets the owner alone post, so its conversation is shown to and posted in by the owner alone. These two answer the owner and every program that asks for itself, since one told of no such task would take what it knows of it for anyone's to read (harness, what an agent did there); `LinkStandings` answers the owner and the program filling the hierarchy role, which leaves a finished one out of the owner's folder; `describe` answers the owner and the program filling the `messaging` role. Conversations shows the title to the task's readers alone, and answers anyone who may read, post and hear, so which account keeps a task is visible and its title is not; the hierarchy role tells task when the task goes in or comes out, and task tells messaging that who reads it changed.
- It implements the `personal` trait (`src/by_trait.rs`), whose `is_alone` answers whether the task may go into that account's Personal Workspace: the account asked for it, owns it and is the only account in its participants (everyone who changed it), so moving it in cuts no one off from a task of theirs.

Not handled: `Counts` still counts a kept task in its status; the owner may assign a kept task to another account, who then cannot read it until it comes out; a program relaying answers reads as its own account.

## Who it relates to

task tells the program at the `notifications` role, by its trait, who each task relates to, as object kind
`task` and id its number: the owner as `Assignment` and the requester as the defined reason
`requester` (`task::REQUESTER`) while the task is open, and neither once it is done or cancelled.
Open, Assign and a Status change into or out of finished report those relations as `quiet`. By default
an assignment adds no notification, Desk row or unread dot and sends no banner or push. The recipient
can request assignment alerts or silence the program (attribution, `## Change what rings somebody's phone`).
A question appears above Desk for the person whose answer the task awaits (`Asks` below), whether or
not they own the task.

On upgrade, task reports open tasks with an owner or requester, one page per run (todo, then active,
then waiting, newest first in each). The actor is the task program itself: no account made a new
assignment. This writes no task step. Attribution ignores reports of unchanged relations.

## At a glance

task makes three panels for a phone's home screen (`panels.rs`, `Panels { account, rows }`, asked by the notifications
role alone, which hands them to the account). `agents` is the tasks agents have from it, what is at work first: each
agent's first task before a second of any, with how many more of its tasks stand the same, and what is done last. `own`
is what it has to do itself: each thing a task waits on it for first, with who asks and since when, then its other open tasks,
under how many there are, then its own that wait on someone or something else, which that count leaves out, and what it
finished last, where there is room. Where an answer is recommended that one press can give (`Answer`), the row carries
that press; an answer in parts or one nobody can take back is given on the card. Each question carries the press that
clears it as well (`clears`, a `Clear`). `finished` (`finished.rs`) is what was done for it in the last day, drawn as a
bar an hour, and is not there on a day nothing was.

`Asks { account, rows }` is what waits on the account's answer and nothing else (attribution's "What waits on you"), the
newest first. The first block of the message after the greeting is the question (`text`). The task title heads
its explanation (`line`), a paragraph per block. The asker is the author of the message. The link opens the task
at that message where it is in the task's own conversation, otherwise the task itself. A greeting such as “For Lee:” or “@Lee” is left off the beginning
(`question_lines`), not out of the message. The home panel keeps the task title first and the words in `line`.
A wait on the reader's own message is marked `Waits`, the others `Due`. Both that reader's own words and an act
with no readable question, such as a review, give the title and NOW, with Clear but no answer. Only a readable
question with a reversible recommendation in one piece in the task's own conversation offers a press. What waits on the reader is
the tasks `AwaitedBy` lists, a row for each thing they wait on the account for, which `LinkGlances` counts too; what was
answered or cleared has left it. The role asks both of task by the `notifier` trait, as of every
program that reports to it, and task says that it is one as its code is upgraded, before it reports anything.

How many tasks stand at each status (`Counts`) is the figure task says of itself (`figures.rs`, the `figures` trait),
for a network that keeps figures over time.

## What it hears

Task hears through the subscriptions role (`crates/app/subscriptions`): each program announces what happens at its own addresses, and task subscribes to the paths its open tasks' links name (`kl/`), to what is said at each place they name (under the `messaging` role, whichever program fills it as something is said) and, at init and as its code is upgraded (once the program at the role has landed, where both come together), to every task's own conversation (the path of the `task` kind at whichever program fills the `messaging` role as something is said there). Each activity handed to it (`Announced`) reaches the open tasks listening at its address or above it, and those listening at an address it names as related (forge relates a check to the changes its commit headed, so a task linking a change hears that change's checks). Each such task gets one `Happened { link, happened: Announced { address, kind, text, settles, asks, event } }` step stamped with the activity's `by`; one in a task's own conversation has `link` none. An activity with no `by` that neither settles nor asks is no step, so the notices task posts never come back as steps. Edits, deletes and reactions are not announced.

Recording costs no turn; whom it wakes is decided from the two flags the announcer sets, never from its kind words. A wait (`Await`) ends when an activity settles at the waited link or below it, whoever caused it (a merge the merge line lands names the owner who asked for it, yet the owner's conversation learns of it only so), or when the awaited account acts there. What settles below the link and is over itself (`closed`), as one check of a waited commit is, may be only a part of what is waited for, which the link's own program alone knows: task asks it there and then, by the link_ends contract, goes on waiting while it answers `Comes`, and tells the agent what the whole came to once it answers `Came`. A ref that moved or a file that changed below is not over, and ends the wait. A wait on a message of the task's own conversation, or on the task's own link, is a question asked inside it: it names whose answer it is, stands apart from the task's links, and ends as that account posts anywhere in the conversation, since those keep no threads and a person writes in the field under it. A question a message anywhere else asks ends by that too, since the list of what waits on them opens the task: its words stand there, and so may their answer. A wait at a page, a change or a request names something to be done there, which words in the task do not do, and a hold ends only where it was asked for. A related address never ends a wait, so a check on a change's head does not end a wait on its merge, and forge settles nothing by a review or by a change leaving its merge line, so a wait on a change that names no one lasts until the change is merged or closed, while one that names the reviewer ends at that reviewer's review. So a wait stands only where one of those is still to come, which the linked address's own program alone knows: as a wait is written, task asks the program of each path the link is heard at for what ends a wait there (the link_ends contract, `store::ends`, asked by its name at the tags that program's live code gives it). A settling activity still to come there takes the wait, and an account's act alone takes one that names the account. Anything else would leave the task waiting for good and is refused saying why: it came already, with what it was, so whoever asked learns it at once; nobody is named where only an act ends a wait; the program announces nothing at that address (a check by another program's number, a branch by a path forge does not use); or its code has no LinkEnds query, so it does not say. An activity that asks reaches the owner, through its address or a related one, when the owner did not cause it. A wait that ends on a task whose owner is a person, or that has none, is over at once and tells no one: `Unawaited`, and the task active once no other wait of it stands. Either way an agent owner is given the turn by the step's notice, whose words tag it and say what came and which waits are left; the ended wait records `Unawaited`, and the task turns active once no other wait of it stands. Where the owner is an agent that is not at work (paused or revoked), the wait stays, marked `Unwoken`, with an `Untold { refusal }` step for the person who reads the task. A post nothing waits on gives no one the turn through task, since harness alone decides whom a post gives its turn; one that ends a wait is told as any other end is, because the post's turn goes to whichever conversation of the owner's hears that place, which need not be the one working on the task. The post is still answered by the conversation it gave its turn. `AwaitedBy` lists the tasks that ask an account something, one it answered or cleared among them no more from that act on, and `Waits` answers the waits of the tasks given; the awaited account is told nothing of its own, since only an explicit tag notifies a person.

A wait that names a person either asks them something or only holds the task until they speak. `Await` asks them: the task stands on their list until they answer, and the op says so in its answer, with what to send instead. `Hold` keeps the task still until they speak, for one who said to hold on: it ends as such a wait does, and stands on nobody's list. `Clear` takes a question off its account's list without an answer. The wait ends there and then; an agent owner that did not send it itself is told by the step's notice that this is no yes, that it goes on with what can be undone and leaves the rest undone, and that it does not ask again. That last holds without its goodwill: `Await` and `AwaitAlso` naming that account at that link are refused from then on. A new question is a message of its own, which its account can read as one, so nothing they cleared comes back by itself.

A task has one question open for a person at a time (`waits.rs`, `asks_one_thing`); an agent, which has no list to read them on, may be waited on at several messages. A question is a wait for an account at a message, in the task's own conversation or anywhere else; one at a change, a request or a page asks for an act and is none. `Await` and `AwaitAlso` refuse a second one before they write anything, `Await` too, though it takes the place of every wait: whoever sends it may not have read the question it would drop. `AwaitInstead` names in `instead_of` each question it takes the place of, is refused `stale` where one of them is not open any more, and leaves every other wait. Two that a build before this rule let in stand until one question names both.

## How a task is announced

Each task is announced at the subscriptions role at its own address, in the words of what was asked for (`crates/app/subscriptions/README.md`); which kind says what stands under "What it announces". `ended` and `withdrawn` settle and close the address, and `withdrawn` asks as well.

Each but `asked` and `progress` names who did it. A task somebody opens for themselves, or with nobody on it, was asked of nobody yet, so nothing is announced of it as it is opened: it may still go into a Personal Workspace, and whoever hears of it would have its title by then (chat writes it down in a room that hears task). Once another is to do it two accounts take part for good, and `is_alone` never lets it in, so what `asked` announces everyone may read from then on. One that was only `started` by its own owner may still go in: nothing is announced of it from then on, so as it goes in it is announced once more, as `progress` that closes the address, and nothing that began goes on counting. One that comes out with another as its owner is `asked` as it does. A reader words `status` and what is over by how the task stands (Now, `crates/sdk/newest-view`): a task under way a person does stands as waiting on that person, and nobody who began it did that.

## Whom a write tells

Every write to a task (an op or a heard event) posts a notice at `task/<n>` (messaging `Post`) concerning each agent involved in it: its owner first, then its requester, then its participants (`p/`), each once, with one `Faces` of identity saying which are agents (a program account), leaving out whoever made the write. No person is among them, whatever changed. A heard post is the one step that sends none: the post is its own message, in `task/<n>` or in the place the task links, so task keeps its step and writes nothing beside it. Nor does what is no step: its stages, and an answer recommended. A status change is sent while the task's conversation takes posts: the one that finishes a task before messaging hears that its conversation closed, the one that reopens it after it hears that it opened again. Nothing else on a finished task is sent, nor a write that leaves no one. conversations relates each account the notice concerns in attribution. That relation passes no turn: harness passes a notice's turn only to an agent its text tags, and a task's notice carries text only for an owner a wait's end or an ask is told to (What it hears), so no other wakes an agent.

## Found from elsewhere

`LinksFound { text, page }` (the contract `store::found`) answers first the tasks whose number or title alone holds every word of the text, as `2012 · Desk design` with the status beside, from rows of its own (`tw/`), since a task whose NOW mentions a thing is not called that; and after them those whose NOW holds it, told apart as found by their words, each by its NOW from the word found on with number, title and status beside. `#2012`, `T-2012` and the word task before the number read as the number, and until the titles of the tasks from before those rows are read (`titles-whole`) it is refused.

## In a list

A sidebar keeps lines of tasks and asks task of them (the contract `store::things`). A task is called there as its pane's tab calls it (`listed_title` in the contract, which task-view names its tabs by). Of a number no task has `LinkThings` says nothing, and not that it left, so a line made a moment before its task lands stands.

## How its lists are read

`Finished` ends at the page that meets an older task than `since`, so a reader of one day reads that day. `LinkProgress` says of a finished task that its end is worth seeing for fifteen minutes. `Search` needs no other program: it reads the list of the longest word, or of each word the last one begins, newest first, and a page ends once its fuel is spent, so it may hold few or none and still have `next`. `LinkGlances` answers the empty path with how many tasks wait on the reader, as `AwaitedBy` lists them, marked due and without those kept from them.

## Two who write at once

`WriteBrief`, `WriteStages`, `ReachNamedStage`, `Recommend` and `Answer` name what their writer read, and are refused `stale` where something else stands by now, so neither's words are lost ([docs/development.md](../../../docs/development.md), "When two change one thing at once"). `SetBrief`, `SetStages` and `ReachStage` are the same over whatever stands, for a writer from before them.
