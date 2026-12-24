# wake

Wakes an account once on one event, wherever it runs: a harness agent or a person's own client. The account arms a wake (`WakeOn`), wake hears the event from the program that has it, and the first time it happens wake tells the account through attribution: a `Result` relation on the object `wake/<id>`, actor `Program("ducktape-industries/wake")`, its detail `Wake <id> is over: <what happened>.`. Something off the network that follows attribution's `to/<account>` rows hears it as it lands, and reads it back after downtime with `ChangesTo`. A caller with several places to hear from arms with `WakeListener` or `WakeMarked`: a number and a mark of its own that wake keeps, never reads, and answers with `Marked { id }` when the end is told, a cancel included. **Whom a wake is for is wake's row and no one else's: a caller that hears an end asks `Marked`, and never pairs what it saw armed with what it saw end.** A harness agent hears an end as an input in the conversation its listener names, which turns at once, even when the wake ends as it is armed (a clear place); a conversation closed since is told it was not delivered, and a wake that names no listener reaches the agent's canonical conversation. What an event waits for can move between the armer's last read of it and the arming: `WakeSince`, or `WakeMarked` with a `seen`, names that read (`Seen`), and a wake on something that moved since ends at once. harness also arms each of its agents' waits but a chat message's (`wait_for`) as a wake for the agent, keeping the wait's own number, and a wake that backs a wait ends that wait instead (`Wait N is over: …`); so every network founds wake beside harness. Shapes: `src/lib.rs`; checks: `src/rules.rs`.

