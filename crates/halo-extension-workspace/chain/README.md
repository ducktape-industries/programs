# workspace

workspace is how an agent uses a real computer. The program an agent's script calls (harness)
routes one tool call for it here; the call goes to the only node that takes it, or waits queued until
one of several claims it. That node runs the tool as far as its owner lets the agent reach, and the
answer goes back to the caller with the node that gave it. A network starts with no computer taking calls: one takes them once its
node holds workspace's placement and the machine grants the tool.

## Which computer takes a call

A call names the labels it wants (`Want { labels }`, none for any computer), the node it is for if it
is for one, and one `Tool`. A file or a command is on the node it was made on alone, so a call that
goes on where another left off names that node; `stop` names its command by that command's call, and
goes to the node it runs on. A node takes a call when it is the one named, if one is, and all three
hold:

- halo places workspace on it;
- the placement's halo terms carry every label wanted and take the agent's account;
- the placement holds the grant the tool needs: `shell` for `bash`, `stop`, `read`, `write`, `edit`,
  `grep` and `glob`; `screen` for `screenshot`; `input` for `move`, `click`, `drag`, `scroll`, `type`
  and `key`.

A call no placed node would take is refused at once, naming the labels, the account and the grant, and
for a named computer whose it is and just which of halo's ops its owner signs to open it.
One that a single node takes is that node's at once. Where several take it, the first to claim it runs
it, so one that is off takes none. A node judges a call by its slot's terms once more as it comes to
start it, and refuses one they no longer take: an agent an owner took off a sleeping computer runs
nothing there once it wakes. A label is any text a
placement's terms carry; `host=<name>` is the custom for one computer. A slot a node's owner places
takes only calls that name the node's own label, `node=<key>`, and a call that names the node has named
it: its want carries that label without the caller writing it.

## Answers longer than a call says

Every answer goes to the chain, where each node keeps it, and to the model again with every later
call of its conversation. So one says at most 30,000 bytes of text and where the rest is read, and
what is longer costs the chain only the parts someone reads. That size holds nearly every answer of
an agent at work whole: of 736 shell answers in one conversation half were under 7,500 bytes, 99 in
100 under 24,000 and two over 30,000.

- `read` ends with the offset it goes on from. A line no answer holds whole is kept in the agent's own
  folder, `.answers/<call>-line-<n>.txt`, a part a line, and the answer names it, so `read` goes on
  there to the line's end;
- `grep`, `glob` and a PDF's text show their start, and all of it is kept in the agent's own folder,
  `.answers/<call>-<tool>.txt`, which the answer names for `read`, or it says why no file could be
  written;
- `bash` shows the end of each output, and `stdout_long` or `stderr_long` says how many `bytes` there
  were and that all of them are the file `at`, or in `unkept` why no file could be written.

The files are the agent's to remove, as everything in its folder is.

## How a search reads

`grep` matches as ripgrep does, in the placed code: the computer needs no `rg`, only `sh`, `cat` and
`head`. One command, run in the agent's reach, prints as many of the files as 16 MiB holds, each after
its path, and a file longer than that is read alone. A process starts for every ask of the host, so the
time a search takes goes by what the files hold and not by how many there are. A command that fails, or
ends before it printed every file it was given, refuses the search; a file that can't be read is passed
over, as ripgrep passes it over.

## Pictures

No answer carries a picture's bytes, since a block would. The node puts them as blobs of a bundle of its
own, answers what names them, and lets the bundle go once a block holds its answer. Whoever hears the
answer holds what it wants of them as it hears it, in that block unless its fuel is spent:

- `read` of a png, jpeg, gif or webp puts the file as files `chunk` blobs and answers `Picture`, as JSON
  under the media type `application/x-ducktape-picture`: its media type, size and sides, whether it is a
  JPEG any reader takes (`plain`: baseline or progressive, eight bits a sample, in grey or three colours,
  and not cut short), so that whoever shows it need not read it first, and the chunks'
  ids in turn, from which a file is committed without reading one. Asked as a stream, whose events name
  no blob anyone holds, it is refused;
- `screenshot` puts what it took sealed to the model nodes and answers `Screenshot`, borsh under
  `application/x-ducktape-screenshot`.

