# forge-review-chat

Runs as `ducktape-industries/forge-review-chat` (`PROGRAM`). Posts forge's change events into chat rooms a network chooses. forge gives every change its own room (`forge:<repo>:<n>`), where its conversation lives. This program is a forge watcher: it maps a change's source branch to another room by the network's rules and tells that room what happens to the change, one notice per event, so a team that works in a room per task sees its changes there. It only posts: it never creates, renames or archives a room, and nothing flows back from the room into forge. harness reads `Room` to deliver what reaches an agent in a change's own room, where no conversation of the agent is bound to it, to the agent's conversation bound to the room the change is mirrored into.

## Rules
`SetRules { rules }` writes the network's rules, tried in order. A change opened from `refs/heads/<name>` is mirrored into the room of the first rule whose `branch` matches the start of `<name>`. In `branch`, `{}` matches one or more characters other than `/` (the longest run the rest of the pattern follows), and it fills `{}` in `room`. `{ branch: "issue-{}/", room: "issue-{}" }` mirrors a change from `issue-42/fix-login` into room `issue-42`. A branch holds `{}` at most once, and a room only where its branch does. A change from a commit rather than a branch, or from a branch no rule matches, is not mirrored.

The room is decided once, as the change opens: the change is mirrored only while chat holds the room unarchived and open to post (not members-only), and its later events go to the same room. A room archived after that refuses the notice; the refusal is absorbed and never retried.

## Notices
Each notice is a chat `Notify` in the room, at top level, with the kind `change` (`forge::NOTICE`), the subject `<repo> #<n>: <title>`, the link `forge/<repo>/<n>` (`forge::notice_link`, a path on the reader's chain), and no account told (`concerns` empty): forge's own notice in the change's room already tells the accounts the event concerns. A check's end is the one exception: nothing else tells anyone, so it is told to the change's author, and links the status's url when it has one.

| forge event (`Watched`) | group | status | detail |
|---|---|---|---|
| `Opened` | `opened <repo> <n>` | Running | `opened by account <a> from <branch>; its conversation is in <the change's room>` |
| `Reviewed` | `review <id> <repo> <n>` | Passed (approve), Failed (request changes), Note (comment) | `review <id>: approved`, `changes requested` or `commented`, then `by account <a>` |
| `Merged` | `merged <repo> <n>` | Passed | `merged into <branch> by account <a>` |
| `Closed` | `closed <repo> <n>` | Note | `closed by account <a>` |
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
| `posted` | how many notices it posted, which names each one's message id (`<its id's slug>:<n as 16 hex digits>`, `chat::namespace::id`) |

## Ops
- `SetRules { rules }`: any account. The first write claims the rules row for its writer, and the ownership role links it to the writer's policy for the kind `forge-review-chat.rules` (their default, which lets anyone write until they set one), which decides every later write. A rule with an empty branch or room, a second `{}` in its branch, or a `{}` in its room that its branch lacks is refused `invalid_input`.
- `SetReporters { reporters }`: the reporters whose passed, failed or errored statuses are told. It writes the rules row again as it stands, so only whom the rules' policy admits sets them (on a network with no rules yet, the first writer claims both).
- `Watched(event)`: forge only (its watch deliveries, `sent_by`). The program sends forge `Watch { deliver: [0] }` from `init`, so it hears every event from its admission on.
- `IndexRooms { limit }`: any account. Fills `room-change/` for the changes opened before it was kept, from the `commit/` rows, `limit` of them a block, booking the next page with the scheduler role until it has read them all; then it does nothing. A change no `commit/` row names (one mirrored before those were kept) stays unknown.

## Queries
`Rules`: the rules, in the order they are tried. `Room { repo, n }`: the room change `n` is mirrored into, or null. `Reporters`: whose statuses are told. `Mirrored { page }`: a page of every open mirrored change (`Mirror { repo, n, room }`), by repository then number: the `room/` rows, so it costs what is open, never what has ended. `RoomChanges { rooms, page }`: a page of every change mirrored into any of `rooms`, merged and closed ones included (`Mirror`), by room then repository then number: the `room-change/` rows. A reader that wants a room's changes (a board counting a job's review rooms) reads them here.

## Interface
`Op`, `Query` and `Reply` only grow at their end. `Op::Watched` stays tag 0: it is the prefix forge delivers under.