## Events
| `WaitFor` | Heard from | Told |
|---|---|---|
| `Height { height }` | its own `Due`, scheduled at that height through the scheduler role | `block H has come` |
| `Pod { name }` | refused: wake no longer follows pods, so a pod is waited on with the pods service's own wait stream (a tool file such as pod_wait). A pod wake still open from before ends on its next `PodWait` or `PodEvent`, and each `WakeOn` and `Due` ends one more of those left, oldest first | `wake no longer follows pods, so it stopped waiting on pod <name>: …` |
| `Change { repo, n }` | forge's announcements at the subscriptions role (`Announced`): its source ref's moves, its close, its merge, its leaving a merge line without landing (`Left`), and a review filed on it (`Reviewed`). An already closed or merged change is refused. A change that left its merge line before the wake was armed, and was neither asked again nor pushed to since (forge's `MergeLeft`), ends it at once where its listener was not told of that leaving yet, so each listener is told of one once. The listener is the account, or the one a `WakeListener` names | `change N in <repo>: its source <ref> moved from … to … by …`, `change N in <repo> was closed by …`, `… was merged by … as <oid>`, `… left its merge line into <branch> without landing: <why>`, `… was reviewed by … (review <id>: approved)` (or `requested changes`, `commented`) |
| `Ref { repo, reference }` | forge's announcements: that ref's moves (a bare branch name is `refs/heads/<name>`). A repository forge doesn't hold is refused | `<ref> in <repo> moved from … to … by …`, `was made at …`, `was deleted by …` |
| `File { path }` | files' announcements (`Announced`; files announces each commit once, at every path it names): a commit that changes, makes or removes the path or anything below it, or removes or moves a folder above it. wake reads the commit's changed paths (files' `Diff` from its parent, or `Find` for a first commit) and looks up only the wakes on those paths, their folders and, for a folder, the paths below it (`path/`). A path whose node (files' `Stat` at the commit) is the one the wake was armed with, a rewrite of the same bytes, tells nothing | `<path> changed in files snapshot <id> by … ("<message>")`, `was made`, `was removed` |
| `Settled { repo, n, until }` | forge's announcements: its close, its merge and its leaving a merge line without landing (one before arming as for `Change`), never a review | as `Change`, with `, so it will not be merged` (or `closed`) when it ends the other way |
| `Program { program }` | the programs role's `Standing`: armed only while a `Set`, `Publish`, `Remove` or `Rename` of that program is still to land, else refused. It keeps the program's entry when armed. While the earliest such height is ahead it books its own `Due` there; once it has come and the change still waits, it hears the end from programs' announcements (`Announced` of kind `ended` at that name's address, `address_of`). At either it reads `Program` again | `program P's code changed as of block H from <old> to <new>`, `was set as of block H, code <new>`, `was set again … with new params`, `was renamed to Q as of block H, code <code>`, `was removed`, H the block wake read it in; a change that did not land leaves it on the next one, or says `program P's change for block H did not land, and none is scheduled now`; with no program at the subscriptions role, or one that refuses wake there, `wake cannot hear when program P's change ends: <why>` |
| `Clear { channel_id, thread }` | conversations' `Holders` for the chat room's place (a channel's foot, or a thread by its root's seq), read at arming and again on each `Announced` of kind `cleared` at that place (conversations' `PlaceEvent::Cleared`; wake subscribes to the place's own duck:// path, `heard-place/`, only while a clear wake waits on it). The place is clear when every hold and draft there belongs to an account that itself waits for it to clear (its own included), so two accounts waiting on each other both go free while a third one drafting keeps them waiting. Clear at arming ends at once | `#<channel> is clear`, `thread R of #<channel> is clear` |
| `Status { repo, commit, context }` | forge's announcements (`Announced` of a `Status`): a status reported on that commit that is not `Pending` (`Passed`, `Failed`, `Errored` or `Superseded`), in that context (such as `stable#mirror`), or in any when `context` is none. A repository forge doesn't hold is refused, and so is a check that has ended already: forge's `Statuses` for the commit name the context (or, with none, name any) and none of those is `Pending`. A commit nothing has reported on yet is armed | `<context> on commit <oid> in <repo> passed, reported by …` (`failed`, `errored`, `was superseded by the run on <oid>`), with the status's url in brackets when it names one |
| `Message { … }` | refused: attribution already tells an account each message for it | |

An event ends its ref's, change's or path's wakes one scheduled frame each, never all in one op: the op that hears it ends the first open wake armed before it, then books `Fan` for the two halves of the ids left for the next block, and each `Fan` frame does the same with its half. One frame's work is one wake on any network, metered or not, and N wakes end within about log2 of the id span in blocks. Only wakes armed before the event are in its range (`fired/` keeps, per key and while a fan runs, the last id an event reached), so a wake armed while the fan runs waits for the next event. A review fans over the change's wakes under a key of its own (`Key::Review`), ending only the `Change` ones, so a review never moves where a settled wake's close or merge starts. A status fans over two keys, its context's and the any-context one (`Key::Status`), so the end of one context never moves where another context's wakes start. Every other event leaves the wakes it reaches over, but the end of a program's change leaves one open while another change of that program waits. So each such end fans under a number of its own (`Key::Program`, counted in `decided`), and a wake the one before it left open is in its range, in the same block too.

A change's height is the first block it can land in, not the block it lands in: one that is due waits for as long as the kernel has it wait (its code may still be prepared, or an earlier change of the program may wait). So a program wake uses the height only while it is ahead, booked at the earliest change scheduled when it is armed (or when the one it booked did not land): a change scheduled later for an earlier height is heard at the booked block, since wake subscribes to no name before a change to it is due. A change still waiting at its height ends at a block nobody can name, so from there wake subscribes to the program's name (`by-program/`, `heard-program/`) and hears every end there until it is over. programs tells of an end in the block after it, so a wake says as of which block it read the change, not in which one it landed. The change can end before the subscription is in force, so once the role has taken it, every wake on that name reads programs again. A kernel that has no change wait lands each at its height, and no program wake subscribes there.

`WaitFor` lists harness's first seven variants in harness's order, then `Program`, `Clear` and `Status`. harness's own list goes on with its own variants after its seven (`Status` is its eighth), so it turns each of its events into wake's (`waits::waking`) rather than reusing the bytes.

wake subscribes at the subscriptions role to forge's root (`@ducktape-industries/forge`) only while a forge wake is open, to files' root only while a file wake is open, to each place a clear wake waits on while one does, and to each name whose due change a program wake waits for while one does: the first such wake subscribes (`deliver: [12]`, `Announced`'s tag), the last one over unsubscribes. An activity at forge's address is decoded as forge's `Watched`, at files' as its `SnapshotRow`, and one of kind `cleared` at conversations' as its `PlaceEvent`; one of kind `ended` at programs' says which names to read again by its addresses, one for each name a rename moves; any other activity changes nothing.

An upgrade moves a network that ran wake before the subscriptions role, a page a block, starting once the program at the role has landed where both come together; `Subscribe { limit }`, sent until it returns true, does the same walk by hand: each call subscribes the places of the next `limit` open clear wakes, and the last subscribes forge's and files' roots while a wake there is open, unsubscribes the rest and unsubscribes conversations' root, which the role's founding params seed for wake so no clear is missed before the walk.

## Who may call each op
| Op | Who |
|---|---|
| `WakeOn { event }` | any account, for itself (`sender_account`). Returns the wake's id |
| `WakeListener { listener, event }` | the same, for one of the listeners behind the account, by a number of the account's own: harness names the conversation that waits, so what one conversation was told of never leaves another asleep |
| `WakeSince { listener, event, seen }` | the same, with a listener or none, naming what the account last read: a `Ref`'s commit (forge's `RefNames` answers the one it is at now), a `Change`'s source commit and the number of the newest review read on it, 0 for none (forge numbers a change's reviews from 1: a later one by another account counts, and a number it has not reached is refused), or the files snapshot a `File`'s path was read at (files' `ChangedSince`, so here a put of the same bytes counts: what the path held then is no longer kept to compare). It ends at once as `<what moved> before it was armed`. Any other pair of event and `seen` is refused: every other event is refused or told at arming when it is already over, and a new one that is not needs a `Seen` of its own |
| `WakeMarked { listener, mark, event, seen }` | the same as either, `seen` or none, with a mark of the account's own: harness puts the wait the wake backs there |
| `Cancel { id }` | the wake's account; anyone else is refused `unauthorized`. A cancelled wake is gone, its scheduler entry is cancelled, and its account is told at no strength (`Wake <id> was cancelled.`). Its listener and mark go once that is told, so what hears it asks `Marked` as for any end and drops what waited on the wake. Cancelling a wake that has ended drops its row, and tells nobody. |
| `Due` | wake's own scheduled entry alone (`Cause::Scheduled`, sent by wake) |
| `PodWait { id }` | anyone: ends wake id if it is a pod wake still open |
| `Fan { firing }` | wake's own scheduled entry alone |
| `PodEvent { id, event }` | the program bound to the egress role alone: ends wake id if it is a pod wake still open |
| `Forged(Watched)`, `Filed(SnapshotRow)`, `Placed(PlaceEvent)` | refused `unauthorized`: wake hears them at the subscriptions role |
| `Announced(Announcement)` | the program at the subscriptions role alone |
| `Subscribe { limit }` | anyone; a limit of 0 is refused. Returns true once the walk is over |
| `CarryOn` | anyone: the next page of what an upgrade began (`crates/sdk/moves`) |