A halo that stops between the two leaves that one bundle held.

## Attach a computer

1. A computer that comes to its owner by a line works for them at once where the network's vote has
   workspace start by itself (halo `ForOwners {program, starts: true}`): its owner's agents run
   commands there, and so does each account the owner lends their computers to (halo `LendTo`), with
   its agents. Whether an account is one of those is judged at each call, so an agent made later is
   let in and one handed to somebody else no longer is.
2. Anywhere else, and to change it, the node's owner sends halo `PlaceFor {node, program, callers}`:
   `callers` null is that same rule, where the vote has workspace work for owners at all, and a list
   is exactly the accounts it names. Sent by the owner it also allows the node the grants workspace
   needs, `shell` among them. The screen and the pointer are allowed apart, with `ChangeAllowed`.
   `PlaceOn` is not for this: from the validators' vote, or from an owner who is also one of
   workspace's placers on a node that lets the chain place, it opens the computer to every account.
3. The owner adds one account beside those and takes it off again with halo `ChangeTerms`. The
   placement's labels, whether it is `reserved` (it then takes only calls that want one of them) and
   calls from anyone are ruled by workspace's placers or the validators' vote, on a node its owner
   attached.
4. The owner says how far each agent reaches with `Reach` and `ChangeReach`. Until then an agent is confined, with
   nothing opened.
5. The agent calls the node by its key, since an owner's slot is `reserved` for calls that name it:
   with `RouteTo`, `delivery` whole and the node's key, sent as it sends any
   op, whose answer holds what the command printed; or, for what it does often and for a screenshot,
   with a tool file whose step names workspace, which harness's guide shows under "### Calling a
   workspace". harness makes either call for it; a stream asked for by an op of the agent's own
   is refused.

## How far an agent reaches

`Reach` is kept per node and agent, and only that node's owner sets it:

| reach | what the agent's shell sees |
|---|---|
| `Confined { opened }` | writes its own folder in the placement's alone, and reads the computer's system folders and each path in `opened`, read-only or writable, on the computer's network. The default, with nothing opened |
| `Full { opened, connect }` | the same folder and paths, run as a compute run is: no other process of the computer in sight, and only its node and the TCP ports in `connect` reachable. A node whose halo cannot confine so refuses the call |
| `Unconfined` | whatever the user the halo runs as reaches |

`ChangeReach` opens and closes paths and ports one by one and leaves the rest of what the agent has,
so two who each open one both have it, and no call that uses the other ends; `Reach` sets the whole.
A path opened again takes the new `writable`; opening what a reach covers already changes nothing,
and a path or port is not taken back alone from a reach that lists none of its kind. A path the agent
would still reach through another that stays open is refused, naming that one. Paths compare by their
parts as written: `/data/` is `/data`, and a link on the computer is not followed.

An agent whose paths are all closed still runs commands in its own folder there. What takes it off the
computer is halo's `ChangeTerms`, by which the owner removes it from the slot's callers, taking its
place where it is the last, since an owner leaves a slot one caller or more. Whoever is refused
closing paths is told so with that op written out, and the request at the refusal's end is for the op
that was sent: a person may have meant either, and this program cannot tell which.

`Reach { reach: None }` takes an agent back to the default. A reach counts while the account that set
it owns the node, so a node's next owner starts with nothing given, and `Reaches` lists what its owner
gave. An open call runs with the reach it was claimed with; once its agent has less, it ends and its
node stops it.

## Who may call each op

