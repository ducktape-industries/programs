# triggers

A trigger is a condition somebody set on one of the network's figures: more than 20 orders waiting at any
shop, a disk with less than 10 GB free, an op refused more than one time in five. Metrics reads the
figures every five minutes, of any program that runs, and nobody prepares anything in that program. The
moment a trigger is met, the agent it names is woken in a conversation of its own with what crossed which
limit, how it went until then, what went live around that time and what was found before. It finds the
cause and mends it. It isn't told again while the trouble lasts, and it hears once it is over.

There may be hundreds. Whoever looks after them puts each in a group, by names of the network's own: after the
parts of a shop, of a school, of a company. The screen parts its list by how each stands or by those groups, and
finds one by its words, its figure, its group or whom it wakes.

A trigger can say as well which question it answers, one of sixteen: whether something is alive, in time, without
failing and with room to spare, asked of the programs, the app, the computers and the network. What nobody
watches is found by it before it goes wrong.

A new network starts with a few, set in its founder's name together with its team: only such as are wrong on any
network, a laptop that sleeps at night among them. They are its own to move and to end, and no limit moves by itself.

## What to ask

What goes wrong lies in one of four layers, and the same four questions find it in each. `set_for` takes the
one a trigger answers as `question`:

| `layer` | `alive`: is it there, and does it do anything? | `in_time`: does it come before somebody waited too long? | `fails`: does it go wrong, though it comes? | `room`: is enough left of what it uses up? |
|---|---|---|---|---|
| `program`: the programs, and the agents, calls and builds that go through them | an agent that gives no answer, a trigger that is judged no more | an op or a message that makes people wait | an op that is mostly refused, a tool that never works | the memory of a program, an AI account's plan, the places for builds |
| `app`: what people open | it crashes | how long a screen waits for an answer | a question that is cut off | nothing: what a device has left never leaves it |
| `node`: one computer | a computer that says nothing | one that is behind the others, or whose ops come late | one that begins to follow the blocks again and again | its disk, its memory |
| `network`: all computers together, and what goes to others and comes from them | no block comes | blocks come slower than they should | what comes from outside is not read | the work in a block beside the time there is for it |

- **Go through `listed` by these sixteen to find a gap.** It names the question of each trigger. One nobody asks
  is a trigger to set, or has a reason that holds on this network, such as one laptop that is asleep each night.
- **Ask of each thing there is, not of a name.** The computers count ops, queries, disks and memory of whatever
  runs, so a trigger on such a figure with `things` empty also watches the program or the computer that comes
  tomorrow. Name things only where one of them is truly unlike the others, and say in `why` what makes it so.
- **The layer is the one it goes wrong in, not what caused it.** A screen that waits is of `app`, whichever
  program is slow to answer it: whoever is woken reads that in what crossed.
- **A question is about what somebody mends.** That a library has a new release is news. A trigger that only
  brings news says no question.

## Set one

Mina says: "last month the orders at the quay sat there for two hours, and I had to tell you."

1. **Find the figure.** `figures` of metrics lists what this network has, and `program` what it has of one
   program. Where none shows what Mina means, make one (metrics `define`): anything a program answers to a
   query can be one. A figure is named by its id, which no other figure ever gets: the number `define` answers,
   `acme.orders:waiting` for one that the code of `acme/orders` says itself, or a word like `ops` for what the
   computers count.
2. **See how it goes by itself.** Ask metrics `lines` for the last week or two. A limit belongs where the
   figure doesn't go on a day when all is well, and below what already hurts.
3. **Say which question it answers** (`## What to ask`), and look in `listed` what answers it already.
4. **Say what has happened.** `words` is one line in the language of those who read it, and stands as the
   title of everything that comes of it. `why` is what it means and where the limit is from. Whoever is
   woken a year from now has those two and nothing else of yours.
5. **Say how long.** `readings` is for how many readings in a row it has to be so, five minutes apart: 3
   leaves out what is over within ten minutes, and it is back after as many that say so.
