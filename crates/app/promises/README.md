# promises

A promise is a sentence the people of a network agreed to keep, with a measure beside it: an approved change lands within 20 minutes, the nightly backup is made every day, a question from outside is answered within a day. Once agreed to it is kept by itself. What other programs announce is counted for and against it, and where too many of the last few were not kept it is broken: it says so at its own address and opens a task for somebody who acts. That task stays open until the promise is kept again, whoever holds it and whatever they say, and goes to the next in line when its holder is suspended or revoked. An agent is woken only when a promise breaks and when it is back.

A new network has none. What is worth keeping, and by how much, is each network's own to say, so no figure stands in this code.

## Keep something

1. **Say the sentence.** `terms.words` is what people agree on, in their own language, and `terms.why` what it was like before and why it should stay so. It is the title of the task a break opens, so write it to be read alone.
2. **Find the measure.** See below. Measure what somebody asked for, never whether a part of what does it is on: not that a computer answers, but that the build asked of it came in time. A computer nobody needs may sleep, and one that says all day that it is there may do nothing else. Read in the guide of the program it is about which announcements it makes and where, and what they are called.
3. **Say how much of it.** `terms.share` is how many of the last how many have to be kept: 9 of 10 lets one be late, and 1 of 1 breaks at the first. Take the figure from what people said they want, not from what the last few came to.
4. **Say who takes it up.** `terms.takers` in order: the first of them who acts when it breaks.
5. **Send `Propose`,** as any account. From then on it is counted and opens no work, so whoever agrees sees what it comes to. After a while read `Counted`: where nothing came, an address or a kind was named wrong.
6. **Ask for `Agree`.** One member of the network's owners group (ownership `Owners`) agrees for everyone. Ask for it through approvals, saying what it holds and what was counted so far. Agreeing to one whose figures are broken already breaks it at once.

To change one, `Propose` it otherwise with `over` naming it: the one that stands goes on until somebody agrees to the other. Where two promises cannot both be kept, look first for a way that keeps both, and only then propose one of them otherwise and say what that costs.

## Measures

A program is measured by what it announces through the subscriptions role. An address is a `duck://` path without the network, and a step written `*` is any one step of it, so `@ducktape-industries/forge/notes/change/*` is every change of the repository `notes`. What stands below such an address, or above it, is not at it. The kinds named are the `kind` of an announcement there; forge lists its own in its README under "Announced", and each program that announces does the same.

- `InTime { at, begins, kept, broken, off, seconds }`: what begins at an address has to come to something there in time. `begins: ["approved"]`, `kept: ["merged"]`, `off: ["unapproved"]`, `seconds: 1200` keeps "An approved change lands within 20 minutes". A clock runs at each address by itself, and one that runs is not started again. What comes in `broken` counts against it at once, however soon it came: what was asked for and could not be done. What comes in `off`, or an announcement of a kind you did not name that closes the address, calls it off and nothing is counted, unless it was late by then. So name in `broken` what its program calls a failure: one you leave out is taken for called off. Late is counted as the time passes, and one that comes after all stays late and says when it came.
- `InTime` whose `kept` names a kind that `begins` names too is a beat: each one starts the next, as a backup made again every day does. Each time that passes in silence is counted against it, for as long as the silence lasts, and one in `broken` starts the next as well. At one address the first clock starts with the promise itself, so one that is silent from the start is late too; where a step is left open, the first that comes there starts it.
- `AsTold { at, kept, broken }`: each announcement says by itself how it went. `at: "@ducktape-industries/forge/notes/check/after-landing.toml%23tests"`, `kept: ["passed"]`, `broken: ["failed", "errored"]` keeps "What is on main passes its tests". A step that holds a `/` or a `#` is written encoded.
- `Done { at, begins, seconds }`: each one that begins becomes a task for the first taker who acts, with a link to what came in, and is kept where that task is done in time: "A question from outside is answered within a day". One finished as cancelled is not counted. As a proposal it opens no task, so nothing is counted before it is agreed to.
- `Reported { by, seconds }`: what no program announces, one account measures and says with `Report`, a line of what it found each time. With `seconds` it has to say so that often, and its silence is counted against the promise.

Whatever somebody asked for (a build, a check, a task, an approval) is announced in the same five words by every program that is asked, as `subscriptions`' guide has it under "What was asked for". So one `InTime` fits them all: `begins: ["asked"]`, or `["started"]` for what may wait its turn, `kept: ["ended"]`, `broken: ["errored"]`, `off: ["withdrawn"]`. It needs nobody to say that a part stopped: what was asked and is not over in time says it.

Whatever comes from outside is measured the same way once a program announces it here. A source needs to know nothing of promises: it announces what happened, and whoever listens decides what that means.

## How it is counted

Only the last `share.of` are kept. An agreed promise is broken as soon as more of them were not kept than the share allows, so no more than `share.of - share.kept` is needed for that and not all of the last few. From then on it is counted anew, and is back once `share.kept` of the last `share.of` that were counted since were kept. Each time it breaks is a row of its own, numbered from 1: since when, how the last few stood, how it was over, and its task.

Agreeing starts every clock anew: what began before it is not counted for the agreed promise, and what was counted of the proposal stays.

Nothing is counted in the run of whoever announces. `Announced` takes an activity down, at one cost however many promises it concerns, and `Count` counts it in a run of its own in the next block, in the order it came. The promises agreed to and the proposals have a line each, so no number of proposals keeps an agreed one waiting. A deadline is booked with the scheduler as its clock starts, and `Due` puts it in the same line: what came in time and was not counted yet is counted first. A count that is refused comes back as `CountRefused`; the next judges one by itself, and where that is refused too that one is passed over, and its promise says how often, why and when last (`passed_over`).

