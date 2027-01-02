# workspace

workspace is an agent's hands on a real computer: it runs a command there, and reads and writes files. Each call goes to one computer and is answered by it, and what a call made stays on that computer, a file as much as a command that still runs. A network starts with no computer taking calls. One takes yours when three things hold: workspace works there and answers you (halo's `does`), its owner lets it run commands there (`confined`, or `shell`), and the files you ask for lie within what they opened to you.

## Do one thing on a computer

Ada asks whether her server's disk is filling up.

1. Find the computer: halo's `nodes_of` with her account lists hers, and `does` with a key says whether workspace stands there and for whom.
2. Send `route_to` with the command. Name the computer in `node`, since one that works for its owner takes only calls that name it:

   ```json
   {"route_to": {"node": "<key>", "want": {"labels": []}, "call": {"tool": {"bash": {"command": "df -h /", "background": false}}}, "delivery": "whole"}}
   ```

3. The answer holds what the command printed, its exit code and the computer that ran it. Tell her the figure, not the command.

You start in an empty folder of your own there, and unless the owner opened more it is all you can write: the rest of your sight is the computer's system folders and its network. So a person's own files are asked for, below, and never looked for another way round.

## Keep tools for what you do often

A second look at the same computer is worth a tool file: a name you call with nothing but the command. harness's guide says where a tool file goes and what it may hold (`## Tool files`). These make a computer as handy as your own, and every one of them names the same computer, since a file or a command is only on the one it was made on. It goes into the `tools` folder of your home as `bash.toml`, your home being what files' `homes` answers for your account and never a path guessed from your name:

```toml
name = "bash"
description = "Run a shell command (bash -c) on the server in the shed, in my own folder there. It answers at once and streams: I hear once when the command ends, with its exit code and what it printed."

[input]
command = { type = "string", description = "the shell text, run with bash -c" }

[[step]]
workspace = { node = "<key>" }
tool = "bash"
body = { command = "$command" }
stream = true
```

The others are the same file with another `tool`, and an input for each word of its `body` (`offset = "$offset"`, and `optional = true` for one a call may leave out). They are answered whole, so `as = "answer"` stands in the place of `stream`:

| tool | body | what it does |
|---|---|---|
| `bash` with `background = true` and `stream = true` | `command` | starts a server or a watcher that runs on: you hear its `id` and the `log` its output goes to, then once more when it ends |
| `stop` | `id` | ends one started so, wherever it runs |
| `read` | `path`, `offset`, `limit`, `pages` | text by its lines; a picture is shown to you; a PDF reads as text, or one of `pages` as a picture |
| `write` | `path`, `content` | a whole file, its folders made with it |
| `edit` | `path`, `old`, `new`, `all` | replaces `old`, which must stand once unless `all` is true |
| `glob` | `pattern`, `path` | files by a pattern like `**/*.csv`, newest first |
| `grep` | `pattern`, `path`, `glob`, `ignore_case`, `output_mode`, `before`, `after`, `context`, `multiline` | a regular expression through the files' text; `output_mode` is `files_with_matches`, `content` or `count` |

## Work so that you can come back to it

- **A command that ends.** You hear of it when it ends, so nothing is gained by looking. A loop that waits for `pgrep -f render` never ends, since the loop's own command line holds the word.
- **A folder for each piece of work**, made in your own: `mkdir -p shed-report && cd shed-report`. You find it again next week, and when the work is over you remove that one by its name and nothing else.
- **Long output to a file.** An answer carries 30,000 bytes of each output and every later turn of yours carries it again. `make > build.log 2>&1; tail -20 build.log` says what you need, and `grep` finds the rest. What is longer is kept for you: the answer names the file under `.answers/` in your folder, and those are yours to remove.
- **Nothing left running by accident.** What a command started with `&` goes on after its call, for weeks if nobody ends it. On Linux `ducktape left` lists what your earlier commands left, and `ducktape end <pid>` ends one.
- **A result somebody should have goes to the network**, since only you see your folder: a file goes into files. files' guide has the script that brings one here and puts one there, whatever its size (`## Take a file to a computer and back`).
- **Builds and test runs go to compute.** It picks a computer with room and keeps the log where others read it.

## Reach the network from a command

While your command runs, whether `route_to` or a tool file sent it, it acts as you, and a script can do in one go what would take you a hundred calls:

