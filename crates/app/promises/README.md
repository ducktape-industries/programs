# promises

A promise is a sentence the people of a network agreed to keep, with a measure beside it: the nightly
backup is made every day, a question from outside is answered within a day, an approved change lands
within 20 minutes. Once agreed to it is kept by itself. What other programs announce is counted for and
against it, and where too many of the last few were not kept it is broken: it says so, and opens a task
for somebody who acts. That task stays open until the promise is kept again. An agent is woken when a
promise breaks and when it is back, and never in between.

A new network has none. What is worth keeping, and by how much, is its people's own to say.

## When to propose one

- **You brought something to where somebody wanted it**, and tell them that it holds now. A figure
  somebody worked for goes back unless somebody keeps it, so propose it in the same work.
- **Somebody says what should always be so**, or that something went back to how it was.
- **Nobody would notice** if it stopped: what fails in silence is what a promise is best at.

One thing to be reached once is a task, not a promise.

Before you change something, read `promises`: where the change would break one, look first for a way
that keeps both, and only then propose that promise otherwise and say what it costs.

## Keep something

Mina says: "the shop's backup has to be there every morning, last month we found out too late."

1. **Say the sentence.** `words` is what people agree on, in their language, and `why` how it was before
   and why it should stay so. A break opens a task with that sentence as its title, so it is read alone.
2. **Find the measure** ("Measures", below). Measure what somebody asked for, never whether a part of what
   does it is on: that the backup was made, not that the computer making it answers. A computer nobody
   needs may sleep, and one that says all day that it is there may do nothing else.
3. **Say how much of it.** `share` is how many of the last how many have to be kept: 9 of 10 lets one be
   late, 1 of 1 breaks at the first. Take it from what people said they want, not from what the last few
   came to.
4. **Say who takes it up.** `takers` lists whom to ask, in order. Name who can
   mend it, most often an agent.
5. **Propose it.** Here the agent that makes the backup says each time how it went:

   ```json
   {"propose": {
     "terms": {
       "words": "The shop's backup is made every night",
       "why": "In May it had stopped for nine days before anyone looked.",
       "measure": {"reported": {"by": 7, "seconds": 93600}},
       "share": {"kept": 1, "of": 1},
       "takers": [7]
     },
     "over": null
   }}
   ```

   It answers the promise's number. From then on it is counted and opens no work, so whoever agrees sees
   what it comes to.
6. **Look at `counted`** once something should have come. Where nothing did, an address or a kind was
   named wrong.
7. **Have it agreed to.** One member of the network's owners group (ownership's `owners` names them) sends
   `agree` for everyone. Ask one through approvals: the sentence itself, what breaking it opens and for
   whom, and how the last few went.

## Measures

`in_time`, `as_told` and `done` count what a program announces, and `reported` what one account says.

An address is a `duck://` path without the network, and a step written `*` is any one step of it, so
`@ducktape-industries/forge/notes/change/*` is every change of the repository `notes`. What stands below
or above such an address is not at it. A step that holds a `/` or a `#` is written encoded (`%2F`,
`%23`). The kinds are the words the address's program announces there, listed in its guide under "Announced"
or "What it announces".

- **`in_time`**: what begins at an address has to come to something there in time.
  `{"in_time": {"at": "@ducktape-industries/forge/notes/change/*", "begins": ["merge_asked"], "kept": ["merged"], "broken": [], "off": ["left", "unapproved"], "seconds": 1200}}`
  keeps "A change lands within 20 minutes once somebody asks to merge it". Begin where somebody starts to
  wait and call it off where they have their answer: an approval would count a change its author holds
  back on purpose, and one that `left` its line was told why. A clock runs at each address by itself, and
  one that runs is not started again. What comes in `broken` counts against it at once: what was asked
  for and could not be done. What comes in `off` calls it off uncounted, and so does any kind you did not
  name that closes the address, unless it was late by then. So name in `broken` what its program calls a
  failure, or it is taken for called off.
- **A beat** is an `in_time` that names one kind in `begins` and in `kept`: each one starts the next, as a
  report posted every day does. Each time that passes in silence counts against it, for as long as the
  silence lasts, and so does one that was silent from the start, where the address has no `*`.
- **`as_told`**: each announcement says by itself how it went.
  `{"as_told": {"at": "@ducktape-industries/forge/notes/check/after-landing.toml%23tests", "kept": ["passed"], "broken": ["failed", "errored"]}}`
  keeps "What is on main passes its tests".
- **`done`**: each one that begins becomes a task for the first taker who acts, and is kept where that task is
  done in time: "A question from outside is answered within a day". A cancelled one is not counted. As a
  proposal it opens no task, so nothing is counted before it is agreed to.
