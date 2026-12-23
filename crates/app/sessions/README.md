# sessions

The sessions role. A member node runs a room's session off chain: the room program's own code, on the kernel's runtime, one call per player input. Each period it commits the session here. A tick whose root the node forged is settled by the kernel replaying that tick alone. The shapes are `abi::session` (`Op`, `Query`, `Reply`, `Row`, `Committed`, `Log`); `program::session` re-exports them for programs and views.

## Who may call each op

- `Declare { room, declared }`: programs only. The calling program declares the session of one of its own rooms (`declared`: tick length in microseconds and commit period in blocks, each above zero), or ends it with `None`.
- `Claim(session)`: a member node (a key the validators role's `Members` names) whose key is not barred. It takes an open session, or one whose leader has not claimed or committed for two commit periods. A session that ended is refused: its program ended it, or its program no longer runs.
- `Commit(log)`: the node leading the session. The log starts at the session's tip (tick, root of its snapshot, presence), its ticks rise within `from..=to`, and its code is the code the room's program runs now. A session with voided commits takes each of them again first, with the same ticks and the same inputs. The program keeps the log as a blob (kind `session-log`) and derives the commit's `inputs_root`, `roots_root` and `end_root` from it. Returns the commit's number.
- `Release(session)`: the node leading the session.
- `Settle { session, commit, position, state }`: anyone. `state` must have the root the log names before that tick. The kernel replays the tick (`HostOp::Replay`). If it reaches the root the node signed, the settle is refused. Otherwise the commit is marked forged, every standing commit after it is voided, the tip rolls back to the forged commit's start, its node key is barred from leading, and the session waits for a member to commit the voided ranges again.
- `Unsigned { session, commit, position, input }`: anyone. The input's proof is checked against its key. If the key did not make it, the commit is voided with those after it, as `Settle` does, to be committed again without that input. The node barred is the one that first wrote the input: a node that commits a voided range again has to repeat its inputs, so the fault is never its own.
- `Lift { node }`: the validators' vote alone. A barred node key leads again.

## Queries

- `Session(session)`: the session's row, or none. While the session's program does not run, the row reads as ended. The kept row is left as it was, so the session goes on once its program runs again.
- `Sessions { after, limit }`: up to `limit` sessions with their rows, read as `Session` reads them, from the one after `after`.
- `Commits { session, after, limit }`: up to `limit` commits, from the one after `after`.
- `Barred { after, limit }`: up to `limit` node keys barred from leading, from the one after `after`.

## Rows

- `session/<program, room>`: `Row`.
- `commit/<program, room, number>`: `Committed`.
- `barred/<key>`: a node key that forged a tick or an input, until the vote lifts it.
- `wrote/<program, room, number>`: for a commit that repeats a voided one, the node that first wrote its inputs.
