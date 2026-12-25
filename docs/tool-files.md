# Tool files

A call whose result is in before the next model call is answered by it in place. One still running
is acknowledged, and its result arrives later as an input of its own, so the agent can keep working
meanwhile. A result asks the model again as the agent's `tool_continuation` says
(`crates/app/harness/README.md`). An answer that only says a stream opened does not: the turn rests until news
of it arrives. An op whose work goes on after its answer (`ends = later` in its program) says so
beside that answer, and how it ends arrives as a message of its own.

A tool file is a TOML file in files that harness offers an agent as a tool. Nothing is compiled or
deployed per tool: writing the file is the whole of it, and the agent has the tool on its next model
call. A tool file only sends queries, ops and egress service calls its agent could send itself, as
that agent, so it adds no power.

## Where a tool file lives

- `/shared/tools/<name>.toml`: every agent's. Who may add one is `/shared/tools`'s write list.
- `/home/<agent>/tools/<name>.toml`: that agent's alone. Where both hold a file of one name, the
  agent's own takes the place of the shared one. `/home/<agent>` is the home files keeps for the
  account, which files' `Homes` answers and a rename leaves as it is.

- In a program's own code (`Program::TOOL_FILES`): every agent's, while that program runs. This is
  how a program brings the tools it is used with, such as forge's `forge_*`: they come and change
  with its code, and nobody writes them on a new network. A file of the name in either folder takes
  the place of the program's.

Only `*.toml` files directly in those folders are read. A file removed is a tool gone on the next
call.

## The file

```toml
name = "forge_merge"                  # the file's own name, 1 to 64 letters, digits, _ and -
description = "Squash-merge a forge change into its target branch, refusing if either side moved since it was read."
doing = "merging a change"            # optional: what an agent is doing while it runs, as people read it beside the agent; its name as words without it
icon = "git-merge"                    # optional: the picture of the tool where people see an agent at work, by its Lucide 1.x file name; a name Lucide does not have draws nothing, and a file without one shows the kind of its steps (a magnifier, a pencil, a terminal)

[input]                               # each field is a property of the tool's input, required unless `optional = true`
repo = { type = "string", description = "repository, e.g. programs" }
number = { type = "integer", description = "the change's number" }

[[step]]                              # the steps run in order, as the calling agent
query = "forge"                       # a query of program forge; `op = "forge"` sends an op
body = { change = { repo = "$repo", n = "$number", page = {} } }
as = "change"                         # what later steps and `returns` call its answer

[[step]]
op = "forge"
body = { squash_merge = { repo = "$repo", change = "$number", from = "$change.change.change.from", into = "$change.change.change.into", expected_from = "$change.change.source_head", expected_into = "$change.change.target_head" } }
as = "merged"

[returns]                             # optional: the call's result
text = "Merged #$number → $merged.merged.oid"
```

- `type` is a JSON Schema type: `string`, `integer`, `number`, `boolean`, `object` or `array`.
- `schema` (a table, optional) carries more of the field's JSON Schema to the model beside its
  type and description: `schema = { items = { type = "string" } }`, `schema = { minimum = 1 }`.
  harness checks a value against `type` alone.
- `optional = true` makes an input optional. A value that is exactly `"$x"` for an optional input
  the call leaves out drops its key from the object holding it; inside other text or a list, an
  absent `$x` fails the call, naming it.
- `body` is the query or op exactly as `network_query` and `network_call` take it, in the shape
  `network_schema` gives. TOML has no null: leave an option field out.
- A step's `as` holds a query's reply as `network_query` reads it, or what an op returns as
  `network_call` reads its `returned` (null when it returns nothing). Nothing is unwrapped: the
  variant is part of the path (`$change.change.source_head`).