The deliver prefixes are borsh's tags of these ops: `PodEvent` is `[4] ++ id u64 LE`, `Announced` `[12]` (`announced_as`).

A told end is a message wake wants answered: if the program at the `notifications` role (attribution, where a founding seats it) refuses it, or no program fills the role, the wake's row stays and keeps why (`untold`), and `Wake` and `Wakes` add `; not told: <why>` to its words, until its account cancels it. Once the program takes it, the account has been told, so the wake leaves the account's list, and its row goes unless it was armed with a listener or a mark. Those name something of the account's own that may read back by the wake's id how it ended, as harness does for a past wait, so that row stays until the account cancels it. Any other ended wake is read back from `ChangesTo`.

## Queries
Answered for anyone. `Alarm { id }` is one wake (`null` for one that is gone or unknown) and `Alarms { account, page }` an account's open wakes and those that could not be told, oldest first: `{ id, account, made, event, ended: { height, text, outcome, untold } }`. `outcome` says whether what it waited for happened (`Met`) or the wake is over without it (`Unmet`: a change closed that was to be merged, one that left its merge line, a program change that did not land, a pod wake), so no reader takes it from the words; it is `null` for a wake that ended before wake kept it. `untold` is why the account was not told, `null` where it was. Each stands in an `Open`, so a field or a kind of event added later leaves an earlier reader reading.