6. **Say who mends it.** `wake` lists whom to ask in order. If none answers, the alarm comes to you.
   Name who can mend it, most often an agent. An agent that was narrowed to some accounts has to hear this program and
   you, since your words are what it is woken with: the refusal says which of the two its manager has to let in.

   ```json
   {"set_for": {
     "question": {"layer": "program", "asks": "in_time"},
     "terms": {
       "words": "Orders pile up at a shop",
       "why": "After half an hour people call theirs off. On a good day there are never more than 10.",
       "when": [{"figure": "17", "span": "reading", "is": {"over": {"number": 20}}}],
       "things": [],
       "except": [],
       "readings": 3,
       "wake": [7]
     },
     "in_place_of": null
   }}
   ```

   It answers the trigger's number, and as `absent` those of `things` that have no value now. That is right
   for one still to come, and for an op of which nothing came in the last days. Any other is a slip of the pen:
   metrics `standings` names each thing as it is written here.
7. **Put it in a group** (`## Put triggers in groups`), or it stands among those nobody finds by one.
8. **Look at `trigger`** ten minutes later. `judged` says when it was judged last, and `silent` why it isn't now.

Some conditions need more than one part, and all parts have to be so of one and the same thing:

- **More than usual**: `{"over": {"week_before": 2000000}}` over an hour is twice the same hour a week before.
  Add a part with a `number`, since twice nothing is nothing.
- **A few are slow while the mean is fine**: a figure that takes a spread also goes by its id with `@95`, what 95
  of 100 stayed under. A person feels the slow one, so for a time somebody waits set the limit on `op-time@95`
  and not on `op-time`.
- **A share of something**: `{"over": {"share_of": {"figure": "ops", "millionths": 200000}}}` is more than a
  fifth of what `ops` says of the same thing. Add a part with a `number` here too: one of two is half.
- **Something stopped**: `under` a number, over an hour or a day. What grows has no value over a day until
  metrics has read it for a whole one, so such a condition is met a day after the figure began at the earliest.

With `things` empty a trigger is about each thing there is and each still to come, so one on a figure of
all programs watches the program somebody puts up tomorrow.

To move a limit, set the trigger anew with `in_place_of`. Where it woke somebody for nothing, move it or end
it: one that is met every day and means nothing teaches whoever it wakes to look away.

`set` is `set_for` with no question. The trigger then goes on answering that of the one it stands in for. Either
way it stays in that one's group.

## Put triggers in groups

People look for a trigger by the part of their work it is about, and only they know what they call that. So a group
is a name of theirs, and this program knows none:

```json
{"group": {"triggers": [7, 9, 12], "group": "Orders"}}
```

- **Look in `listed` first.** It names the group of each trigger. Spell one that is there letter for letter, since
  `orders` and `Orders` are two. Where there is none that fits, ask what they call that part, or take the name they
  use when they speak of it.
- **A trigger is in one group or in none**, and a group is there as long as a trigger is in it. To rename one, send
  all its triggers with the new name. `"group": null` takes them out.
- **What was moved by mistake goes back.** `trigger` and `triggers` say in `filed` who moved each last, when, and the
  group it was in `before`. Send those with that group again.
- **Nothing else changes.** What a trigger is held against, whom it wakes and how long it has been met stay as they
  were, so move them as often as somebody asks.

## When you are woken

**Reply here to take the alarm.** The name on the alarm says who was asked, not who answered. If the
alarm still stands after 15 minutes without your reply, the next reading hands it to the next available
account in `wake`, finally to whoever set it. An agent investigating here keeps the alarm while it works.
Someone else's comment or an automatic notice is not your reply. Recording the cause with `found` stops
the handoff for silence.

You are in a conversation about this one time. If it has happened before, the first message gives the count
and up to five earlier alerts, newest first. It says how long ago each was, who wrote down what they found and
how their note begins, or that nobody did. Open the time for the full note. The count includes up to twenty
triggers this one replaced, following `in_place_of`. If the chain goes further back, it says “at least”.
Where a trigger was replaced while it was met, to move its limit for instance, and the new one is met from its
first reading, the two alerts count as one occurrence. You still see what was written on the earlier one.

