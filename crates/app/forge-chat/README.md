# forge-chat

Runs as `ducktape-industries/forge-chat` (`PROGRAM`). Tells forge's changes in chat. forge names no chat: this program is a forge watcher (`Watch`), and from forge's events it gives every change its own room, where its conversation lives, and tells that room what happens to the change. It also maps a change's source branch to another room by the network's rules and tells that room too, so a team that works in a room per task sees its changes there. Nothing flows back from a room into forge. harness reads `ChangeOfRoom` to know which change a room belongs to, and the conversation that opens a change with the `forge_change_open` tool is bound to its `OwnRoom`. actions reads `BranchRoom` to tell a push's red check in the room its branch maps to, and `StatusRoom` to leave one this program tells there already.

## A change's own room
As forge tells `Opened`, the change's room is created as this program (`CreateChannelWithMeta`), with the id `<its slug>:<repo>:<n>` (`chat::namespace::id`), named `pr/<repo>#<n> <title>` so change rooms group under `pr` in the lists, and with chat meta `listed = involved`, so a reader's sidebar lists it only once they sit in it (chat's README, "`listed = involved`"). The author and the reviewers are seated as it opens, the reviewers an edit asks as it asks them, and a review's author as it lands; each only where chat's `Seated` says they are not yet, so a seat keeps the block that first gave it. A change forge opened before this program kept rooms keeps forge's `forge:<repo>:<n>` room: `OwnRoom` answers it and every notice goes there. forge's one-time `HandRooms` hands each such room to this program, which then renames and archives it as its own.

Each thing that happens to a change is one chat notice (`NotifyWith`) in its room, a root and never a thread reply, under a message id this program gives it; a review's card finds its notice by the group `review <id> <repo> <n>`, and replies hang under it.

| forge event (`Watched`) | group | status | detail | concerns |
|---|---|---|---|---|
| `Opened` | `opened <repo> <n>` | Running | `opened, review requested`, or `opened` when no reviewer is asked | the reviewers, or the repository's owner when none is asked |
| `Head`: a push or a merge moving its source branch, a rebase, a repoint to another commit | `head <repo> <n>` | Running | `new head <oid>` | the reviewers |
| `Edited` asking reviewers | `requested <repo> <n>` | Running | `review requested` | the reviewers it adds |
| `Reviewed` | `review <id> <repo> <n>` | Passed (approve), Failed (request changes), Note (comment) | `review <id>: approved`, `changes requested` or `commented` | the author and the reviewers |
| `Merged` | `merged <repo> <n>` | Passed | `merged into <branch>` | the author and the reviewers |
| `Closed` | `closed <repo> <n>` | Note | `closed` | the author and the reviewers |
| `Left` | `left the merge line <repo> <n>` | Failed | `left the merge line into <branch>: <reason>` | the author |
| a refused archive | `archive refused <repo> <n>` | Failed | `archive refused: <reason>: <sentence>` | whoever closed or merged it |

A review's line carries the review under it as `NotifyWith`'s `text`: its body, then each line comment as `` `<path>:<line>` `` (` (old)` after it on the old side) with the comment's words on the lines below, read from forge's `Review`; a review with neither, and every other line, is the notice alone. Every notice's kind is `change` (`NOTICE`), its subject `<repo> #<n>: <title>`, and its link `forge/<repo>/<n>` (`notice_link`, a path on the reader's chain). The account that acted is never among its concerns: only the accounts it concerns are told, and everyone else in the room sees it. The line names that account as `NotifyWith { by }` (`by: null` when the chain acted), so it follows the line's thread by chat's own rule. A new head and a request are posted only when they concern someone besides that account. chat's answer to every notice is asked for and absorbed, so a room archived since (a comment on a closed change) never fails forge's event.

Before each notice after the opening one, the room's name is read from chat and renamed (`RenameChannel`, its answer absorbed) when it differs, so an edited title takes the room's name at its next notice. When a change merges or closes, its room is archived (`SetChannelArchived`); a refusal is absorbed and told as the `archive refused` notice. Closing is terminal, so nothing un-archives a room. Renaming or archiving a room forge made needs forge's ownership policy for its chat rows to list this program.

## Rules
`SetRules { rules }` writes the network's rules, tried in order. A change opened from `refs/heads/<name>` is mirrored into the room of the first rule whose `branch` matches the start of `<name>`. In `branch`, `{}` matches one or more characters other than `/` (the longest run the rest of the pattern follows), and it fills `{}` in `room`. `{ branch: "issue-{}/", room: "issue-{}" }` mirrors a change from `issue-42/fix-login` into room `issue-42`. A branch holds `{}` at most once, and a room only where its branch does. A change from a commit rather than a branch, or from a branch no rule matches, is not mirrored. `BranchRoom { branch }` answers the same mapping for a branch alone, with the same open-to-post check below, so a program that tells a push (actions' red checks) tells it in that room.

The room is decided once, as the change opens: the change is mirrored only while chat holds the room unarchived and open to post (not members-only), and its later events go to the same room. A room archived after that refuses the notice; the refusal is absorbed and never retried.

