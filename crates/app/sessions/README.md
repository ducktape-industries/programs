# sessions

The sessions role. A member node runs a room's session off chain: the room program's own code, on the kernel's runtime, one call per player input. Each period it commits the session here. A tick whose root the node forged is settled by the kernel replaying that tick alone. `Op`, `Query` and `Reply` are `sessions_contract`'s (`contract/`); it re-exports the shapes they carry (`Row`, `Committed`, `Log`), which are `abi::session`'s, since the node reads them too.

A node sends `Unsigned` and `Fail` from the protocol version `RoomFaults` on, so a network Sets this program before that version begins there. An earlier `sessions` does not know `Fail`, so a room does not say why nobody leads it. It also asks for the range of a commit found unsigned with only that one input left out, which no such node commits, so that room waits for the Set.

## Who may call each op

- `Declare { room, declared }`: programs only. The calling program declares the session of one of its own rooms (`declared`: tick length in microseconds and commit period in blocks, each above zero), or ends it with `None`. Declaring a session again opens it again if a failure stands, nobody leads it and no member has a turn left: every member that may lead failed on this code, or the last one's turn passed (each member's comes one commit period after the one before it, from `since`). Opening it again moves `since`, which starts the turns over and is how a node reads that it may try once more. While a member still has its turn the declaration moves nothing, so asking often keeps no member from leading.
- `Claim(session)`: a member node (a key the validators role's `Members` names) whose key is not barred. It takes an open session, or one whose leader has not claimed or committed for two commit periods. A computer that stops says nothing on chain, and one member's word is not enough, since any member could then take any room. So the role waits for the commit the leader owes, and the blocks count the chances it had to send one. A session that ended is refused: its program ended it, or its program no longer runs.
- `Commit(log)`: the node leading the session. The log starts at the session's tip (tick, root of its snapshot, presence), its ticks rise within `from..=to`, and its code is the code the room's program runs now. A session with voided commits takes each of them again first, with the same ticks and the same inputs, or, for one found unsigned, with only who joined and left (`abi::session::again`). The program keeps the log as a blob (kind `session-log`), holds the code beside it and derives the commit's `inputs_root`, `roots_root` and `end_root` from it. Returns the commit's number.
- `Release(session)`: the node leading the session, when it was interrupted. Any member may lead at once.
- `Fail { session, code, reason, detail }`: the node leading the session, when it cannot run it: the code it was to run, a word of `abi::session::unled` (a reader must take a newer word too) and a sentence. Any member may claim the session, and the failure is kept until a commit or the session's end. A node may read past the block a session was opened again in, so opening it drops no failure: the room goes on saying why, and can be opened again, until a node commits to it. One node's failure closes a session for no other node; each member finds out for itself, and does not try that code again until the session is opened again or committed to.
- `Settle { session, commit, position, state }`: anyone. `state` must have the root the log names before that tick. The kernel replays the tick (`HostOp::Replay`). If it reaches the root the node signed, the settle is refused. Otherwise the commit is marked forged, every standing commit after it is voided, the tip rolls back to the forged commit's start, its node key is barred from leading, and the session waits for a member to commit the voided ranges again.
- `Unsigned { session, commit, position, input }`: anyone. The sent input there carries a proof its key did not make over its statement. The commit is voided with those after it, as `Settle` does. The node barred is the one that first wrote the input: a node that commits a voided range again has to repeat its inputs, so the fault is never its own. A node that took one such input is believed for none, so the range is committed again with only who joined and left. A voided commit still to be committed again can be shown unsigned too: that bars who wrote the input and changes what its range is committed again with. A leader shows it before it commits a range again, so it repeats no made-up input.
- `Lift { node }`: the validators' vote alone. A barred node key leads again.

## Queries

- `Session(session)`: the session's row, or none. While the session's program does not run, the row reads as ended. The kept row is left as it was, so the session goes on once its program runs again.
- `Sessions { after, limit }`: up to `limit` sessions with their rows, read as `Session` reads them, from the one after `after`.
- `Commits { session, after, limit }`: up to `limit` commits, from the one after `after`.
- `Barred { after, limit }`: up to `limit` node keys barred from leading, from the one after `after`.
- `Failure(session)`: why nobody leads the session: the last failure to run the code its program runs now, while no node leads it. A room's view shows it, and its program opens the room again by declaring it.

A node reads `Sessions` and `Commits` through its carrier, as every `sessions` a network may run answers them. It reads the list in pages once when it starts, and a page again only when a block wrote a row that page was answered from, so `Sessions` reads the rows it answers and nothing else that changes.

## Rows

- `session/<program, room>`: `Row`.
- `commit/<program, room, number>`: `Committed`.
- `barred/<key>`: a node key that forged a tick or an input, until the vote lifts it.
- `wrote/<program, room, number>`: for a commit that repeats a voided one, the node that first wrote its inputs.
- `failure/<program, room>`: `Failed`, the last `Failure` since a commit and the nodes that failed on its code since the session was opened.

Each commit holds two blobs on lines of its own: its log, and the code it ran, so a commit can be rebuilt and checked after the network has moved on to other code.