1. **Find the cause, not only what crossed.** From the third time on, ask first what these cases have in
   common. Read the earlier notes and check what went live shortly before and what else is met now.
   Then ask the program itself; metrics `lines` shows any other figure over the same hours.
2. **Mend it.** Fix a shared cause once. If that is too much to do now, open a separate task for it.
   Do unasked what your own account may do, what can be undone and what costs nothing more. Ask
   for the rest once, of whoever decides it, with the cause and what you recommend.
3. **Stay with it until it is mended.** You are told here once the figure is back, and that alone mends nothing:
   an op that is slow each time somebody sends it is back as soon as nobody does. What crosses until you have
   written down what it was is said here too, without opening another alarm.
4. **Write down what it was**: `found`, as the last thing you do here, for the conversation closes once the
   figure is back and this is written, and what crosses later wakes somebody in a new one. Put the cause first,
   then the fix or a link to the task you opened. Say so too where you couldn't find it, or where it was nothing.
   If you learn better later, write it again.

If you are suspended meanwhile, or narrowed so that you no longer hear whoever set the trigger, it goes to the
next in `wake`.

## Find what no trigger watches

A question that no trigger of `listed` answers (`## What to ask`) is the first place to look. But most of what goes
wrong was never thought of. When somebody asks how the network is, or wants all of it looked over, metrics
`moved` answers what was far from the day before and from the same day a week before, whatever program it is of. Look into what you can't explain, and mend what is wrong. Where it would come again unseen, set
a trigger on the figure that showed it. `firings` with `trigger` null lists what went wrong lately and what it
was: two that keep coming back together most often have one cause that nobody mended yet.

Take such a look when it was asked for, never by yourself: whoever pays for your model pays for it too. Who wants
one every morning asks for that, and then you book the next as you end each (harness's guide,
`## Later, and when something happens`).

## What it announces

| address | kind | when |
|---|---|---|
| `<trigger>` | `set`, `ended` | it was set, or ended |
| `<trigger>-<n>` | `crossed` | it was met for the n-th time, or again before anybody wrote down what that was |
| `<trigger>-<n>` | `back`, `ended` | everything is back, or the trigger was ended while it was met |

A task can wait on either link: on a trigger until it is ended, on a time it was met until that is over.

## Links

- `duck://example-0a1b2c3d/@ducktape-industries/triggers` opens the triggers that stand, by how each stands or by
  its group. Send it when somebody asks what is watched here.
- `duck://example-0a1b2c3d/@ducktape-industries/triggers/7` opens trigger 7: its limits, whom it wakes, and each
  time it was met. Whoever may end it ends it there.
- `duck://example-0a1b2c3d/@ducktape-industries/triggers/7-2` opens the second time it was met: what crossed it,
  who has it, and what it was. Send it when you tell somebody of it.
- `duck://example-0a1b2c3d/@ducktape-industries/triggers/7-2/talk` opens the conversation about it.

Anything else after the program's name opens the list, which says that the link opens nothing.

# Inside triggers

No figure and no limit stands in this code. What a network watches is its own to say.

## How it is judged

Triggers hears metrics' `read` at the address of each figure a trigger stands on, which for `op-time@95` is
`op-time`: metrics reads the two as one. Hearing it only marks the figure
as due and books `Judge`, at one cost however many triggers stand on it, since whoever hears spends what the
announcer has. Each `Judge` judges one trigger in a run of its own and books the next. One that is refused comes
back as `JudgeRefused`: why stands on that trigger as `stuck`, and the next one's turn comes.

A trigger is judged by the first figure of its `when`. Each thing of it is weighed part by part, and another
figure is asked only for the things still in question. One part that isn't so makes the thing within its
limits. Where a value was not read, the thing is left as it was: silence is neither crossed nor back. Where one of
its figures ended or is not read now, the trigger is not judged at all. Nothing need tell this program so: a figure
that is not read announces nothing. `silent` is therefore asked of metrics each time a trigger is answered, and says
which figure it is and why; where all of them are read, it says why the last judging was refused (`stuck`).

