# workspace

workspace is how an agent uses a real computer. The program an agent's script calls (harness)
routes one tool call for it here; the call waits queued until a node that takes it claims it, that
node runs the tool as far as its owner lets the agent reach, and the answer goes back to the caller
with the node that gave it. A network starts with no computer taking calls: one takes them once its
node holds workspace's placement and the machine grants the tool.

## Which computer takes a call

A call names the labels it wants (`Want { labels }`, none for any computer) and one `Tool`. A node
takes it when all three hold:

- halo places workspace on it;
- the placement's halo terms carry every label wanted and take the agent's account;
- the placement holds the grant the tool needs: `shell` for `bash`, `stop`, `read`, `write`, `edit`,
  `grep` and `glob`; `screen` for `screenshot`; `input` for `move`, `click`, `drag`, `scroll`, `type`
  and `key`.

A call no placed node would take is refused at once, naming the labels, the account and the grant.
Otherwise the first node that takes it and claims it is the one that runs it. A label is any text a
placement's terms carry; `host=<name>` is the custom for one computer.

## Attach a computer

1. The node's owner, or the validators' vote, places workspace on the node (halo `PlaceOn`).
2. The owner allows the node the grants its tools need (halo `Allow`). A new node takes every default
   grant but `shell`, so an owner who wants agents to run commands there says so.
3. The placement's terms (halo `Terms`) give it its labels, say whether it is `reserved` (it then
   takes only calls that want one of them), and name the accounts it takes, anyone's when they name
   none. The node's owner sets them; on a node its owner attached, workspace's placers or the
   validators' vote do, and the owner says only whose calls it takes.
4. The owner says how far each agent reaches with `Reach`. Until then an agent is confined, with
   nothing opened.

## How far an agent reaches

`Reach` is kept per node and agent, and only that node's owner sets it:

| reach | what the agent's shell sees |
|---|---|
| `Confined { opened }` | writes its own folder in the placement's alone, and reads the computer's system folders and each path in `opened`, read-only or writable, on the computer's network. The default, with nothing opened |
| `Full { opened, connect }` | the same folder and paths, run as a compute run is: no other process of the computer in sight, and only its node and the TCP ports in `connect` reachable. A node whose halo cannot confine so refuses the call |
| `Unconfined` | whatever the user the halo runs as reaches |

`Reach { reach: None }` takes an agent back to the default.

## Who may call each op

| op | who |
|---|---|
| `Route { want, call, delivery, wait }` | the program the sending agent's script calls. Queues one call; answered as the call ends |
| `RouteCarrying { want, call, delivery, wait, carry }` | the same, for a call whose command may send ops and ask queries as the agent while it runs; `carry` is the prefix the caller hears each under |
| `Rejoin { delivery }` | the program that made the open call `delivery` names. It waits on the call from this run on; the run that waited before is answered that it was rejoined |
| `Claim { id }` | a node whose placement takes the queued call |
| `Act { id, program, request, ask }` | the node that claimed a call routed with a `carry`, while it is open |
| `Answer { id, answer }`, `Events`, `End { id, events, end }` | the node the call is made on: whole, or as a stream's beats and its end |
| `Expire { id }` | workspace's own scheduled run |
| `Reach { node, agent, reach }` | the account that owns the node |

`Pending`, `Request` and `Reach` are answered for anyone.

A call waits `wait` blocks, 64 unless it says, first to be claimed and then to be answered; past
either it expires and its caller is refused. A streamed call's wait is renewed by what the node sends.

## The crates

`contract` is the words, `chain` this program, and `halo` the code each placed node runs: it claims
what its placement takes, runs the tool and answers.