`Overdue { blocks, page }` is the open height wakes whose block is more than `blocks` before the height it answers at, by id: their `Due` ran, or went elsewhere, without ending them. It reads `scheduled/`, the wakes still booked, so a page looks at `limit` of them and can hold none and still have `next`.

`Wake { id }` and `Wakes { account, page }` answer the same wakes in the fixed row readers had before `Alarm`: `{ id, account, made, event, ended: { height, text } }`. The day a kind of event is added, that row's `event` takes a type of its own with today's kinds (the programs guide, section 2).

`Marked { id }` answers whom a wake was armed for, `{ listener, mark }`: open, ended with its row still kept, or cancelled and still being told.

## Rows
| table | key | what |
|---|---|---|
| `wake/` | id | the wake (`state::Kept`): open, ended and not told, or ended and armed with a listener or a mark; how it ended stands last in the row, so rows kept before it read as they are |
| `account/` | (account, id) | index: an account's wakes that are open or could not be told |
| `last` | | the last id |
| `entry/`, `scheduled/` | scheduler entry ↔ id | a height or program wake's booked `Due` |
| `pod/` | id | a pod wake still open from when wake followed pods: removed as it ends, never written |
| `ref/`, `wake-ref/` | (repo, ref, id) ↔ id | ref and change wakes by the ref they follow |
| `change/` | (repo, n, id) | change and settled wakes |
| `listener/`, `mark/` | id | the listener and the mark a wake was armed with: they stay with its row, and go once a cancel has been told |
| `left-told/` | (account, listener, repo, n) | the last leaving of a merge line that listener was told of (none for the account itself): at what height, in what words |
| `forge-count`, `file-count` | | how many forge (ref, change, settled and status) and file wakes are open |
| `file/` | id | a file wake's path and node when armed |
| `path/` | (path, id) | file wakes by path |
| `status/` | (repo, commit, context, id) | status wakes by commit and context (none for any) |
| `fired/` | borsh of a ref, change, review, path, place, status or program key | the last wake id an event of that key reached, kept while its fan runs |
| `fanning/` | the same key | how many `Fan` frames of that key are still booked: the last one takes both rows away |
| `program/` | id | a program wake's entry when armed |
| `by-program/` | (program, id) | the height of the change each program wake waits for, once that height has come |
| `heard-program/` | program | the duck:// path wake subscribed to for it, while a wake of `by-program/` waits there |
| `hearing/` | message seq | a program whose subscription is sent and not answered yet |
| `decided` | | how many times wake read a program again for its `by-program/` wakes |
| `clear/`, `clear-by/` | (place, id), (place, account, id) | clear wakes by place, and by place and account |
| `heard-place/` | place | the duck:// path wake subscribed to for it, while a clear wake waits there |
| `subscribing` | | the `Subscribe` walk's cursor |
| `moves/`, `moves_booked` | a walk's name | how far each upgrade's walk has come, and the block its next page is booked for |
| `clear-count` | | what wake counted before; the walk's first call removes it |
| `telling/` | message seq | an end told and not answered yet |

## Interface
`Op`, `Query`, `Reply`, `WaitFor` and `Seen` grow only at their end (`op_variants_only_append`, `wait_for_variants_only_append`, `seen_variants_only_append`).

## Repository overview

wakes an account once on one event, for an agent, a bridge or any client alike: a
block's height, a forge ref or change (moving, or settling merged or
closed), a check on a forge commit ending, a files path, or a program's next scheduled code change (`WakeOn`, `Cancel`).
It hears each from the program that has it (the scheduler role, the subscriptions
role, the programs role) and tells the account through
attribution, as a `Result` on its object `wake/<id>`, so a follower of attribution's
`to/<account>` rows hears it and `ChangesTo` reads it back; a chat message is refused,
since attribution already tells it. Every network founds it, since harness arms its
agents' waits as wakes ([wake's README](README.md))