A figure that a program's code says of itself comes to metrics within a round after that code runs. A trigger
can be set on it before that: where metrics has none by that id, the program is asked itself (`said.rs`), which is
how a new network has its first ones from the first minute. Until it was read such a trigger waits and is not
`silent`; a word no program says is refused.

As many readings in a row as `readings` turn a thing, and one that says otherwise begins the count anew. The last
reading looked at is kept for each thing, since the computers say theirs at different moments, so no reading
counts twice. A thing metrics lists no more is gone, and counts as back. `absent` names it, where the trigger does.

What crossed counts as back too once nothing came of it for a day: it was not read since, as the disk of a computer
that is off, or it is read and has no value in `newest`, `hour` or `day`, as an op that ran slow once. Metrics goes
on listing it, eight days what computers count and what an answer names for as long as it does. Its trigger would
be met all that time, and the next trouble would go into the conversation of the old one. What has not crossed yet
keeps its count over such a day, so an op that runs slow every other day is found as well.

So what falls silent crosses nothing by its own figures: metrics' `unread-for` shows it for a figure made of an
answer, and `silent-for` for a computer. A trigger can fall silent as well, and the one figure this program says of itself,
`ducktape-industries.triggers:unjudged-for`, shows how long the one that waited the longest was not judged. A
trigger on it finds the others: it stays met until each of them is judged again or ended. `longest_unjudged` names
the next one, and `trigger` says why in `silent`. It is one value of the whole network, for a list of all triggers
would be refused by metrics as soon as it goes on past a page. It answers only what this program keeps, for metrics'
`try` is itself a query, and a program can't be asked again before it has answered. And where metrics itself stops,
no reading is announced and nothing here is judged. Another program has to see that: a promise that `read` comes at
least every quarter of an hour at one of metrics' figures breaks once it doesn't (promises, "Measures").

## One time it was met

It opens with the first thing that crosses and is over once the last is back, or the trigger ends. What crosses
beside it meanwhile joins it. `found` is written whenever somebody knows, by anyone, before it is over or after. Met
again after it was over, a trigger is met anew where that is written, and where it isn't, the same time opens again:
that a figure is back doesn't say that its cause is gone, so one trouble has one conversation, however often its
figure comes back and goes again. It keeps its number and when it first crossed, so `firings` lists it by that.
Whoever has it is told all there is to know as at first, and a task can wait on its link again.

`holder` names the last account asked. It starts with the first of `wake` the trigger can wake: one who acts, and where that is an agent narrowed to
some, one that hears this program and whoever set the trigger. Identity is asked both, and `set` asks the same of all
of `wake`, but takes one that is suspended. Where it can wake none, whoever set it has it. While it lasts each
judging checks whether the holder can still be woken and hands it on if not. So does a reopening.

The same judging also looks for an answer once three five-minute reading intervals have passed since
asking. Several readings in one interval do not shorten the wait. There is no separate booking. `answer`
reads one page of the conversation from the last message checked. A reply from the holder since the ask
keeps this turn. Until that page reaches the newest message, silence is not known. Where `agents` runs,
it asks about work at this link by that holder. Work under way or waiting for a result gives the agent
another interval of 15 minutes. A model request no provider account has taken is not work on the alarm.

On silence it skips those who already let a turn pass, even on reopening the same alarm. It stops at the
last available recipient rather than starting over. An alarm that predates these checks starts with its
first crossing and all its messages. A new request on reopening starts after the words already there.
`found` ends the check for silence, not the one for an account that can no longer act.

## Its conversation

One time a trigger was met has a conversation at `firing/<trigger>-<n>`. Everyone reads and writes there and its
holder hears it. What is posted as it opens, opens again or goes to somebody else is a notice with work under way that
tags only the holder and says who is next if there is no reply. On a handoff for silence it names who did
not answer. The tag lets harness open a conversation for the agent if it has none there. Other messages are
plain notes. It closes once it is over and what it was is written down, so an agent that is still at it is not cut
off by a figure that came back by itself. A trigger has no conversation of its own.