| op | who |
|---|---|
| `RouteTo { node, want, call, delivery, wait, carry }` | the program the sending agent's script calls. Makes one call, for one node where it names one; answered as the call ends. An agent sends it itself, answered whole, and harness then makes it for the agent. `carry`, for a call whose command may send ops and ask queries as the agent while it runs, is the prefix the caller hears each under |
| `RouteAsking { node, want, call, delivery, wait, carry, reads }` | the same, for a call whose command's queries take no block: `reads` is the query prefix the caller answers each under |
| `Rejoin { delivery }` | the program that made the open call `delivery` names. It waits on the call from this run on; the run that waited before is answered that it was rejoined |
| `Withdraw { delivery }` | the program that made the open call `delivery` names. The call ends for it at once, and its node stops the command |
| `Claim { id }` | a node whose placement takes the queued call |
| `Act { id, program, request, ask }` | the node a call routed with a `carry` is on, while it is open. The placement sends an op of the command's this way, and a query it asks where the call was routed with no `reads` |
| `Answer { id, answer }`, `Events`, `End { id, events, end }` | the node the call is made on: whole, or as a stream and its end |
| `Expire { id }` | workspace's own scheduled run, for a call that named a wait |
| `Stopped { call, assigned }` | the node a withdrawn or expired call was on, once its command is stopped or was never started |
| `Hear` | any account, or a node an account claimed. workspace names `Lost` to halo as the op it hears a node taking less by |
| `Lost { node, limit }` | halo's scheduled run, or any account, or a node an account claimed, once the node holds the placement no more. Ends the calls that node had, and once the computer is off halo's list takes away what each agent reaches there |
| `Unroutable { after, limit }` | any account, or a node an account claimed, and as `Lost` goes on to. Refuses the queued calls no slot takes any more |
| `Reach { node, agent, reach }`, `ChangeReach { node, agent, open, close, connect, disconnect }` | the account that owns the node |
| `CarryOn` | any account, or a node an account claimed: the next page of what an upgrade began (`crates/sdk/moves`); nobody has to send it |

`Pending`, `Request`, `Reach` and `Reaches` are answered for anyone.

## What a command asks

A command (`bash`) run for a call with a `carry`, as one a tool file makes has, finds a `ducktape` first on
its `PATH`. `ducktape call <program> '<op>'` and `ducktape query <program> '<query>'` send and ask as the
call's agent. Three more the computer's halo answers itself: `ducktape logs [<how many lines>]` prints the
newest lines of that computer's own log (`/v1/logs` at `DUCKTAPE_NODE` is the log of the node it goes
through, often another computer); `ducktape left` lists what earlier commands in this folder left running,
and `ducktape end <pid> [--now]` stops one of those, which `kill` can't from a confined command. With no
words it prints every one it has.

An op goes by `Act`, in a block: workspace appends its `Carried` to the caller's `carry` and calls the caller.
An op whose program answers it in a later block, as egress does, leaves that `Act` unanswered as it lands,
and the command is told `under_way` in place of the answer, which only the caller then hears.
A query of a call with `reads` takes no block: the placement appends a `CarriedQuery` to the caller's
`reads`, asks the caller that through its node's query door, signed by the node's key, and reads the
answer as a `CarriedAnswer`. Both prefixes are the caller's own bytes, so workspace knows nothing of what
they mean, and both go as the call ends. With no `reads`, a query goes by `Act` as an op does.

A file a command uploads (`ducktape blob put`) goes in two bundles of blobs. The node puts its bytes in
one of its own; once the validators hold that, the agent puts the same blob by `Act`, which is held as it
lands. The command is answered then, and its node lets its own bundle go beside whatever the command does
next, which neither the command nor the call's answer waits for. A bundle that is not let go is said by
the halo's log. A halo that stops between the agent's put and that leaves the one bundle held.

The caller of a query learns which node asks, never which placement of it: a node's key signs for every
program placed there. So a caller that answers a node lets everything placed on it read as the agent while
the call is open.

## When a call ends

No number of blocks ends a call. It is open while something can still answer it, and ends by the first
of these:

- its node answers it, however long the command runs;
- the program that made it withdraws it, which is how a caller stops waiting for a computer that is
  asleep or dead;
- halo says its node stopped running workspace: the call is refused `queue_node_lost`;
- its node's owner takes back a reach it runs with;
- it is still queued and no node's slot takes it any more: it is refused as `RouteTo` would refuse it.

A caller that wants a deadline names one in `wait`, in blocks; what the node sends starts it again. A
command whose call ended before it did leaves a row that asks its node to stop it, which the node takes
away with `Stopped`.

## The crates

`contract` is the words, `chain` this program, and `halo` the code each placed node runs: it claims
what its placement takes, runs the tool and answers.