- With no `[returns]`, the result is the top-level steps' `as` bindings as JSON. `[returns] json`
  instead of `text` names a reference to a text that is JSON (forge's `Reply::Tool.json`), and
  that JSON is the result itself, unwrapped.
- A `[returns]` whose references don't resolve once the steps ran answers `unsaid` alone,
  naming the reference and what it found there, and none of the steps' bindings.
- `answer = "nil"` (top level; `"result"` when left out) makes the tool a nil tool: each call is
  answered at once with a fixed text, never holds a `sync` turn, and only a failure comes back,
  as an input. Its fixed answer asks the model again like any result: only a turn that posts
  ends there, as harness's `post` tool says. A result tool's input also offers `detach: true`,
  which acknowledges that call at once instead of waiting for its result; on a tool with a step
  that streams, it asks the model again as soon as the stream has started.

## Scoped control

A step can instead select a boolean branch or iterate an array.
Operands use the same `$` substitution as send bodies: a whole reference preserves its JSON type.
There is no truthiness, arithmetic, general script body or unbounded loop.

```toml
[[step]]
each = "$items"
as = "item"

[[step.do]]
if = "$item.enabled"

[[step.do.then]]
query = "chat"
body = { channel = { channel_id = "$item.channel" } }
as = "found"

[[step.do.else]]
query = "chat"
body = { channel = { channel_id = "general" } }
as = "fallback"
```

`if` requires a boolean and `each` requires an array after substitution.
`then`, optional `else`, and `do` hold ordinary steps, including nested control.
Only the selected branch runs; array items run in order, each body finishing before the next begins.
`as` on `each` names the current item and must be a fresh binding.
Bindings created inside a branch or iteration are local: they may feed later sends in that body, but do not escape it or leak into the next iteration.
Use `[returns]` to expose only the final summary rather than intermediate top-level bindings.
All sends still use the original agent's authority and existing continuation/completion path.
This adds no transaction boundary: existing kernel atomic units remain unchanged, including effects already completed before a later failure.
A stream ends the tool call, so it can only occur at a terminal position, never inside an iteration or before another step, and cannot be combined with `[returns]`.

## A step that calls an egress service

A step may name an egress service instead of a program: harness sends the call an HTTP request as
the agent, through egress, as it sends every write of a tool.

```toml
[[step]]
service = "compute"                   # a registered egress service, not http or relay
method = "POST"                       # GET, POST, PUT, PATCH or DELETE; POST when left out
target = "/v1/read"                   # the path on the service; `$` references are filled in
body = { path = "$path", offset = "$offset" }   # any JSON, sent as one application/json part
as = "read"
```

- Answered whole: a 2xx answer's JSON (or its text) is what `as` holds. Any other status fails the
  call in the service's words (`step 1 (service compute): compute answered 404: no such run`), or,
  when the body is no JSON, by its status and media type (`compute answered 530 with a text/html
  body, not JSON`).
- An image: a 2xx answer whose `content-type` is png, jpeg, gif or webp is written into files as
  the agent, at `/home/<agent>/seen/<thread>-<call>-<step>.<ext>`, and shown to the model as
  `image_view` shows a file. `as` holds `{path, snapshot, media_type, size, width, height}`. The
  path is the call's own, so a call run again (a rerun after a harness update) finds it: the
  same bytes keep the file already there, other bytes are written over it.
- `keep = "<files path>"`, on a step answered whole (a service step, or an op step whose op
  answers an HTTP response, as an egress request with whole delivery does): the answer's body is
  written whole at that path in files as the agent, whatever its status, and `as` holds
  `{path, snapshot, status, headers, size}` in its place, so the body never comes into the
  conversation and a failed status is kept, not refused. The path takes `$` references as a body
  does. A file there already holding those bytes is kept; other bytes are written over it.
- `stream = true`, on the last step only: the call answers at once that it streams, which by
  itself does not ask the model again (`detach: true` on the call does), and the
  conversation hears its end once, when the service's `text/event-stream` says `ended` (its data is the
  call's result) or `refused` (its failure). A `note` event before then is told to the
  conversation as it arrives, its data as it is (a compute machine notes each phase of
  its run: placing inputs, running, keeping), and the stream goes on. The call has no deadline and
  asks the service for no heartbeat: it ends by what the service says, as lost when its node is no
  longer placed, or when someone ends it with harness's `LetGo { of: Stream { watch } }`, `watch`
  being the number the call was answered with. A call answered whole has no deadline either:
  `LetGo { of: Call { thread, call } }` ends one still running. A stream that ends before `ended` or `refused` wakes the conversation saying it is
  no result and that what it ran may still be running on the service. A streamed step has no
  `as`, and its tool no `[returns]`.

## A step that calls a workspace

A step may name the labels it wants of a machine instead: harness sends program `ducktape-industries/workspace` a tool
call as the agent, and workspace hands it to the only placed node whose workspace
placement's terms take it (the terms the node's owner, or on an attached node the program's placers or the vote, rule on the placement carry
every label it wants, a `reserved` placement takes only calls that want some, and terms that name
callers only theirs) and whose machine grants the tool: shell for bash, stop, read, write, edit,
grep and glob, screen for screenshot, input for move, click, drag, scroll, type and key. That
node's workspace placement runs it on that computer as far as the node's owner lets the agent
reach (workspace `Reach`): by default confined to the agent's own folder under the placement's,
which it writes, and the computer's system folders, which it reads, plus each path the owner opens
to it, read-only or writable; or unconfined, as the halo's user. The answer names the node. Where
several nodes would take a call, the first to claim it has it. A call waits until its node answers,
and one no node has claimed is refused once no placed node would take it.