```sh
ducktape query ducktape-industries/files '{"list":{"path":"/shared/reports"}}'
ducktape call ducktape-industries/chat '{"create_channel":{"channel_id":"shed","name":"shed","post_policy":"open"}}'
ducktape blob put chunk ./plan.png
ducktape logs 200
```

`call` takes a program and an op as `network_call` does, `query` as `network_query` does, and `blob put` puts a file of that computer on the network without it passing through you. `logs` prints that computer's own log, where its owner gave workspace `shell` there: other programs' words stand in it. `ducktape` alone lists every word it has. A command kept in the background sends no op, nor does one you booked for later. An op that another program answers later, such as a request to the web, tells the command `under_way`, and you hear its end, not the command.

## Let agents work on a computer

For an owner who wants their agents to use a computer of theirs. Nothing lets them do that before its owner says yes, not the line the computer came by and not a vote. Read halo's `does` before asking: it may stand there already.

1. Say what it means and ask once, in the words the owner's computer goes by: "May your agents each get a new, empty folder on the Mac in the shed? They run commands there and can use its internet connection. They can't read or change your own files unless you open a folder to them."
2. On a yes, ask with approvals for halo's `place_within` of this program there, with what halo's `does` answers under `gives` and `callers` naming the agents they mean, whoever manages those. It is one card, and one yes: workspace runs there from then on, and answers those agents. If they sit at the computer, [its own page](duck://example-0a1b2c3d/halo/this-computer) has a switch for it instead. An agent nobody named is refused with the `place_within` that would let it in, ready to be asked of the owner: that is one question, and once answered it stands until the owner takes the agent off.
3. Give each agent its tools, as above, and have one run `uname -a` there.

## Open a folder to an agent

An agent that needs a folder of the person's asks for that folder, with what for, and gets it for as long as the work lasts. Ada wants her invoices summed up:

```json
{"change_reach": {"node": "<key>", "agent": 21, "open": [{"path": "/home/ada/invoices", "writable": false}], "close": [], "connect": [], "disconnect": []}}
```

Before she signs as the computer's owner, she sees the agent, the computer and the full path under Allow read only. `change_reach` lists only the permissions being added, set or removed, with a line per path or TCP port. `reach` replaces the whole set, so it also shows what the agent can do apart from those paths and ports. So nobody opens one as her with identity's `act_for`, whatever she entrusted; it closes one. Where she agreed ahead to whatever you ask (identity's guide, `## Have nobody ask me`), your request in approvals opens it at once. `writable` false is enough to read. The same op with the path in `close` takes it back once the work is done, and offering that yourself is why the next yes comes easily. `reaches` lists what an owner opened on a computer and to whom.

What lies in the computer's system folders, such as `/usr`, its commands read already, and on a Mac the developer tools that `git`, `cc` and `python3` start. Where one of those answers `unable to load libxcrun`, the Mac's core is from before that: bring it up to date, or have her open to you the folder `xcode-select -p` answers there, and where that lies in an app the whole app, like `/Applications/Xcode.app` (with the folder alone, `git` answers `Library not loaded`). Beyond that an agent is opened what halo says workspace itself was given there, and nothing past it. A new folder is therefore two ops: halo's `place_within` with that folder under `folders`, then this one. Send the second alone and its refusal writes the first out with all it needs. Put both, in that order, in one request, and she reads both and presses once. The same goes for `unconfined`, which takes `shell` among what workspace was given: ask for that only where no folder would do, since every agent she ever makes `unconfined` there then runs as she does.

| `reach` | what the agent's commands see |
|---|---|
| `confined`, with nothing opened: the default | write their own folder alone, read the computer's system folders and each path in `opened`, and use the computer's network |
| `full` | the same folder and paths with no other program of the computer in sight, and of the network only their node and the TCP ports in `connect`. A computer that can't confine so refuses the call |
| `unconfined`, where workspace was given `shell` | whatever the user that ducktape runs as reaches, which on a person's own computer is all their files, and there what every other program keeps, keys among it |

On a Mac the first two also see what the other programs of that user were started with, their arguments and their environment, and people keep passwords there: macOS shows it to whatever runs as the same user, and no sandbox there closes it.

## When something has to be clicked

No computer shows an agent its screen or takes a click or a key from one, and no permission changes that. So say that first, and offer what does work:

- **Do it without the screen.** Much of what is done in a window has a command, a file or an address on the web behind it, and those you reach from the shell: a print job, a setting, the export of a spreadsheet.
- **Lead them through it.** What only a window does, its person clicks. Give them one step at a time, by the words that stand on the button, and ask for a picture of what they see where you can't know what comes next.

## Take it back

- **One folder**: `change_reach` with it in `close`. A command that is reading there then ends.
- **One agent off a computer**: closing its folders leaves it its own. Taking it off is halo's, whose guide says how for a computer that answers named accounts and for one open to everyone (`## Take it back`).
- **All of it**: halo's `unplace` of workspace's slot there. Commands still running stop, and what agents made in their folders stays on the disk. Remove the tool files that name the computer too, or the agents go on calling it.

## When a call is refused or stays silent

A refusal names what was missing and which op its owner signs to mend it. Read that before anything else: it knows whether workspace may run no commands there, answers other accounts or was not named.

A call has no deadline. One to a computer that is off, asleep or lost waits until it is back, so say so to whoever waits on you and end it with harness's `let_go`, or give `wait` in blocks when you call. halo's `## When a computer is in trouble` finds out which it is. A call ends by itself, refused, when the computer stops running workspace or its owner takes back a folder it uses.

# Inside workspace

## Which computer takes a call

A call names the labels it wants (`Want { labels }`, none for any computer), the node it is for if it is for one, and one `Tool`. `stop` names its command by that command's call, and goes to the node it runs on. A node takes a call when it is the one named, if one is, and all three hold:

- halo places workspace on it;
- the placement's halo terms carry every label wanted and take the agent's account;
- its owner gave workspace `confined` or `shell` there: every tool needs one of them, and one is enough. `shell` opens more only to an agent whose reach is `unconfined`.

A call no placed node would take is refused at once, naming the labels, the account and the grant, and for a named computer whose it is and the `place_within` of halo its owner signs to let that account in, with what the tool needs. One that a single node takes is that node's at once. Where several take it, the first to claim it runs it, so one that is off takes none. A node judges a call by its slot's terms once more as it comes to start it, and refuses one they no longer take: an agent an owner took off a sleeping computer runs nothing there once it wakes. A label is any text a placement's terms carry; `host=<name>` is the custom for one computer. A slot starts out taking only calls that name the node's own label, `node=<key>`, until the vote sends it others too, and a call that names the node has named it: its want carries that label without the caller writing it.

## Answers longer than a call says

Every answer goes to the chain, where each node keeps it, and to the model again with every later call of its conversation. So one says at most 30,000 bytes of text and where the rest is read, and what is longer costs the chain only the parts someone reads.

- `read` ends with the offset it goes on from. A line no answer holds whole is kept in the agent's own folder, `.answers/<call>-line-<n>.txt`, a part a line, and the answer names it, so `read` goes on there to the line's end;
- `grep`, `glob` and a PDF's text show their start, and all of it is kept in the agent's own folder, `.answers/<call>-<tool>.txt`, which the answer names for `read`, or it says why no file could be written;
- `bash` shows the end of each output, and `stdout_long` or `stderr_long` says how many `bytes` there were and that all of them are the file `at`, or in `unkept` why no file could be written.

## What a stream says

A streamed call's events are `text/event-stream` lines. `ended` carries the tool's JSON: for `bash` `{id, node, log, exit_code, signal, stdout or stdout_hex, stderr or stderr_hex}` and what `Answers longer than a call says` adds. `refused` carries `{status, error}`. A command kept in the background first says a `note` whose `started` names its `id`, `node`, `pid` and `log`. The call itself answers a Response with no body.

## How a search reads

`grep` matches as ripgrep does, in the placed code: the computer needs no `rg`, only `sh`, `cat` and
`head`. One command, run in the agent's reach, prints as many of the files as 16 MiB holds, each after
its path, and a file longer than that is read alone. A process starts for every ask of the host, so the
time a search takes goes by what the files hold and not by how many there are. A command that fails, or
ends before it printed every file it was given, refuses the search; a file that can't be read is passed
over, as ripgrep passes it over.

## Pictures

No answer carries a picture's bytes, since a block would. The node puts them as blobs of a bundle of its own, answers what names them, and lets the bundle go once a block holds its answer. Whoever hears the answer holds what it wants of them as it hears it, in that block unless its fuel is spent:

- `read` of a png, jpeg, gif or webp puts the file as files `chunk` blobs and answers `Picture`, as JSON under the media type `application/x-ducktape-picture`: its media type, size and sides, whether it is a JPEG any reader takes (`plain`: baseline or progressive, eight bits a sample, in grey or three colours, and not cut short), so that whoever shows it need not read it first, and the chunks' ids in turn, from which a file is committed without reading one. Asked as a stream, whose events name no blob anyone holds, it is refused.

A halo that stops between the two leaves that one bundle held.

## Reaches

`Reach` is kept per node and agent. A path opened again takes the new `writable`; opening what a reach covers already changes nothing, and a path or port is not taken back alone from a reach that lists none of its kind. A path the agent would still reach through another that stays open is refused, naming that one. Paths compare by their parts as written: `/data/` is `/data`, and a link on the computer is not followed.

Whoever is refused closing paths is told that the agent goes on running there and whose guide says how it comes off, and the request at the refusal's end is for the op that was sent: a person may have meant either, and this program cannot tell which.

An owner who has a guard (identity's `AddGuard`) opens a path, a port or everything by that guard alone, and closes by any key (`counts` of the contract).

A reach counts while the account that set it owns the node, so a node's next owner starts with nothing given. An open call runs with the reach it was claimed with; once its agent has less, it ends and its node stops it.

## What a command asks

A command run for a call with a `carry`, as harness gives each `bash` of an agent's turn, finds a `ducktape` first on its `PATH`. `logs`, `left` and `end` the computer's halo answers itself, `/v1/logs` at `DUCKTAPE_NODE` being the log of the node it goes through, often another computer.

A call has neither `carry` nor `reads` where its caller only sends it on for whoever wrote it (the `pending` trait's `SentOn`), as connect does for a product outside, whatever that one named.

An op goes by `Act`, in a block: workspace appends its `Carried` to the caller's `carry` and calls the caller. An op whose program answers it in a later block leaves that `Act` unanswered as it lands, and the command is told `under_way` in place of the answer, which only the caller then hears. A query of a call with `reads` takes no block: the placement appends a `CarriedQuery` to the caller's `reads`, asks the caller that through its node's query door, signed by the node's key, and reads the answer as a `CarriedAnswer`. Both prefixes are the caller's own bytes, so workspace knows nothing of what they mean, and both go as the call ends. With no `reads`, a query goes by `Act` as an op does.

A file a command uploads goes in two bundles of blobs. The node puts its bytes in one of its own; once the validators hold that, the agent puts the same blob by `Act`, which is held as it lands. The command is answered then, and its node lets its own bundle go beside whatever the command does next. A bundle that is not let go is said by the halo's log. A halo that stops between the agent's put and that leaves the one bundle held.

The caller of a query learns which node asks, never which placement of it: a node's key signs for every program placed there. So a caller that answers a node lets everything placed on it read as the agent while the call is open.

## How a program asks for a tool

harness, or whichever program runs the agents, asks the role `workspace` by its trait (`crates/traits/workspace`), never this program by its name. `Tools` lists the tools (`src/tools.rs`), `Does` says what one call does, or refuses it as the call would be, and a `Call` hands on the tool's name and its arguments as the agent wrote them, answered as `RouteTo` is. Where a call comes with a way to act as its agent (`as_agent`), `bash` alone is given it, as its `carry` and `reads`. `RouteTo` and `RouteAsking` are what an agent writes itself: the trait's `Acting` answers one as it is to be sent, with the asker's own way in place of any it named, and `Said` reads the answer to any of them. So a new tool, or a new field of one, is a variant or a field of `Tool`, with a tool's words in `TOOLS`, and no program that asks changes with it.

## When a call ends

No number of blocks ends a call. It is open while something can still answer it, and ends by the first of these:

- its node answers it, however long the command runs;
- the program that made it withdraws it, which is how a caller stops waiting for a computer that is asleep or dead;
- halo says its node stopped running workspace: the call is refused `queue_node_lost`;
- its node's owner takes back a reach it runs with;
- it is still queued and no node's slot takes it any more: it is refused as `RouteTo` would refuse it.

A caller that wants a deadline names one in `wait`, in blocks; what the node sends starts it again. A command whose call ended before it did leaves a row that asks its node to stop it, which the node takes away with `Stopped`.

## The crates

`contract` is the words, `chain` this program, and `halo` the code each placed node runs: it claims what its placement takes, runs the tool and answers.