## Notices
Each notice in a mirrored room is a chat `Notify` at top level, with the kind `change` (`NOTICE`), the subject `<repo> #<n>: <title>`, the link `forge/<repo>/<n>` (`notice_link`), and no account told (`concerns` empty): the notice in the change's own room already tells the accounts the event concerns. A check's end is the one exception: nothing else tells anyone, so it is told to the change's author, and links the status's url when it has one. `StatusRoom { repo, commit, reporter }` answers the room a status is told in by exactly this rule (a listed reporter, a `commit/` row, a room open to post), so a program that tells its own checks (actions) leaves the ones told here.

| forge event (`Watched`) | group | status | detail |
|---|---|---|---|
| `Opened` | `opened <repo> <n>` | Running | `opened by account <a> from <branch>; its conversation is in <the change's room>` |
| `Reviewed` | `review <id> <repo> <n>` | Passed (approve), Failed (request changes), Note (comment) | `review <id>: approved`, `changes requested` or `commented`, then `by account <a>` |
| `Merged` | `merged <repo> <n>` | Passed | `merged into <branch> by account <a>` |
| `Closed` | `closed <repo> <n>` | Note | `closed by account <a>` |
| `Left` | `left the merge line <repo> <n>` | Failed | `left the merge line into <branch>: <reason>` |
| `Status` that passed, failed or errored on a commit the change opened at, was pushed to or merged as, from a reporter `SetReporters` names | `check <context> <repo> <n>` | Passed, Failed (failed or errored) | `<context> <passed, failed or errored> at <12 hex digits>, reported by account <a>` |

`Moved`, `Dispatched`, a pending `Status` and a status from anyone the reporters don't name post nothing (forge takes a status from anyone, so the network names whose it trusts, such as its CI's account); a `Moved` of a mirrored change's source branch records its new head. A review's body stays in forge.

## Rows
| key | what |
|---|---|
| `rules` | the rules, an owned row (kind `forge-review-chat.rules`): its first writer's, so the ownership policy it is linked to decides every later `SetRules` |
| `room/` (repo, n) | the room an open change is mirrored into; removed when it merges or closes |
| `source/` (repo, ref) | the open mirrored change a source branch belongs to, so a push to it records the new head; removed when it merges or closes |
| `commit/` (repo, oid) | the change and room of each head a mirrored change opened at or was pushed to, and of the commit it merged as, so a status on one is told there (a change opened before these rows were kept has none) |
| `room-change/` (room, repo, n) | every change mirrored into each room, kept as it opens and never removed, so a room's merged and closed changes stay readable |
| `room-change-indexed`, `room-change-done` | how far `IndexRooms` has read `commit/`, and whether it has read it all |
| `reporters` | whose statuses are told, an owned row of the rules' kind (empty by default: none is told) |
| `own/` (repo, n) | the own room of a change this program opened |
| `own-of/` (room) | the change an own room belongs to |
| `archiving/` (seq) | the change whose room an archive in flight closes, so chat's refusal is told in it |
| `posted` | how many notices it posted, which names each one's message id (`<its id's slug>:<n as 16 hex digits>`, `chat::namespace::id`) |

## Ops
- `SetRules { rules }`: any account. The first write claims the rules row for its writer, and the ownership role links it to the writer's policy for the kind `forge-review-chat.rules` (their default, which lets anyone write until they set one), which decides every later write. A rule with an empty branch or room, a second `{}` in its branch, or a `{}` in its room that its branch lacks is refused `invalid_input`.
- `SetReporters { reporters }`: the reporters whose passed, failed or errored statuses are told. It writes the rules row again as it stands, so only whom the rules' policy admits sets them (on a network with no rules yet, the first writer claims both).
- `Watched(event)`: forge only (its watch deliveries, `sent_by`). The program sends forge `Watch { deliver: [0] }` from `init`, so it hears every event from its admission on.
- `IndexRooms { limit }`: any account. Fills `room-change/` for the changes opened before it was kept, from the `commit/` rows, `limit` of them a block, booking the next page with the scheduler role until it has read them all; then it does nothing. A change no `commit/` row names (one mirrored before those were kept) stays unknown.

## Queries
`OwnRoom { repo, n }`: change `n`'s own room (forge's `forge:<repo>:<n>` for a change opened before `own/` was kept). `ChangeOfRoom { room }`: the change an own room belongs to, forge's old rooms included, or null. `BranchRoom { branch }`: the room the rules give `branch`, or null when none matches or chat holds that room archived, members-only or not at all. `StatusRoom { repo, commit, reporter }`: the room a status of `reporter` on `commit` is told in, or null when `reporter` is not listed, no `commit/` row names `commit`, or its room is not open to post. `Rules`: the rules, in the order they are tried. `Room { repo, n }`: the room change `n` is mirrored into, or null. `Reporters`: whose statuses are told. `Mirrored { page }`: a page of every open mirrored change (`Mirror { repo, n, room }`), by repository then number: the `room/` rows, so it costs what is open, never what has ended. `RoomChanges { rooms, page }`: a page of every change mirrored into any of `rooms`, merged and closed ones included (`Mirror`), by room then repository then number: the `room-change/` rows. A reader that wants a room's changes (a board counting a job's review rooms) reads them here.

## Interface
`Op`, `Query` and `Reply` only grow at their end. `Op::Watched` stays tag 0: it is the prefix forge delivers under.