```toml
[[step]]
workspace = { node = "$node" }        # a node's key; or labels = ["host=build-1"], or {} for any
tool = "read"                         # a tool the node's workspace placement answers
body = { path = "$path", offset = "$offset" }   # the tool's arguments
as = "read"
```

Its labels and node are filled in as a body's strings are (`labels = ["$where"]`,
`labels = ["host=$host"]`), and each must come out a string; an absent optional input in a label
fails the call, naming it, and one that is the whole `node` names none. A file or a command is on the
node it was made on alone, so tools that go on where another left off name the same node: written in
the tool file, that node is the one its agent works on. `stop` needs none: it goes to the node the
command it names runs on.

A `bash` step with `background = true` streams whether or not it says so when it is the last: the
conversation hears a note whose `started` names the command's `id`, `node`, `pid` and `log`, the file
its output goes to, and then its end. Such a command sends no op as its agent.

It answers as a service step does: whole (an HTTP response read the same way, images and `keep`
included), or with `stream = true` on the last step as a service stream, its events taken from
`ducktape-industries/workspace` alone.
A screenshot answers a blob the node put, sealed to model's opener key and bound to
the program, agent and node the call came from: harness holds it for the conversation without
reading it, beside the agent and the node the whole answer names, and the model node that answers opens it and shows
it to the model with the result only where those match; and `as` holds `{blob, size, width, height, display}`. A step that takes a
screenshot neither keeps nor streams it. Until a node runs model there is no opener key, and a screenshot is
refused.

The opener key is one ed25519 key. The first node model is placed on draws it and records its
public half with its own node key, so no person holds the secret and no vote is needed; when no
node model runs on holds the key named now, the next one draws another, also a node that comes back
holding an earlier key. The secret
lives only on the nodes model is placed on: a node keeps the secret model's row for it carries only
when it is that key's, and each node holding it seals it on only to the other nodes halo places
model on now and model's accounts sit on. So whoever may place model on a node can read every screenshot taken while that node holds the
secret. Taking a node off model does not take the secret back. The validators' vote may name a new key in
model's params, which wins over the drawn one, and a
screenshot sealed to the old one reaches the model as words, to be taken again. No node holds a
voted key's secret until one is given it, so the first node gets that secret by hand, and until
then every screenshot reaches the model as words: the validators make the key pair on a trusted machine, seal its 32-byte seed
with the program's name (`abi::encode(&("ducktape-industries/model", seed))`) to that node's key as an age file, send
model `Opener { node, key, sealed }` as the node's owner, and delete the pair; the nodes pass it on
from there.

## A step that runs on a compute machine