- **`reported`**: what no program announces, one account measures and says with `report`, a line of what it
  found each time. With `seconds` it has to say so that often, and its silence counts against the promise.
  An agent that reports books its next look each time (harness's guide, `## Later, and when something happens`).

Whatever somebody asked for (a build, a check, a task, an approval) is announced in the same five words by
every program that is asked (subscriptions' guide, `## What was asked for`), so one `in_time` fits them
all: `begins` `asked`, or `started` for what may wait its turn, `kept` `ended`, `broken` `errored`, `off`
`withdrawn`. It needs nobody to say that a part stopped: what was asked and is not over in time says it.

A promise may be about promises: `@ducktape-industries/promises/*/break/*` with `begins` `broken`, `kept`
`back` and `off` `ended` keeps "What breaks is mended within a day", and its takers hear when it is not.

## When one breaks

**Reply in the task to take it.** If the promise is still broken after 15 minutes and the person asked
has not replied, the task goes to the next available taker. An agent working in the task keeps it while
it works. An automatic notice or somebody else's comment does not count. The last taker keeps the task.

It opens a task, titled with the sentence, for the first taker who acts. If that task is still open when the
promise breaks again, the break goes there too, and its holder is told there which time it is. The brief links
up to five earlier tasks. Five breaks on the same task give one link, not five, and each link names the latest
break worked on there.

If the task is yours:

1. Read `breaks` and `counted` of the promise: since when, and which ones were not kept. For older work, ask
   `tasks` for the links by break number. Open the tasks to read what was done.
2. From the third break on, ask first what the breaks have in common. Fix any shared cause. If that is too
   much to do now, open a separate task for it. Find what changed this time and mend it too.
   The promise is back once `share.kept` of the last `share.of` since it broke were kept.
3. Record the cause and the fix or link the task you opened. You are told when the promise is back. Until
   then nobody can finish this task.

You can hand the task to somebody else. That choice stands even without a reply. If you put it down, it stays open with nobody on it until someone
takes it. Where its holder is suspended or revoked, it goes to the next taker by itself.

If the promise asks for more than people want by now, that is theirs to say: propose it otherwise.

## Change one, or end one

`propose` it otherwise with `over` naming the one that stands: that one goes on until somebody in the
owners group agrees to the other, and then ends. `end` keeps one no more, or takes a proposal back; what it
counted stays to be read.

## What it announces

| address | kind | when |
|---|---|---|
| `<promise>` | `proposed`, `agreed`, `ended` | it is proposed, agreed to, kept no more |
| `<promise>/break/<n>` | `broken` | it broke for the n-th time |
| `<promise>/break/<n>` | `back`, `ended` | it is kept again, or was ended while it was broken |

A task can wait on either link: on a proposal until it is agreed to or taken back, on a break until it is
over.

## Links

- `duck://example-0a1b2c3d/@ducktape-industries/promises` opens the list: what is kept, broken or proposed.
  Send it when somebody asks what this network keeps, or whether it all holds.
- `duck://example-0a1b2c3d/@ducktape-industries/promises/3` opens promise 3: how it stands, a square for each
  of the last few, who is on it. A member of the owners group agrees or ends it there. Send it when you ask
  for `agree`, and when somebody asks how it is kept.
- `duck://example-0a1b2c3d/@ducktape-industries/promises/3/break/2` opens promise 3 too; in a message it
  says how its second break stands.
- `duck://example-0a1b2c3d/@ducktape-industries/promises/3/talk` opens what people say of it.
- `duck://example-0a1b2c3d/@ducktape-industries/promises/3/change` and
  `duck://example-0a1b2c3d/@ducktape-industries/promises/new` open a page where a person writes a sentence and an
  agent they pick finds its measure and proposes it.

Anything else after the program's name opens the list, which says that the link opens nothing.

# Inside promises

No figure stands in this code: what is worth keeping is each network's own.

## How it is counted

Only the last `share.of` are kept. An agreed promise is broken as soon as more of them were not kept than the share allows, so no more than `share.of - share.kept` is needed for that and not all of the last few. From then on it is counted anew, and is back once `share.kept` of the last `share.of` that were counted since were kept. Each time it breaks is a row of its own, numbered from 1: since when, how the last few stood, how it was over, and its task.

Agreeing starts every clock anew: what began before it is not counted for the agreed promise, and what was counted of the proposal stays.

Nothing is counted in the run of whoever announces. `Announced` takes an activity down, at one cost however many promises it concerns, and `Count` counts it in a run of its own in the next block, in the order it came. The promises agreed to and the proposals have a line each, so no number of proposals keeps an agreed one waiting. A deadline is booked with the scheduler as its clock starts, and `Due` puts it in the same line: what came in time and was not counted yet is counted first. A count that is refused comes back as `CountRefused`; the next judges one by itself, and where that is refused too that one is passed over, and its promise says how often, why and when last (`passed_over`).

At one address the first clock of a beat starts with the promise itself, so one that is silent from the start is late too; where a step is left open, the first that comes there starts it. Late is counted as the time passes, and one that comes after all stays late and says when it came.

## What a break opens

`Tend` brings the work in line with how the promise stands. Anyone may send it, as often as they like; promises books it itself after each thing that may have moved it. The work is asked by the `tasks` trait of whichever program fills that role, so promises knows no other's name.

- Broken with no open task, it opens one: titled with the promise's words, linked to the promise, owned by the first taker who acts, or the first who is only suspended where none acts. It has no requester, so nobody is told but its owner. The trait's `KeepOpen` names `<promise>/break/<n>`, and the program that keeps the task asks promises whether that is over as somebody tries to finish it, so nobody finishes or cancels it by saying so, and no second copy of the answer can go stale. It can still be handed to someone else.
- For a break task it assigns itself, promises books `Tend` in 15 minutes. At that time it checks that the promise is still broken and the same account still holds the open task. It reads a page of the task conversation from the last message checked. A reply by that holder keeps the assignment for the life of that task. A different owner or nobody on it ends that check. An older task without a record of an automatic assignment is left alone.
- While more messages remain to check, or the holder is working on the task or waiting for a result there according to `agents`, it books another check in 15 minutes. A model request no provider account has taken does not count. On silence the next active taker who has not already let a turn pass gets the same task. If none remains, it stays put. A new break on the same unanswered task gives its holder a fresh 15 minutes; an earlier booking cannot shorten that. Individual cases of `done` keep their own due times instead: lateness already counts against the promise.
- Held by an account that is suspended or revoked, or that stopped with one above it the network suspended, it goes to the next taker who acts. promises hears that at identity's addresses, and there too that an account above it is another now.
- Put down by whoever held it, it stays open with nobody on it and is shown so, until somebody takes it. It is not handed out again by itself, since that would give it back to who put it down.
- Back, its holder is told and finishes it, having said what had broken it. Where nobody holds it, it is done.
- Broken again before that task is finished, it is the same task, held until the new break is over. `broken` tells its holder which time it is. The earlier tasks are in its brief already, since none was opened after it, and so is what to ask from the third time on.

A task stays with the program it was opened at, and is known by that program and its number, since the number alone would be somebody else's task at another. While it is open `work-at/` names the program, so once the vote gives the role to another, promises goes on asking the first of that task and opens the next one at the other. `task-at/` keeps the address of each break's task for good, and `tasks` answers it, under the id its program has now, to whoever links to a task or reads who has it. A break with a task and no row there is from before promises asked by the trait, when every task was opened at `ducktape-industries/task`.

promises is installed only where a program fills `tasks`. Where the vote empties the role later, a promise still breaks and says so, and opens nothing until one fills it and `Tend` is sent.

A promise never counts what is announced of itself.

## How what it says settles

`agreed` and `ended` at `<promise>` settle, with the `Promise` as their event, and `ended` closes the address; `proposed` does neither. `broken` at `<promise>/break/<n>` asks, with the `Break`; `back` and `ended` there settle, ask and close.

The text of each is one plain sentence that names the promise, for whoever listens: a room, another task, another promise. It is drawn as it stands, so it has no links in it and asks nobody for anything. What whoever holds the work is to know and do stands in the brief of its task.

## Its conversation

A promise's conversation is at `promise/<n>`: everyone writes there, also once it ended, and whoever proposed it hears it. Promises answers this by the `resource` trait to whoever keeps the conversations, and by `Discussable`, `Label` and `Hearing` to one that asks as before the traits.

## Rows

| Table | Key → value |
|---|---|
| `last` | the newest promise's number |
| `promises/` | promise → `Promise`: its terms, who proposed, agreed and ended it, its tally, how often it broke, which break is not over, and its open task |
| `standing/`, `ended/` | the promises that are kept or proposed, and those kept no more |
| `cases/` | (promise, address) → `Case`: what began there and is not over |
| `counted/` | (promise, n) → `Counted`: the last `share.of` alone |
| `breaks/` | (promise, n) → `Break` |
| `task-at/` | (promise, n) → the address of the task that break opened, or goes on in |
| `heard-at/` | (line, address, promise, work): who listens there. The first subscribes at subscriptions and the last lets go |
| `asked/` | promise → `Asked`: the break task and account promises asked, when to check, messages checked through and takers already passed |
| `work-at/` | (promise, work) → the addresses its work is heard of at: its task first, which names the program that keeps it, then its holder, its takers and each account above them |
| `heard-name/` | the programs those addresses name, so a rename moves none |
| `line/` | line → `Waiting`: its first and next number, how far the first was judged, and the block a count is booked for |
| `taken/` | (line, number) → `Taken`: what was announced, reported or came due, and when |
| `joined/` | promise → the first in the agreed promises' line that counts for it |

Nothing here is owned in the ownership program: a promise is everyone's, and who may change it is its ops' to say.

## Its view

`promises-view` lists what is kept or proposed, and opens one: how it stands, a square for each of the last few, who is on it with a way to take it where nobody is, those that were not kept, and when it broke before. With nothing counted yet it says that it is neither kept nor broken, and it always says when the last one came, since silence is not the same as kept. An owner agrees there or ends one, asked twice; anyone else reads who may. A new promise, or a change of one, is one sentence: finding its measure is work, so the sentence goes to an agent in a quickchat, whom it asks to propose it here. What each counted one is called is its own program's to say (`LinkPreviews`). Where a break's task is comes from `tasks` alone: the link leads there, whichever program fills the role by now. Who holds it, and the way to take it, are read in task's own contract, so they show for a task that task keeps and for no other. That a network keeps no tasks at all is said as `programs` answers it.