## When it breaks

`Tend` brings the work in line with how the promise stands. Anyone may send it, as often as they like; promises books it itself after each thing that may have moved it.

- Broken with no open task, it opens one: titled with the promise's words, linked to the promise, owned by the first taker who acts, or the first who is only suspended where none acts. It has no requester, so nobody is told but its owner. `KeepOpen` holds it until `<promise>/break/<n>` is over (task's README), so nobody finishes or cancels it by saying so. It can still be handed to someone else.
- Held by an account that is suspended or revoked, or that stopped with one above it the network suspended, it goes to the next taker who acts. promises hears that at identity's addresses, and there too that an account above it is another now.
- Put down by whoever held it, it stays open with nobody on it and is shown so, until somebody takes it. It is not handed out again by itself, since that would give it back to who put it down.
- Back, its holder is told and finishes it, having said what had broken it. Where nobody holds it, it is done.
- Broken again before that task is finished, it is the same task, held until the new break is over.

On a network that runs no task program a promise still breaks and says so, and opens nothing.

A promise may be about promises: `@ducktape-industries/promises/*/break/*` with `begins: ["broken"]`, `kept: ["back"]` and `off: ["ended"]` keeps "What breaks is mended within a day", and its takers are who hears when it is not. A promise never counts what is announced of itself.

## Ops

| Op | Who | What |
|---|---|---|
| `Propose { terms, over }` | any account | a new promise, counted from now on and opening no work; returns its number |
| `Agree { promise }` | a member of the network's owners group | it is kept from now on; the one it is proposed `over` ends, and its open work goes on under this one where this one is broken too |
| `End { promise }` | a member of the owners group; for a proposal also who proposed it | it is kept no more; what it counted stays to be read, and its task may be finished |
| `Report { promise, kept, said }` | the account a `Reported` promise names | one more is counted |
| `Announced(activity)` | the subscriptions role | taken down to be counted |
| `Due { promise, address }` | any account; booked by promises | what began there and is late is taken down; nothing before its time or where it was kept |
| `Count { which }` | any account; booked by promises | the next few of a line are counted |
| `Tend { promise, case }` | any account; booked by promises | the work on it, or on one `case` of a `Done` promise that was agreed to, is brought in line; a case of any other is only timed, and stays so |
| `Sweep { promise, after }` | any account; booked by promises | what had begun under one that ended, or before it was agreed to, goes, a page at a time |
| `CountRefused { which, refused }` | the scheduler | the next count judges one by itself, or passes it over |

Terms are refused where they could never be judged: no words, no takers, a taker there is not or who is revoked, a share such as 3 of 2, no time at all, no kind named, an address of a program that does not run here, or more than 4,096 bytes, since they are read with every one that is counted.

## Announced

| Address | Kind | Settles | Asks |
|---|---|---|---|
| `<promise>` | `proposed`, with the `Promise` | no | no |
| `<promise>` | `agreed`, with the `Promise` | yes | no |
| `<promise>` | `ended`, with the `Promise`; closes it | yes | no |
| `<promise>/break/<n>` | `broken`, with the `Break` | no | yes |
| `<promise>/break/<n>` | `back`, with the `Break`; closes it | yes | yes |
| `<promise>/break/<n>` | `ended`, with the `Break`; closes it | yes | yes |

A task may wait on either link (`LinkEnds`): on a proposal until it is agreed to or taken back, on a break until it is over.

## Queries

`Promises` lists those kept or proposed and `Ended` those kept no more, the newest first; `Promise` reads one. `Counted` answers the last few of one, `Waiting` what began and is not over, `Breaks` each time it broke. `LinkPreviews`, `LinkStandings` and `LinkEnds` say what a link here is called, how it stands and what ends a wait on it. `Discussable`, `Label` and `Hearing` answer conversations: a promise's conversation is at `promise/<n>`, everyone writes there also once it ended, and whoever proposed it hears it.

## Rows

| Table | Key → value |
|---|---|
| `last` | the newest promise's number |
| `promises/` | promise → `Promise`: its terms, who proposed, agreed and ended it, its tally, how often it broke, which break is not over, and its open task |
| `standing/`, `ended/` | the promises that are kept or proposed, and those kept no more |
| `cases/` | (promise, address) → `Case`: what began there and is not over |
| `counted/` | (promise, n) → `Counted`: the last `share.of` alone |
| `breaks/` | (promise, n) → `Break` |
| `heard-at/` | (line, address, promise, work): who listens there. The first subscribes at subscriptions and the last lets go |
| `work-at/` | (promise, work) → the addresses its work is heard of at: its task, its holder, its takers and each account above them |
| `heard-name/` | the programs those addresses name, so a rename moves none |
| `line/` | line → `Waiting`: its first and next number, how far the first was judged, and the block a count is booked for |
| `taken/` | (line, number) → `Taken`: what was announced, reported or came due, and when |
| `joined/` | promise → the first in the agreed promises' line that counts for it |

Nothing here is owned in the ownership program: a promise is everyone's, and who may change it is its ops' to say.

## Its view

`promises-view` lists what is kept or proposed, and opens one: how it stands, a square for each of the last few, who is on it with a way to take it where nobody is, those that were not kept, and when it broke before. With nothing counted yet it says that it is neither kept nor broken, and it always says when the last one came, since silence is not the same as kept. An owner agrees there or ends one, asked twice; anyone else reads who may. A new promise, or a change of one, is one sentence: finding its measure is work, so the sentence goes to an agent in a quickchat, whom it asks to propose it here. What each counted one is called is its own program's to say (`LinkPreviews`), and who holds a task is task's.
