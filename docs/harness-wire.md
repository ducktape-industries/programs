# The harness wire

How harness asks a model, whoever serves it. harness speaks only this wire, to the program that takes the agent's turns
by the `harness-provider` trait (`crates/traits/harness-provider`). Two do. `ducktape-industries/model` names the call to the node of
an account of the network's one pool; that node has the provider's adapter, a program of its own
(`crates/traits/model-adapter`), put it in the provider's words and read the answer back into this wire.
`ducktape-industries/acp` hands it to the one computer the agent runs on, where a program somebody else made does the
turn whole ([An answer that is a whole turn](#an-answer-that-is-a-whole-turn)).

This is a public contract, and this page is where its rule stands: it only grows. A field, a kind
or a path is added, never renamed, removed or given another meaning. harness and the node that
answers it are built at different times, so each side reads what the other was built to say later:

- **An answer is read past what is not known.** A later field is passed over. A later event, block,
  stop reason or failure class reads as `Unknown`: the event or block is left out of the reply, the
  stop ends the turn, and the failure is the provider's. A turn a provider answered and charged is
  never lost because its reader is older.
- **A request is refused by the name of what is not known.** A field, a tool, a target or a user
  block the reader was not built for answers a `Failure` of class `wire` that names it, so nothing
  runs as less than was asked.

A request names a picture by the blobs that hold its bytes (`Kept`) and never carries what the network
holds already, so whoever answers one reads blobs of the network it serves.

The types are model-wire's (`crates/lib/agents/model-wire/src/lib.rs`), as JSON;
`crates/lib/agents/model-wire/tests/later.rs` holds both rules.

## Asks

| ask | body | answer |
|---|---|---|
| `POST /turn` | a `Request` | server-sent events, each `data:` one `Event` (`block`, `delta`, `end`, and in a whole turn `under_way` and `had`), ending in one `reply`, `failed` or `over`; a line that starts with `:` says nothing and is skipped, and program model sends none, since every line it sends is a write on the chain |
| `POST /summary` | a `Request`, its `compaction_instruction` the words the summary is asked with (none: the provider's own, or the adapter's) | a `Summarized`; asked with `accept: text/event-stream`, a service may answer comment lines then one `SummaryEvent` |
| `GET /models/{name}` | none | a `Model`: its provider, context window and picture limits |
| `GET /models` | none | the provider's own list, `[{id, name}]` (`Offered`) |

An answer that is no reply is a `Failure` (`class`: dropped, provider, overloaded, wire,
overflow, pictures, limited, refused; `message`; a limit's `reset`) under the provider's own status, or
502 where the provider said 200 but nothing reads.

## An answer while it forms

An ask may say, in the header `x-harness-forming`, what becomes of a turn's answer before its end (model-wire
`forming`, as JSON). It is for who answers the ask: no provider is sent it. Each half goes without the other, and
an ask without the header has every event land as it comes and lets nobody hear it.

- `lands`: which events the asker needs before the end. `pieces`, or a word the answerer was not built for: each as
  it comes. `whole`: those up to the end of each call of a tool, neighbouring deltas joined, since that is what
  harness acts on. The last `reply` then lands with the answer's end, and says again all that never landed; of an
  answer that ends in no reply, what is left lands there. One that breaks off lands first what it holds, once,
  so the blocks keep what was said however it ended; what the asker makes of words with no call is its own. A node
  that can't say the words to those `hears` names, as one whose halo has no feeds can't, lands them as `pieces`
  does, so whoever watches sees an answer form wherever it is asked, and no node has to be updated first. A call
  its asker withdrew is read to its end all the same and lands so: model drops it, and the blocks keep it. Only
  what a node held as it died, or was restarted, is on no chain.
- An asker that heard something meanwhile may have had enough of the answer. It is asked where a call of a tool
  landed (the `asker` trait's `Enough`), and the answer then ends there, withdrawn: the rest is read no more. What
  comes after a whole call is held back until that is settled, a block at most, so no word anybody read as it formed
  is taken back, and what has begun is always finished. A turn that is done whole (below) is asked about in other
  places.
- `hears`: who may hear the words as they form, beside the chain. `everyone`: every account here. `accounts`: those
  it lists. `nobody`, or a word the answerer was not built for: no one.

Where they are heard is the answerer's to say. Model says each attempt at a call on its lane `<the name model runs
as>/live-model-feed`, on the node it gave the call to, and answers the lane, that node and what to ask it there (the
`harness-provider` trait's `Feed`), for a view to follow as it is (`lane.follow`). The listener opens the stream to
that node, so nothing on chain says who listens, and words nobody listens to never leave the computer that asks the
model.

A feed is the attempt's events from the first, each a line of JSON: blocks opened empty and then grown, with nothing
a provider sealed and neither `reply` nor `failed` (model-wire `line`, `Lines`). Whoever opens it hears the same
bytes from the first. The end of a feed is not the answer's: the chain says that.

## An answer that is a whole turn

Whoever does an agent's turns whole says so by the `harness-provider` trait's `Turns`, never here: it keeps the
conversation itself, takes its own steps, and calls this network's tools while its answer goes on. The wire is the
same, read so:

- **The request** holds only what is new since the last turn, in `messages`, and `cache_key` names the talk it
  belongs to, the same at each turn of it. `system` and `tools` are whole each time. `compaction_instruction` and
  `POST /summary` are never asked of it.
- **The first event says that the turn has begun**, and lands before the agent is told anything: a `block` at place 0
  of a kind that no reply holds, `unknown`. From the first event on harness never asks for the turn again, since
  part of its work may be done. A turn that ends without one was not begun and may be asked for once more.
- **A `tool_use` runs as its block ends**, as in any answer, and the answer goes on. Its result is handed to the turn
  by the trait's `Returned`: one `UserBlock` of kind `result`, as JSON, in the blobs named there, joined in order. It
  names the call by its `id`. A step the agent takes by itself is a `server_tool_use`, and what came of it a
  `server_tool_result` whose `sealed` names the step (`tool_use_id`); harness runs neither. The step's `input` is an
  `OwnStep`: `title`, and `hidden` where what the step held stays with whoever does the turn. The `title` then says no
  more than the kind of step in `name` does.
- **Words may land with the end.** Whoever does the turn may hold back what the agent writes and say with the `over`
  what of it was the answer, as for an agent whose notes stay with it.
- **`under_way` says that the agent goes on without a call**: `{"under_way": {"call": "<id>"}}`, once the agent was told
  that the call is not done yet. harness allows that by the trait's `Returned` with no result, as the call starts, and a
  result that is there soon goes before it. Whoever does the turn may do it unasked where an agent waits no longer. The
  result is handed over by a second `Returned` all the same.
- **A turn stays open for such a result.** An agent that has nothing left to say while calls it goes on without still run
  is told each result as it comes, and says more then. Before that the turn ends only where its asker has had enough
  (the `asker` trait's `Enough`), with an `over` as ever: nothing it said is withdrawn.
- **A turn at work can stop for its asker**, who heard something that can't wait for the end. Whoever does the turn asks
  about that (the `asker` trait's `Interrupts`) where nothing the agent does is under way and none of the words since its
  last step or call has landed. On yes it has the agent stop and ends the turn with an `over` whose `stop` is `tool_use`
  and whose `usage` is what the turn used until then. Words the agent had begun by then may land with that `over`, not
  before it: they are no answer, and harness tells the agent so with the next turn.
- **`had` says that the agent took a result**: `{"had": {"call": "<id>"}}`, once for each call, after the result reached
  the agent itself, and never of a result that couldn't be read. Where an agent takes in what it is told while it works
  without saying when it read it, `had` comes as the turn ends by itself, and not at all where it broke off. harness tells
  every result it wasn't said of with the next turn, so one that was handed over as the turn ended is not lost.
- **`over` ends it**: what its events said stands, and the event says none of it again, only the `model`, the `stop`
  and the `usage`. Each block keeps the place it was said at, by which harness knows a call from another, so nothing
  said is ever sent a second time, and a turn whose teller died can be ended by whoever comes after it with one more
  block and an `over`. A reader built before it passes it over and reads an answer that broke off.
- **A turn that stops at `pause` broke off and can go on**: whoever does it lost it in the middle through nothing the
  agent did, as where the program that does the turns was started again, and the talk still stands. Its last block is a
  text that says so. harness doesn't post its text and asks the talk on once, telling it that its turn broke off, and with
  it once more what the turn was asked where no other block came before that text. Where the turn it is asked on with
  stops at `pause` too, it is over, and what it wrote last is its answer. What an agent's own fault broke ends as any
  other turn, with `end_turn`, or it would break again and again.
- **`context` is not `usage`**: `usage` sums every model call the turn took, and each of those read the context again.
  What the context holds is told beside it, `{"context": {"tokens": 83000, "window": 200000}}`, as the agent itself says
  it. An `over` without it says that nobody knows, and harness shows none then; it works none out of the sum.

### A talk that is over

Whoever does whole turns may keep something running between the turns of a talk, as acp keeps the agent's command open.
Only harness knows that no turn will come any more, so it announces that by `subscriptions`:

- the address is `<the name harness runs as>/talks/<agent's number>`;
- `kind` is `talk-over`;
- `event` is the talk's name as `cache_key` gave it, a borsh string.

It is said as a conversation closes that had asked for turns, and as its agent's turns are not whole any more. It is not
said where another conversation goes on with the talk. The talk isn't gone: a conversation opened at the same place
later names it again, and its turn is asked for as any other. `closed` is therefore false in it. It comes a block after
the close, so a turn of the talk may be asked for before it is heard: whoever does the turns ends nothing in which one
goes on, and believes it only of the program that asked it for the talk's last turn. Nobody has to subscribe. What is
kept for a talk that is over then stays until something else ends it.

## Accounts

`Request.target` names the account a service answers as: `pinned {service, account}` that
account alone, `unpinned` the service's choice, which a request that names no target is.

An ask may name, in the header `x-harness-account` (model-wire `budget::ACCOUNT`), the account that still holds the
conversation as it was last sent, so that reading it again there costs little. Whoever answers the ask gives it to that
account while it has room, and to another otherwise. A name it doesn't know, and an ask without the header, leave the
choice to it. No provider is sent the header.

## Answer header

Each answer names the account that gave it in `x-harness-account` (model-wire `budget::ACCOUNT`),
the label a pin names, and harness pins the conversation to it. What an account has used is model's
to read (`Usage`), never an answer header.

A turn's answer may say how long it took where it was received, in `x-harness-pace` (model-wire `pace`): a JSON
object with `first_us`, from the request sent on until the answer began, `whole_us`, until the last of it came,
both by the clock of the computer that received it, and `on`, the key of the halo there in hex. An answer begins
with its first event but an empty piece of text. A block that opens counts, so what a model thinks in silence
after that is writing, as its tokens are. harness takes the time the whole answer took it, by the blocks, less
`whole_us` for the network's own, and asks the halo program which computer the halo is of (`Beside`). An answer
without it stands as it is: the halo that received it is of before it could tell, or the stream was over.