What only helps to find the cause (how it went, what went live, what else is met) is left out of the first
message where it can't be read. Words that people wrote are said again with the accounts they mention by name,
so an old text calls nobody anew, and with who wrote them, so none passes for this program's own.

## Its question

What a trigger answers is said by whoever sets it and never worked out from its figure: the same one answers
another question by its direction and its limit, as `ops` over a number and under one. It stands beside
the trigger in a table of its own (`questions/`), and `Card` and `Line` carry it to whoever asks.

## Its group

Where a trigger is found is no condition, so it is none of its `Terms`: moving one sets nothing anew and leaves the
readings it has counted and the time it is met. The name stands for each trigger in a table of its own (`groups/`),
and a group is nothing beside the triggers that have its name, so none is ever empty and none has an owner. Since
anyone moves any trigger, its row keeps who did last, when, and the group before, also where it was taken out of one.
One that ended keeps its row and is moved like any other, so that renaming a group isn't refused because one of it
ended meanwhile.

## The list

`listed` answers all that stand in a line each, for a screen that parts, counts and searches the whole of them: it
leaves out `why`, which is longer than all the rest, and when each was judged, which moves for every one of them
every five minutes and would send the whole list again each time. `judged` answers that alone, of the few whoever
shows it has in sight.
Each `listed` page asks Metrics for each distinct figure it needs, also when that figure names a different
percentile. The view reads the pages and asks Metrics once per distinct figure for the names and units it draws.

## Rows

| Table | Key → value |
|---|---|
| `last` | the newest trigger's number |
| `triggers/` | trigger → `Trigger`: its terms, who set and ended it, when it was judged last, why its last judging was refused if it was, which things it names have no value, how often it was met, and which of those times is not over |
| `questions/` | trigger → `Question`, where whoever set it said one |
| `groups/` | trigger → `Filed`: the name of the group it is in, or none once it was taken out of one, who moved it there and when, and the group before |
| `standing/`, `ended/` | the triggers that are judged, and those that ended |
| `judged/` | (when it was judged last, trigger), of those that stand |
| `on/` | (figure, trigger): which are judged once that figure was read |
| `due/` | figure → `Round`: the block the next judging is booked for, the last trigger judged, and whether the figure was read again meanwhile |
| `watched/` | (trigger, thing) → `Watched`: a thing that crossed, or is on its way to it |
| `firings/` | (trigger, n) → `Firing` |
| `asked/` | (trigger, n) → `Asked`: when to check for an answer (none once answered), messages checked through, and who already let a turn pass |
| `began/` | (when it began, trigger, n) |
| `crossed/` | (trigger, n, thing) → `Crossing`: since when, what stood against which limit, and when it was back |

A program that is renamed keeps its triggers: as the rename lands, each that stands is written anew with the ids
of the program's own figures and the things that name it. What had crossed under the old name is back, and crosses
anew under the new one. A figure that ended is another matter: its id is never given again, so a trigger on it is
set anew, and its `judged` stays where it was until then.

## Its view

`triggers-view` reads every page of standing triggers (`listed`) and parts them by status (alert, not checking,
watching) or by group, in sections that fold. What is met stands first, in a group as well, and a folded
section says how many of its triggers are met and how many aren't judged, so nothing that is wrong is folded away.
Parting, counting and searching are the view's: it searches what a figure is called in the reader's language and
what each account is called, and neither is known here. While something is searched for, every section it is found in is
open, and the folds are as they were once the field is empty.

A wide window draws a table, and a trigger opens beside it. Only that table shows when each was judged last, so only
it asks `judged`, of the rows in sight. On a phone and in a narrow pane a trigger opens as a page of its own. It shows its limits, whom it
wakes and each time it was met; one of those opens with what crossed, what it was, and the way to its conversation.
Whoever may end a trigger ends it there. Setting one or putting it in a group is work, so an agent does it. What a
figure is called and in which unit it counts is asked of metrics.
