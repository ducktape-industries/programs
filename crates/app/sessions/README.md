# sessions

A live room is a game or a shared place that moves faster than blocks do. One computer of the network runs it, the
room's leader, from the code of the program the room belongs to, and commits what happened there to the chain every few
blocks. Every computer the network lists as a member may run rooms, so nothing has to be placed on halo for it. When the
leader goes, another takes the room over from its last commit.

The room's own program opens it and says what happens in it. sessions keeps who runs it and what was committed.

## Nobody gets into a room

`sessions` lists each room with the program that opened it and the room's name. Then read `session`
with the two:

| what it answers | what it means, and what to do |
|---|---|
| null | Nobody opened it yet. The room's own program has an op that opens it: send that one. |
| a leader, and `ended` false | The room is open. What keeps one person out is on their side: signed out, offline, an app too old. |
| the same, with people in it and no new commit | Its computer has stopped. Another takes the room once two commit periods (`commit_every` blocks each) have passed. |
| no leader, and `failure` null | The computers take turns, one each commit period. Wait that long before you do anything. |
| no leader, and a `failure` | It says why the last one could not. Send the op that opens the room once more, and all of them try again. |
| `ended` true | Its program closed it, or runs no longer. programs' `roster` says which programs run. Where it was removed for good, `let_go` takes the room off this list and off every computer that still keeps its last commit. |

