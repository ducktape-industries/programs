# narrative

Each agent's memory as a narrative graph (the library in `crates/vendor/narrative`): a registry
tree of entities and their states, a profile tree of dispositions under `character`, an episode
stream and the standing rules. It is harvested by the agent's own model from what people post
to the agent and what the agent says, and read a node at a time.

## How it hears

harness tells it as a conversation's frames settle: as it compacts, and as it closes (harness
`SetExtensions` names `narrative` with deliver prefix `[0]`, the tag of `Settled`). What settled
is the conversation's own row to say (harness `Thread`): the frames before its `base`, or every
frame once it closed. `Settled` reads one page of them (harness `FramesFrom`, its own page size)
from where its last read ended, keeps that mark, and books itself again while settled frames are
left, so a long span is read a page at a time and nothing is read twice. A fork's first read
starts after the frames it inherited (harness `Inherited`), which the conversation it forked was
read for. Frames recorded before narrative was added are passed over: the first read of a
conversation opened before then starts at its first frame since, found by bisecting the settled
span with one-frame `FramesFrom` reads, so no page before it is read. In each page:

- a `Turn` gives its public words, its text and the text of each `post` it calls; reasoning
  and other tools' input are left out;
- a `Post` by a person (identity: a user, not the agent) is what people told the agent; any other
  post is passed over.

A page a person posted in queues one harvest of the agent's graph: the people's posts, with what
the agent said in public.

## How a graph changes

A graph runs one job at a time, oldest first: a harvest, or one consolidation step, which every
applied harvest queues after it. `Work { agent }` runs the next one unless one still waits on
its model (`Busy` until that job ends, or 720 blocks after it began when its run was cut off).

A job renders its request with the library's own driver (`harvest::run`,
`consolidate::auto_step`) and asks the model the conversation itself runs on: harness
`ThreadCard` names the model and `Route` the service and account, and the request goes to the
model program (`Request`, the service as its provider, preferring the route's account) as a
harness-wire `POST /turn`, the library's system text, output schema and input as one
user message, its answer taken whole (out of one enclosing code fence, since the wire carries no
output schema to hold the model to bare JSON). The driver then runs again over the answer on the graph as
it stands: it applies only if that graph renders the same request, so an answer never lands on
a graph it was not asked of. When the library asks again (its harvest retries an answer that does
not parse), the model is asked afresh, a second request through the model program, and the job keeps its
turn of the graph for that wait too. A failed job leaves the graph as it was. Every job leaves a
`Receipt`: the frames it harvested, the model it asked and the id of each request body it sent
(let go once answered, so an id to match the model call's request body against, not to fetch), and the
library's traces or why nothing applied.

A graph is kept as rows, one per distillant, leaf and episode, with the indexes the reads walk
(the first word of each routing term, the leaves under each distillant, children, roots, rules,
tagged episodes); a save writes only the rows that changed.

## Reading

- `Search { agent, text, limit, after }`: the library's projection over the distillants the
  text's words route to, with their leaves and recent episodes, never the whole graph: each
  distillant's headline and its leaves best answering the text, a page of `limit` leaves (12,
  the library's `TOTAL_LEAF_CAP`, if omitted).
- `Open { agent, id, limit, after }`: one node's headline, parents, a page of its leaves
  (strongest first) then its children, and its recent episodes; `""` opens the roots and
  `"rules"` the standing instructions.
- `Receipts { agent, page }` and `Queued { agent, page }`: how each job ended, and what waits.

The chain is public, so so is every graph: the queries answer anyone.

## Who may call each op

- `Settled`: anyone; what settled is harness's to say, so an early or repeated one reads nothing
  new, and a conversation harness does not keep changes nothing.
- `Work`: anyone; narrative books it itself the block after a job while the graph's queue holds
  another.