A last step may name the labels a compute run wants instead: harness sends program `ducktape-industries/compute` a
Run as the agent, which waits in compute's queue until an offering halo node whose compute slot's
terms take it claims it (the terms the node's owner, or on an attached node the program's placers or the vote, rule on the slot carry every label the run wants, a
`reserved` slot takes only runs that want some, and terms that name callers only their runs); a run naming a toolchain no node's offer holds is refused at once. The node's compute placement
runs it confined on that computer and the chain commits its log and `$OUT` under `keep.to`, which
harness hands compute as the run's own folder (Run's `keep`, never the node's word): compute
commits nothing outside it, and only where the agent itself may write.

```toml
[[step]]
compute = { labels = ["host=build-1"] }   # optional: compute = {}
body = { toolchain = "$toolchain", command = "$command", inputs = "$inputs", keep = { to = "$keep_to", outputs = "files" } }
```

Its labels are filled in as a workspace step's are, so a tool can take the label as an input
(`labels = ["$label"]`); the run wants the filled-in label, never the reference.

It always streams, told to its
conversation as each `note` and answered by its `ended` or `refused` event, from `ducktape-industries/compute` alone.

## `$`, the only thing harness fills in

A string that is one reference alone (`"$number"`, `"$change.change.source_head"`) becomes that
value with its own JSON type, so an integer input stays an integer. A reference inside other text is
written into it (a string as it is, anything else as JSON). A path walks object keys and array
indexes (`$found.items.0.name`). `$conversation` is the number of the conversation that calls
the tool, so a step can name it (forge_change_open's last step binds the change's room to it);
no input is called `conversation`. `$$` is a dollar sign. There are no expressions: a step's only
logic is an `if` on a boolean and an `each` over an array ("Scoped control", above), and a tool that
needs more belongs in a program (as an op or a query) or a script in the tools repo.

In a service step's `target`, each value a reference fills in is percent-encoded (`%XX`, the
upper-case hex of each UTF-8 byte); the file's own text is sent as written. Before the target's
first `?` (its path), everything but the unreserved characters (`A-Z a-z 0-9 - . _ ~`) and `/` is
encoded, so `"/v1/files$path"` with `$path` = `/home/a b` is `/v1/files/home/a%20b`. After it (its
query), only the unreserved characters pass, so a value may hold `&`, `=`, `/` or `#`.

## Checked before it is offered

harness checks a folder's tool files when a model call finds the folder, or the code of any program
that runs, changed since it last did, and keeps what it found (`tool-folder/`) for the calls after
it, so an edit still reaches the next model call. A file is offered only when it parses with no
unknown keys, its `name` is its file's and none of harness's own tools', every `$` in a step's body,
`keep`, `target` or `labels` names an input or an earlier step's `as`, every query or op step's body fits its program's live schema (read from
the program's code), and every service step names a service, a method and a target, each `$` string standing for a value of any type. A file that fails is left out,
and the agent's system prompt says why in one line, in the codec's own words:

```
- File tools left out: tool broken: step 2 (op forge): at op.SquashMerge: there is no field number; the fields are repo, into, from, expected_into, expected_from, message, change
```

harness's `Query::AgentTools { agent }` lists every tool an agent gets, each with its source
(harness's own, or the file's path and the snapshot it was read at), the shared files its own take
the place of, and those reasons.

## Running

A call's input is checked against `[input]` before it runs. The file is read again when the call
runs, so a file changed in between runs as it is now. A tool whose every step is a query is a read:
it runs off the block path, as harness's own read tools do. In any other tool a query step answers
in place, in the block of the step after it, but for one that asks files what a file holds (`read`,
`grep`, `grep_any`, `grep_files`, `link_preview`, `personal_contents`): no block reads that, so a
member answers it outside the block and the walk goes on a block or two later. An op step or
a service step is sent as the agent and the walk goes on from what it returns. A step the program refuses stops the
tool, and the result names it: `step 2 (op forge): wrong_state: …`; in a tool of one query or op
step, the program's refusal is answered as it is. What earlier op steps did stays.

The code: `crates/app/harness/src/tools/file.rs`; the schema check is `borsh_json::fits`.