You see that it worked when `session` names a leader. Opening it again does nothing while a computer still has its turn, so
once is enough. The same reason twice is a fault of the program or the network, not of the person: `code_missing` and
`code_refused` want new code from whoever keeps the program (programs' `owner`), and `commit_refused` says in its
sentence what the chain refused. `too_large` means that the room holds more than one may, which its program has to mend.

Where every computer stands in `barred`, no room runs until the validators' vote lifts one (`lift`). A barred
computer committed something that did not happen, so ask why before you ask for that.

An empty room keeps its leader and makes no commits, however long it is empty. That is how it should be.

## A live room in a program of your own

It fits what many people change many times a second and nobody needs a record of, such as where each one stands. What
has to last or be read by other programs belongs in an ordinary op.

1. An op of your program opens the room: `sessions_trait::declare` with the room's name, the length of a tick and the
   blocks between two commits, and a `live::grant` that lets players publish their own input track and hear the room's
   state. Have it do nothing where the room stands as it should, so that anyone may send it at any time.
2. Your program's `session` handler takes each input, which comes with the account that signed it. The same inputs
   have to come to the same state on every computer, so it asks nothing of other programs and reads no clock. It reads and
   writes rows of the room alone, which start empty: your program's own rows are not there.
3. `sessions_trait::turns::takes` answers whether an input is new, so one sent twice counts once.
4. Say in your program's words which op opens the room and that sending it again is how a room that stopped comes back.

What makes it go well:

- **The handler runs only when somebody comes, sends or leaves.** What moves by itself, such as somebody walking or a wound
  that heals, is worked out from the ticks that passed since the last input, first thing in the handler, before
  anything changes how it moves. A screen works out the same between two inputs, by the same code.
- **A screen sends what a person holds down, not where they are**, once as they press and once as they let go. It says so again
  when its own account joins and when the room's state comes whole, since the room may have forgotten it.
- **Keep the state small.** All of it goes to whoever comes in, into every commit, and through a hash at every input. An
  input that would grow it past 4 MiB changes nothing. Delete the rows of whoever leaves.
- **New code finds the rows the old code left,** because the room is taken up from its last commit. Give each row a version, or
  open a room of another name where the old rows are of no use.

# Inside sessions

The sessions role. A member node runs a room's session off chain: the room program's own code, on the kernel's runtime, one call per player input. Each period it commits the session here. A tick whose root the node forged is settled by the kernel replaying that tick alone. `Op`, `Query` and `Reply` are `sessions_contract`'s (`contract/`); it re-exports the shapes they carry (`Row`, `Committed`, `Log`), which are `abi::session`'s, since the node reads them too. What an installed app asks is the `sessions-role` crate (`crates/roles/sessions`), which any program in the role answers.

A node sends `Unsigned` and `Fail` from the protocol version `RoomFaults` on, so a network Sets this program before that version begins there. An earlier `sessions` does not know `Fail`, so a room does not say why nobody leads it. It also asks for the range of a commit found unsigned with only that one input left out, which no such node commits, so that room waits for the Set.

## Who may call each op

A member's node key may hold no account, so the ops a node sends below take one that holds none. `Settle` and `Unsigned` are anyone's, since they change a row only where a commit breaks its own proof. Every other op refuses a key that holds no account.

- `Declare { room, declared }`: programs only. The calling program declares the session of one of its own rooms (`declared`: tick length in microseconds and commit period in blocks, each above zero), or ends it with `None`. Declaring a session again opens it again if a failure stands, nobody leads it and no member has a turn left: every member that may lead failed on this code, or the last one's turn passed (each member's comes one commit period after the one before it, from `since`). Opening it again moves `since`, which starts the turns over and is how a node reads that it may try once more. While a member still has its turn the declaration moves nothing, so asking often keeps no member from leading.
- `Claim(session)`: a member node (a key the validators role's `Members` names) whose key is not barred. It takes an open session, or one whose leader has not claimed or committed for two commit periods. A computer that stops says nothing on chain, and one member's word is not enough, since any member could then take any room. So the role waits for the commit the leader owes, and the blocks count the chances it had to send one. A session that ended is refused: its program ended it, or its program no longer runs.
- `Commit(log)`: the node leading the session. The log starts at the session's tip (tick, root of its snapshot, presence), its ticks rise within `from..=to`, and its code is the code the room's program runs now. A session with voided commits takes each of them again first, with the same ticks and the same inputs, or, for one found unsigned, with only who joined and left (`abi::session::again`). The program keeps the log as a blob (kind `session-log`), holds the code beside it and derives the commit's `inputs_root`, `roots_root` and `end_root` from it. Returns the commit's number.
  - The key that signed each sent input acted for its account at a height since the commit before (identity's `Acts`). A key that leaves its account later undoes nothing it signed.
  - A range committed again is not asked this: its inputs are the voided commit's own.
  - The role looks at no input's number. A room judges it, most simply with the `sessions` trait's `turns::takes`: it runs an input once, in the stay it was signed in, and keeps nothing of a player who left.
- `Release(session)`: the node leading the session, when it was interrupted. Any member may lead at once.
- `Fail { session, code, reason, detail }`: the node leading the session, when it cannot run it: the code it was to run, a word of `abi::session::unled` (a reader must take a newer word too) and a sentence. Any member may claim the session, and the failure is kept until a commit or the session's end. A node may read past the block a session was opened again in, so opening it drops no failure: the room goes on saying why, and can be opened again, until a node commits to it. One node's failure closes a session for no other node; each member finds out for itself, and does not try that code again until the session is opened again or committed to.
- `Settle { session, commit, position, state }`: anyone. `state` must have the root the log names before that tick. The kernel replays the tick (`HostOp::Replay`). If it reaches the root the node signed, the settle is refused. Otherwise the commit is marked forged, every standing commit after it is voided, the tip rolls back to the forged commit's start, its node key is barred from leading, and the session waits for a member to commit the voided ranges again. From the protocol version `RoomBounds` on neither the size of a room's state nor what a leader puts in one tick keeps a forged tick from being settled: an input that would grow the state past `abi::session::STATE_BYTES`, or that comes once its tick spent what one input may, changes nothing wherever the tick runs, so a block carries the state any tick starts from and a frame replays the tick. Below that version a leader can forge over a state no block carries, and nobody can settle it. The commits after the forged one are voided as runs of numbers, never one by one, so a settlement spends the same however many follow it; only settlements made earlier among them add to it.
- `Unsigned { session, commit, position, input }`: anyone. The sent input there carries a proof its key did not make over its statement. The commit is voided with those after it, as `Settle` does. The node barred is the one that first wrote the input: a node that commits a voided range again has to repeat its inputs, so the fault is never its own. A node that took one such input is believed for none, so the range is committed again with only who joined and left. A voided commit still to be committed again can be shown unsigned too: that bars who wrote the input and changes what its range is committed again with. A leader shows it before it commits a range again, so it repeats no made-up input.
- `Lift { node }`: the validators' vote alone. A barred node key leads again.
- `Checked { session, commits }`: a validator, which disputes no commit below `commits` and said so of fewer before. A commit that more than two thirds of today's validators passed is settled for good: `Settle` and `Unsigned` refuse it, and its row, log and code are let go, up to 64 commits an op, lowest first. The last commit stays, and so does each still to be committed again, which `Unsigned` still takes, and those after it, since the next leader rebuilds the room from them. Validators and not all members say so, because a resident node may be away for months.
- `CarryOn`: any account: the next page of what an upgrade began (`crates/sdk/moves`); nobody has to send it.
- `LetGo(session)`: any account, once the session's program no longer runs. The program's own rows went as it was removed, and what is kept here of its room (rows, logs and the code they ran, held by every computer that keeps the chain) would stand for good, with a later program of the same name taking the old room up. It lets up to 64 commits go an op, lowest first, and with the last of them the session's row and all beside it, so `Session` answers null once nothing is left. A node takes a session gone from the list as ended. A session declared later by the same name starts with an empty state, and its ticks go on after all the old one ever committed: a player signs an input for a room's name and a tick, so with ticks that began again whoever leads could run the old room's inputs in the new one. The tick is kept until then under a hash of the name, so what a removed program leaves doesn't name it.

## Queries

- `Session(session)`: the session's row, or none. A row with a leader that has not ended is an open room. A leader commits only while someone is in the room or something is left to commit, so an empty room's tip, commits and `since` stand still, and that is no fault. If its leader is gone, another member takes the room a period after somebody next comes to it. `leader` is the key of the node that leads it, the one the validators role's `Members` names, and halo lists the same computer under another key: a leader not found among halo's nodes is not a node that is down. While the session's program does not run, the row reads as ended. The kept row is left as it was, so the session goes on once its program runs again, unless `LetGo` let it go meanwhile. Its `redo` names, for each run of voided commits, the one to be committed again next, in the order they are taken: the rest of a run follows the one named, and an empty `redo` means nothing is left to commit again.
- `Sessions { after, limit }`: up to `limit` sessions with their rows, read as `Session` reads them, from the one after `after`.
- `Commits { session, after, limit }`: up to `limit` commits, from the one after `after`. One in a voided run reads as voided by the commit whose settlement voided the run, unless it was found forged or unsigned itself.
- `Barred { after, limit }`: up to `limit` node keys barred from leading, from the one after `after`.
- `Failure(session)`: why nobody leads the session: the last failure to run the code its program runs now, while no node leads it. A room's view shows it, and its program opens the room again by declaring it.

A node reads `Sessions` and `Commits` through its carrier, as every `sessions` a network may run answers them. It reads the list in pages once when it starts, and a page again only when a block wrote a row that page was answered from, so `Sessions` reads the rows it answers and nothing else that changes.

## Rows

- `session/<program, room>`: `Row`.
- `commit/<program, room, number>`: `Committed`. Its `standing` holds only what was found of that commit itself; whether a settlement before it voided it is in `voided/`. Builds before the runs wrote that here too.
- `voided/<program, room, number>`: `VoidedRun`, the voided commits in a row that start at that number: the commit whose settlement voided them, where the run ends, and how far no commit stands, which is where the next settlement goes on looking. Every commit that does not stand is in one run. It goes with the last of its commits. An upgrade gives each commit an earlier build voided a run of its own (`src/upgrade.rs`), and until that walk ends a settlement first does so itself for those after the commit it settles.
- `moves/<walk>` and `moves_booked`: how far each upgrade's walk has come, and the block work that waits for a role is booked for.
- `opening/<program, room, number>`: a height before which none of that commit's inputs was taken: the claim or commit before the last. It goes with its commit.
- `checked/<program, room, key>` and `settled/<program, room>`: how many commits each of today's validators passed, and how many are settled for good.
- `barred/<key>`: a node key that forged a tick or an input, until the vote lifts it.
- `wrote/<program, room, number>`: for a commit that repeats a voided one, the node that first wrote its inputs. It goes with its commit.
- `failure/<program, room>`: `Failed`, the last `Failure` since a commit and the nodes that failed on its code since the session was opened.

Each commit holds two blobs on lines of its own: its log, and the code it ran, so a commit can be rebuilt and checked after the network has moved on to other code. Letting it go lets go of both.
