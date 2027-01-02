# halo

halo keeps the network's computers: whose each one is, what it can do, and which programs do there what no block can, such as answering an agent's model, running its commands, building code or reaching the web. A program put to work on a computer holds a *slot* there. Four things decide whether its work gets done, and each is somebody else's to say:

- **What the program needs**, as grants such as `process`, `shell` or `http`. The validators' vote names them for each program (`grants`), and those it can do without (`optional`).
- **What the computer can do.** The computer says it itself, with a reason for each thing it can't.
- **What its owner gave it**: what that program may do there, such as using the internet, keeping keys, running commands or writing to the network as that computer, which other programs it acts in so, and which folders and servers of the computer it opens (`place_within`; `does` answers it under `given`). A new computer has no program on it, whichever line it came by.
- **Whose calls the slot takes**, which its owner says too: some accounts', or everybody's.

So a program runs on a computer by one act of its owner, `place_within`, which names the program, what it may do there and who may use it. No vote and no update adds to it. An owner who wants a whole computer to serve everybody opens it (`open_machine`), and every program there, now and later, answers everyone in the network. The network keeps one say: which computers get the work that names none, such as a repository's checks (`send_work`, from the validators' vote or whoever it lets say so for one program, `placers_of`). The founding places the few programs a network needs from its first day on the computer it is founded on. `does` with its key shows them, and its owner takes each off like any other.

Who belongs to the network and who validates is valset's to say. A computer can be on either list without the other.

## See what a computer can do

Read this before you promise anybody that a computer will do something. What it was set up for, and what is missing on it, is on the chain, and a person told yes by guess finds out only when the work fails.

1. `nodes_of` with the person's account as `owner` lists their computers by key; `nodes` lists everybody's. `writes` with a key names the account the computer acts as, and that account's name in identity is what the computer is called. Speak of it by that name, "your Mac in the shed", never as "this computer": they may be asking from a phone about one in another building. A name of `machine-` and eight characters is one nobody chose: ask its owner once what they call it, and keep that beside the key in your notes, since no op names a computer anew.
2. `does` with the key answers the rest in one read, a row for each program that could work there. `stands` is null where the program isn't placed; else it says whom it answers. `lacks` is what the program needs that the computer can't do, in the computer's own words where it gave any. `gives` is what putting it there lets it do, as `place_within` takes it, and `given` what its owner gave it there so far: whatever stands in the first alone is theirs to say yet, and where `is_kept_back` is true the program stands still until they do. `asks` names each power it may ask them for, those too that `gives` leaves out, as below. `does_there` answers one program alone.
3. How far a program goes on that computer is the program's own to say: which toolchains it builds with is compute's `offer`, which folders an agent may touch workspace's `reach`, which AI accounts it answers with model's `status`.

Ada asks whether her old laptop can build the app. `does` shows compute with `stands` null and `lacks` `[["process", "bwrap is not on this computer's PATH"]]`. So the true answer is: not yet, that laptop has no bubblewrap, and once she installs it there her laptop can.

## Put a program to work on a computer

Its owner does it, in one op, and nobody else has to agree. An agent does it by itself on a computer of its own. For anybody else's it asks that person, who presses once.

1. Read `does` for the computer. What stands under `lacks` no op changes: pass the computer's words on.
2. Send `place_within`, or ask its owner for it in approvals:

   ```json
   {"place_within": {"node": "<key>", "program": "ducktape-industries/workspace", "gives": {"powers": ["workdir", "submit", "confined", "upload"], "targets": ["blobs"], "folders": [], "servers": {"these": []}}, "callers": {"named": [21]}}}
   ```

   `gives` is all the program may do there: take what `does` answers under `gives` as it stands, and add from `asks` only what the work needs, saying why. `targets` are the programs it writes to as that computer, `folders` what the commands of `process` and `confined` open beside the program's own folder, each with its whole path, which counts only with no link in it, and whether they write there, and `servers` the ones inside the computer that `loopback` calls. `callers` names who may use it there beside the owner, or is `"everyone"` in the network. Their app shows them a card that names the program, each part of that, who may use it and that the computer keeps what the program logs there (`## Read what a program said on a computer`), whoever wrote the op, so they sign it themselves: identity's `act_for` places nothing, whatever they entrusted you with. Where they agreed ahead to whatever you ask (its guide, `## Have nobody ask me`), the request goes through at once.
3. Read `does` again: the program has a `stands`, and nothing under `unrunnable`. Then do one small piece of its work, since a slot that stands has not yet shown that it answers: a command through workspace, a run of a second through compute, a request through egress.

The same op lets somebody else use a program that stands there, or lets it do more: it adds to what is there and takes nothing away. So when a program turns you away on a computer, name yourself alone in `callers` and what it was given there already in `gives`, and its owner reads one question, whether you may use that program on that computer. Their yes holds for that computer and for you, not for another agent, one you made included.

A computer that is meant for everybody, such as a server its owner put up for the network, is opened whole:

```json
{"open_machine": {"node": "<key>", "open": true}}
```

Whoever names that computer then uses each program on it. On one with workspace that is a shell for everybody's agents, so say so before you ask. Two ops are left for its owner: `place_within` for a program that isn't there yet, and `open_machine` with false to close it, after which each program answers those it did before.

**Work that names no computer**, such as a repository's checks for compute or an agent's question for model, goes only where the network sends it, because whoever runs that computer can read it and answers for it. A slot takes it once it answers everyone and is no longer reserved. The second is the vote's, or that of whoever it lets say so for that program (`placers_of`):

```json
{"send_work": {"node": "<key>", "program": "ducktape-industries/compute", "sends": true}}
```

Whoever opens a computer asks for it in the same act, with valset's `ask`, a `send_work` for each program there. Where the computer's owner is also the network's only validator, both go in one request, kept all or none, with the second as `{"program": "valset", "payload": {"vote": {"role": {"role": "halo", "op": ..}}}}`.

For model that is also how somebody else's agent gets an answer. Whoever answers an agent steers it, so while model's slot is reserved it answers its owner and the agents they manage there, and nobody else, also where `callers` names them or the computer is open to everyone.

A server that listens only inside a computer, such as a model or a database its person runs there, is reached with the grant `loopback`, and `gives` leaves that optional power out. The vote offers it to a program (`change_optional`), and the owner lets that program have it with `loopback` under `powers` and the server's address under `servers`, like `{"these": ["127.0.0.1:8080"]}`. `place_within` answers under `waits_for_vote` which of the powers no vote has offered yet: the owner's yes to them stands, and the program has them there once the vote does. Before you ask an owner, say which server the program then reaches. A computer whose core is from before this op opens every such server to it, and to each program there that may have the power, so for one like that `servers` has to say `"every"`, and you say that.

A program that needs a command already on the computer, such as a coding agent signed in to its person's own account, has the grant `command`, which starts nothing until a person approves the command itself: `## Let a program start a command`.

Whoever its owner let in by name to a program with `shell`, as workspace has where it was given one, may have that computer start again as well (`start_again`). Tell the owner so before they say yes.

## Let a program start a command

Some work is done by a program that a person already has on their computer and is signed in to there, such as a coding agent that works within their own plan. A program of the network can start it, write to it and read what it answers, once that person approved that one command. The computer takes the file, its words, its folder and its ports from the approval alone, so whatever becomes of the program, it starts that and nothing else there, and no other program starts it.

Only a person approves one: whoever owns the computer, or manages the agent that owns it. Nobody they entrusted with the op (identity's `Entrust`) approves one as them, though such an account may take one back. Nobody asks them again once it may start, so they have to know what they sign. Before you ask, say in your own words what the command does for them, and that it can use the internet and send away what lies in its folder.

1. Read `does` for the computer. `command` under `lacks` comes with the computer's reason, on Linux most often that `bwrap` or `pasta` is missing. Ask the person where the file lies, or look in the folder its maker's own installer names.
2. Pick a folder for it alone. It is the command's home and the one place it writes, so its sign-in and its settings lie there too, apart from the person's own, and they sign in once more. Never name a folder that already holds something of theirs: the command could change it all, and what it leaves there runs with the person's full rights if they start it later.
3. Ask for the approval, with `sha256` null. For a program that doesn't run there yet, `place_within` goes in the same request after it, with `command` among its `powers`:

   ```json
   {"approve_command": {"node": "<key>", "program": "ducktape-industries/acp", "name": "agy", "command": {"file": "/home/ada/.local/bin/agy", "words": ["acp"], "parts": null, "sha256": null, "folder": "/home/ada/agy", "connect": [53, 443]}}}
   ```

   Nothing starts yet. As the program first tries to, it is told the checksum of the file that lies there.
4. Ask for the same approval with that checksum. From then on it starts. An update of the file ends that, and the program is told the new checksum: ask once more, and say that it was updated.

`connect` names 443 for the web, and 53, which the computer's name server answers at. On Linux the command reaches the internet alone. A Mac can't tell one address from another, so there it also reaches the Mac itself and the devices at home at those ports, and every program on that Mac reaches what the command serves there: say so where either matters.

To let a command reach one computer at home, such as a NAS, ask by `approve_command_that_reaches` instead. It takes the same fields and `reaches`, one IPv4 address and a TCP port of it, like `"192.168.1.9:22"`, which the card names. Only an address a private network gives out is taken, such as 192.168.1.9, or 100.64.0.7 where the computers share a private network over the internet. The command reaches that and nothing else at home, and the internet at the ports in `connect` alone, so leave those empty where it needs none. The address has to stay that computer's, since the approval knows no name. Only a computer on Linux can hold a command to one address: a Mac starts none approved so, and a computer whose core is older than this starts it and lets it reach no such place. Ask for every later change of it, its new checksum too, by the same op, since `approve_command` under that name takes the place away.

`commands` lists what was approved on a computer and by whom. `take_back_command` takes one back at any time, and stops it where it runs.

## Limit how much of a computer the network uses

What programs start on a computer may take as much as it is set up to give them until its owner says otherwise, which costs nothing while nobody else needs it. When somebody says that their computer is slow while the network works on it, or wants to keep a part of it for themselves, its owner sets a limit; never set or propose one nobody missed.

A nearly full disk on a computer that builds is no fault by itself. Without a limit on `disk`, builds keep what they made until a new one would lack room, and then the stalest goes. That makes room for the next build and not for the owner's own files, so an owner who wants some of the disk for themselves sets the limit.

1. Read `lent` for the computer. `share` is the limit as it stands, null for each kind without one. `most` is what the computer can be held to and, for a kind without a limit, all that the network can take there: less than the computer has where its system holds the halo itself to less, as a service's `MemoryMax` does. A Mac has a limit on `disk` alone, and where `most` is null its release knows no limits yet and has to be updated first.
2. Put the owner's words into numbers. `cpu` is in hundredths of a CPU, `memory` and `disk` are in bytes. "Leave me a fifth" on a computer whose `most` says `cpu` 2400 is 1920. Leave a kind they did not speak of as `share` has it, since the op sets all three. For `disk`, start from what is to stay free: `most` is the whole disk the builds lie on, so take off that and everything else on it. "Keep 200 GB free" on a disk of 1000 GB with 150 GB of their own files is 650000000000. Don't go by how much builds keep now: that is counted as their files say, and a disk that compresses files, or lets them share what is the same, holds more of them than its size. A limit above that size may never empty anything.
3. Their account alone sends it, so an agent asks for it in approvals:

   ```json
   {"limit_use": {"node": "<key>", "to": {"cpu": 1920, "memory": null, "disk": null}}}
   ```

It holds from the next blocks on, for what runs already too, and nothing starts again for it. Tell them what they will notice: builds there take longer under `cpu`, and one that needs more than `memory` ends saying that memory ran out. Under `disk` builds keep less between runs and start from further back; a run may write past it until it ends. Once a run has ended there, compute's `disks` says what is free: where that is less than they asked for, lower the number by what is missing. With all three null the limit is gone.

## Bring a computer in

Send the person [the page that adds a computer](duck://example-0a1b2c3d/halo/add). Opening it prepares the invite but lets no computer in. Have them press **Make invite** and confirm in Ducktape to get the line to paste in a terminal on the new computer. If their device made the secret, the first computer to use it becomes theirs at once. With a public line, as in a browser, they have to accept the computer too.

Where they can't open the app, you can make the line: identity's guide, `## Add a computer`. A computer that comes by a line of yours, and one that asks from the app that runs on it, waits for its owner's yes: `asking` with their account lists it, their `claim` takes it, and `unlist` turns away one that isn't theirs.

A NAS, such as a Synology or a QNAP, runs no line that outlives its terminal, but keeps what its container app runs. There its owner makes a new project (QNAP says application) in Container Manager, Container Station or whatever app it has, and pastes this, with the line in the place that names it. On the page above **Copy for a NAS** has it whole:

```yaml
services:
  ducktape:
    image: buildpack-deps:trixie-curl@sha256:0ef1f7985094f84de459839374fcab108f9d03dd4b324b68bdc6daf7a7905f4c
    network_mode: host
    restart: unless-stopped
    cap_drop: [ALL]
    security_opt: ["no-new-privileges:true"]
    environment:
      HOME: /ducktape
    volumes:
      - ducktape:/ducktape
    command:
      - sh
      - -c
      - |
        test -x ~/.local/bin/halo && ~/.local/bin/halo join; <the line>
volumes:
  ducktape:
```

The NAS is then a computer like any other: it starts again with the NAS and takes the network's updates by itself. A model with no container app, or with a 32-bit processor, can't be one. What programs keep there lies in the volume `ducktape`, on the NAS's own disks, so it is the place for storage-folder. Once a NAS is taken out of the network, its owner deletes the project, and the volume too where the app lists volumes. To bring it back they put a new text into the same project instead, and what lies in the volume is still there.

Nothing runs on it yet, whichever line it came by. Its page opens as it joins, with a switch for each program and one that lets everyone in the network use the computer, so somebody who sits at it presses what they want there. Else read `does` once it is in, tell the person what the computer lacks for what they wanted it for, and ask for the programs as above.

## Read what a program said on a computer

When a program fails on one computer, its log there may say why. The program writes what it does, such as which provider it asked and what came back. The computer writes why it refused a run. It keeps up to five files of 10 MiB each per program on its own disk.

At that computer, `ducktape logs <program>` reads the lines without sending them anywhere. An agent here reads with `read_log`. **Every line it gets goes on the chain. Everyone on the network can read it and nobody can delete it.** Ask for only what you need.

1. Ask `logs` with the computer's key. `programs` lists the logs it keeps, `readers` who may read them besides the owner. If `answers` is false the computer needs an update. For a program placed there before logs, its owner can press Keep a log on the computer's page or send `place_within` again. The refusal of `read_log` gives the op. Nothing brings back earlier lines.
2. Tell the owner what you are looking for and send the call. For example, to read the newest 100 lines of the AI accounts log:

   ```json
   {"read_log": {"node": "<key>", "program": "ducktape-industries/model", "before": null, "lines": 100}}
   ```

3. The owner and readers need no further permission. For anyone else the call waits. Send no separate request. The owner decides in person even if they agreed ahead to what you ask.

   Where `asks_each_time` is true the computer runs inside its owner's app. Ask for at most 100 lines. The owner opens the notice or presses Review under Logs on the computer's page. `asks` lists these requests, not their lines. The computer sends the preview to the owner's device, not to the network or the caller. The owner can decline at once or read to the end and allow just those lines. If the computer is out of reach, they can try Show again once it is back. If the app cannot show the lines, they can still decline.

   Elsewhere the owner gets one request in Approvals per account. Yes lets that account read **every program's log on this computer** until the owner presses Take back beside its name or sends `change_log_readers` with the account under `remove`.
4. A no refuses the call. A yes lets the computer answer it. `text` holds whole lines, oldest first, at most 64 KiB. Send `older` as `before` for the preceding lines. Null means there are none. Each such call needs its own yes where the owner sees the lines first. If those lines have since been overwritten, the computer refuses rather than send different ones.

The computer normally trusts the node it connects to for permissions and for whose key asks for a preview. A node that only passes the preview on cannot open it. A node the computer trusts could give a false answer and get a preview with its own key. A computer set to require proof waits for proof of a reading and cannot show a preview, since it cannot prove whose key asks. The owner can still use `ducktape logs` there.

## Take it back

- **One program off a computer**: `unplace` its slot, whose id `placements` gives. What it was running there stops, and all its owner let it do there ends with it; the files it made on the computer's disk stay, and it finds them once it is placed there again.
- **Part of what a program may do there**: `take_back` with that part under `takes`, written as `gives` is: a power, a program it acts in as that computer, a folder with all in it, a server. The program runs on without it. What it needs ends its slot, and the op is refused where the computer would go on opening the part all the same, saying what to do instead.
- **One command off a program**: `take_back_command`. It stops where it runs, and the rest that was approved stays.
- **One account off a program**: `change_terms` with it under `remove_callers`.
- **Somebody from what programs logged on a computer**: `change_log_readers` with them under `remove`. A reading of theirs that is under way ends too. What they read before stays on the chain.
- **Everybody off a computer that was open to all**: `open_machine` with false. Each program there answers those it named before.
- **The network's work off a computer**: `open_machine` with false, or `terms` that name whom a slot takes, since work that names no computer goes only to a slot that takes everyone's.
- **A computer that stops lending itself**: `unlist`. It stays a member of the network if it was one.
- **A computer that was sold, broke or is no longer wanted**: `take_out`, from any device its owner signs on. It takes the seat of a validator with it and can't be undone for that key. A validator that would go a moment after others changed is refused with the block to send it again from: leave the computer on until it is out.

## When a computer is in trouble

For whoever is asked for help here, most often an agent. Find the cause and mend it. Ask a person only for what they alone can sign, as a request in approvals, or do with their hands, and then name the computer and the one thing to do there. Never give them a command to type.

1. **Is it on?** The chain does not say; a node does. In a command that workspace runs on any computer of the network, `curl -s $DUCKTAPE_NODE/v1/health` answers JSON about the node that command asks. `halo` lists the other computers linked to that node at this moment, by node key: never the node itself, nor one that reaches the network through another member. `tip.age_ms` is how old the newest block is. `members` says which block each member signed last, and only the keys in valset's `validators` sign: null is right for the rest. A key that `nodes` lists, that `halo` lacks and that is not the node you ask is off, asleep or without a network, or its halo is down; on a network of several members, ask from a second computer before you say so. A node of an older release refuses this read on a network that answers its own accounts and computers alone. `ducktape query` still answers there, so go on with the next question.
2. **Does it run what it should?** `does` answers it. A program with no `stands` was never put there or was switched off. One with an `unrunnable` waits for the program's next code, or for the computer to be started again. One whose need stands under `lacks` waits for what is missing on the computer, and one whose `is_kept_back` is true for its owner to give it what `gives` names and `given` doesn't (`place_within`). `slots_of` with the program lists every computer that runs it: where it lists none, nobody does that program's work, and calls to it wait or are refused.
3. **Does it take this call?** `takes` says whether a slot takes an account's calls. One it doesn't take is let in as `## Put a program to work on a computer` says, by the owner whom `node` names. A call that names no computer lands only on a slot that isn't reserved, which `terms` says.
4. **What does the computer itself say?** Of one program there, `read_log` answers it, and needs no command (`## Read what a program said on a computer`). Of the computer as a whole, a command that workspace runs on it says more. `df -h` says whether its disk is full. Where its owner gave workspace `shell` there, and no other way, since what every program there said is in it, `ducktape logs` prints the newest lines of its halo's own log, the node's too where the halo runs inside one, and `ducktape logs 4000 | grep -E 'WARN|ERROR'` the trouble alone. Whether your commands run there is step 3 asked of workspace's slot on it.
5. **Did an update do it?** programs' `landed` says which program changed last and which code ran before.

A computer that is on and keeps failing is mended where the cause is: the program's code, its settings or its place. What nothing you reach can end is often over once it starts again, and `start_again` has it do so, a computer whose node is stuck too. Its owner sends it, or an account they let in by name to a program with `shell` there, and nobody is asked first. Read its log before, since a start empties it, and know what waits meanwhile: the answers its agents get there and new calls, and everything, where it is the network's only validator (valset's `validators`). Step 1 says that it is back: `build.started_ms` in the answer of the node that was started, or a newer `since_ms` under `halo` in another's. Then tell the owner, where they will see it, that you started it again and why. If the trouble is back after one start, more of them end nothing: the cause is still there to find.

Only its person can start one whose halo is down, whose release is older than that op, or which is off. Its node comes back with the computer, or once the app there is opened. Say afterwards what it was, what you did and whether it can come back.

What happens to the network itself when the computer that keeps it breaks, and what to do before that, is valset's guide, `## Be ready to lose the only computer`.

## Links

- `duck://example-0a1b2c3d/halo/add` opens Computers at Add a computer. The reader gets the line to paste on the new one after pressing Make invite and confirming in Ducktape. Send it to anybody who wants to bring a computer in, rather than explain how.
- `duck://example-0a1b2c3d/halo/this-computer` opens the reader's own computer that the app runs on, with a switch for each program and one that lets everyone in the network use it. Send it for "let my agents use this laptop".
- `duck://example-0a1b2c3d/halo/node/<key hex>` opens one computer or member by its key: what runs there, what it lacks, and to its owner the switches, how much of it the network may use, and Remove. Send it when you name a computer.
- `duck://example-0a1b2c3d/halo/log-ask/<key hex>/<ask>` opens a request for lines for the computer's owner to review. The link contains no lines.
- `duck://example-0a1b2c3d/halo/meet` opens the servers that introduce devices to this network, with the vote that gives the network a link found from anywhere or takes it back. Send it to somebody who wants either.
- `duck://example-0a1b2c3d/halo/here` opens the node the reader's app is connected to.
- `duck://example-0a1b2c3d/halo` opens the list, the reader's own computers first.

# Inside halo

halo fills the `halo` role. What whoever fills it is asked stands in `crates/roles/halo`, and `tests/role.rs` holds this program to it, so another program can take its place. `contract/` has those ops and queries with halo's own beside them: what its screen, the vote and a computer's owner send. It makes the text a NAS's container app takes too (`in_a_container`), for the screen and any other client, and a test holds the guide's copy of it to that. Three answer whole what other programs ask (`src/read.rs`): `slots`, where a program runs and whose calls it takes there, `permits`, what the network lets programs do on computers and what a `place_within` names of one on a computer, and `computers`, whose each is and how it stands.

## What is kept

halo keeps the lanes every halo carries, the nodes that list themselves with their own key, what each node's computer can do and why it can't do the rest, whether its owner opened it to everyone, what its owner lets each program do there, how much of it the owner lets the network use and the most its halo can hold that to, the commit, core and protocol its halo says it runs, each program's grants row, optional grants and placers, the coordinators and those of them the network is found by its link through, the slots with their terms, the folder each program left on a computer it was taken off, the programs each computer keeps a log of, who reads those from elsewhere, and the readings under way. Each list is set whole by the op that names it, or changed by the op named `change_` after it: that one names only what it adds and takes off, laid on the list as it stands (`src/changed.rs`), so two who each change one at once both have theirs. A key that acts as no account sends only the ops that name the node's own key; every other op refuses it (`src/program.rs`).

A program's node code rides the program's own wasm as its `halo_call` entry, and a node runs it from the program's live code in programs, so one programs Set moves chain and node code at one height.

At founding `Genesis` seeds the grants of the programs it founds. From then on only the vote can give a program more, and its code can only give powers back. The one exception is `confined`: code that asks for it may have it where the network let the program have `shell`, which holds it, and each computer's owner still has to give it. If a program stops naming `secrets` in `Program::REQUIRES`, halo takes it off the vote's grants and off every computer owner's permission for that program. Putting the old code back restores neither decision.

On the first upgrade halo checks the existing permissions against the installed code, one program at a time. Where the code declares `halo`, only the powers it names as required or optional survive, on the terms voted. That includes powers given by a separate vote. The vote's list of programs it may address shrinks to the targets it names. A program without a declaration keeps its grants, as older programs may never have made one. Once a version declares `halo`, dropping the declaration altogether gives everything back.

If you make a program, include every power and target it still needs in `Program::REQUIRES` before this upgrade. Include even an optional power you obtained by a separate vote. To get a power back, first put up code that names it. If the program is already placed, each computer owner agrees to the added power with `Place` before the validators vote on `Permit`. If the program has no grants row, the vote comes first: the owner cannot place it until then.

Halo hears changes from the programs role through subscriptions. On a notice and before accepting a placement, a permission change or a command approval, it reads the landings since its last one, even those whose notices never arrived. It checks **each readable version**: a later version can't undo a withdrawal. A rename carries the same decisions forward, not the decisions of a previous user of the new name. Removal ends the slots and their permissions, even if a program by that name is back by the time halo hears.

For the version still running under the name, halo asks the programs role for `ducktape.requires` (`Carries`). Programs keeps that declaration, including its absence, so hearing an ordinary update reads no code. Only a version already replaced (including the one before an omission) or a role without the `sections` feature needs a read of the code itself. An unreadable declaration is not an omission.

**There is a gap until delivery.** A vote can land another version in that gap, and an ordinary reinstall can get ahead of halo if it hears nothing through the whole notice period. Where history is unavailable or contains a change halo cannot read, it also checks the installed code for the names in the notice or op. A version whose code is no longer held proves no withdrawal. Within one catch-up halo compares the readable versions on either side of such a gap. It cannot recover a withdrawal visible only in missing history or unreadable code.

## A node nobody claimed yet

A node lists itself by its own key, naming the account it asks to be owned by, or by an invite made for a computer (identity's `InviteNode`). Where the invite asks nobody, since its owner made it for a computer of their own and alone knew its secret, that one op makes the node theirs: identity uses the invite up there and names the account it gives the node's key, and where identity refuses, the node isn't listed at all. Where the invite asks, the node waits in `asking` and keeps the invite until its owner claims it, which uses it up. Either way halo judges the proof as the node lists itself (identity's `invite_proven`), so nobody is asked about a computer that doesn't hold the invite's secret. A withdrawn invite, or one another computer was claimed by, fails the claim. So one invite brings in one computer, and whoever runs a public one first keeps nobody out.

Nodes no account claimed stand at `WAITING_PLACES` places used again in turn (`src/waiting.rs`), since any key lists itself: one more takes the place of the node that has waited longest, which is then off the list, and its person starts its halo again to have it register anew. A bound that refused would let whoever sends that many registrations from fresh keys keep every new computer out. What such a node leaves is short as well: the name it calls itself has at most `LONGEST_COMPUTER_NAME` bytes, and the proof kept beside it is one signature. A claimed node holds no place, and halo takes what a computer can do, why it can't and what it runs only from a claimed one.

A node another account owns stays that account's until it takes the node off the list, so no computer comes to its new owner with something running on it. A claim gives the node's key an account of its own: halo, acting as itself, sends identity `SetComputer` with `acts`, and identity makes a program account halo manages for a key that never held one. Once the node is off the list halo sends it with `stopped` and the account stops acting, so its key signs nothing more and the node comes back only under a new key. identity's answer never fails a claim made without an invite, a leave or an unlist.

A computer that joins a network which answers its own alone has no account yet, so halo answers anyone `Node { key }`, one node's row, as the kernel's carrier does. That is also why such a computer is served halo's code there and can read how `register_invited` is written.

## Slots

A slot is a program its computer's owner placed there (`src/place.rs`), within its grants row and what the computer can do, with its terms, in the program's folder on that computer (`src/folders.rs`). That one is called what the program is as it first comes there, and stays the same however often the program is renamed, or taken off and placed again: the slot names it while it stands, and a row of `folders-left/` while none does. The row goes as the computer leaves the list and as the vote clears the program's grants row. A slot keeps its id when it is placed again on the same node, and a new slot gets a higher id than every slot before it.

Its terms are two people's to say. `callers`, whom it answers, is its owner's alone: a new slot names the owner and whom they let in with it. `labels` and `reserved` say which work reaches it, and are the vote's or the program's placers': a new slot takes only a call that names its computer, by the label `node=<key hex>`, until one of them has it take the rest. No owner says that by themselves, since work that names no computer would then go to whoever asked for it first, who could read it and answer it with what they like. So an op that would change both is refused (`set_terms`).

On a computer open to everyone (`open-to-everyone/`) each slot's `callers` is null, so whoever hands out work reads the truth from the terms alone and needs no second row. The owner's own list waits in `listed/` meanwhile, is what `change_terms` and `place_within` change, and goes back as the computer is closed (`write` in `src/place.rs`). `does` answers it as `listed`.

A program may give up a slot of its own (`unplace`), as one does that has nothing left to do there: nobody else has to notice.

halo hands out no work, so the program that hands a call to a slot asks halo's `slots` for those `taking` it, with the labels the call names and the account it is sent as, or judges the terms itself (`Terms::takes`). One that does neither answers everyone there, whatever the owner was told. A program that asks another by itself, with no account in the call, is named by the account it has in identity (`of_program`), so an owner lets it in like anybody. One that turns a caller away answers the `place_within` that would let it in, written out for its owner to sign (`letting_in` in `crates/roles/halo`).

A slot whose row names a grant the computer itself no longer offers, as a start without `bwrap` tells, stays under its id but idle: no listing of what runs answers it, only `placed_slot` and `open_slot`, so no work is handed there and the node runs none of its code, until the computer offers the grant again. A node that cannot run a slot's code tells which code and why (`unrunnable`, carrier), and the slot is idle the same way until the program's live code is another one or the node, started again, tells anew what its computer can do. A word about a code that is not live changes nothing, and each word about the live one tells the program, since a Set can make a refused code live again before halo hears of the change.

`open_slot` answers the newest of a program's slots that take a call from anyone naming no label, for a program that keeps something for the whole network in one place. halo notes which slots are open as it writes their terms (`src/open_slots.rs`), so the answer is one read however many slots a program has, and it stays the same slot while that one is idle, for the choice is the network's and not the computer's.

A node asks the carrier for its slots (`Held`), each with its own row and its program's grants row in the bytes they were written in, so it proves a row a later halo grew. An idle slot is among them, and a slot whose program has no row is left out, alone. The carrier's `Slots`, which is not the query of that name, answers the same rows read, for a node built before `Held`. A node that never told what its computer can do can do every grant but `screen` and `input`. No computer hands out those two: the names stand for the programs and rows that hold them.

## What a program may do on a computer

A computer is its owner's. A program does there what its owner gave it and nothing beside: the web from there, keys kept there, commands, a folder, a shell, the servers that listen only inside it, the commands a person approved, what the other programs there did, and what it does in the computer's name, which is writing to the network signed as the computer (`submit`), acting so in other programs (`targets`), putting files of it on the network (`upload`) and connecting to other computers, those outside the network too (`lane`, `abroad`). All of it is one row by computer and program (`given/`, `src/gave.rs`, core's `Given`), which names the slot it was given to and ends with it. `place_within` adds to the row and `take_back` takes from it, and both are the computer's owner's alone. Neither a vote, a new version of the code nor the placement of another program adds to it.

Before the owner's key signs a placement, the app asks them with a card of its own that names the program, each part and who may use it (`warning/`), whichever program's screen or agent wrote the op. A part that this halo or that card has no word for is refused, since nobody can say yes to what they are not shown (`shows_whole`, `read_whole`). An op somebody else had sent as the owner showed them no card, so it is refused, as is one that opens a computer or lets an account in. An owner who has a guard (identity's `AddGuard`) puts a program there, lets it do more, opens the computer or lets an account in by that guard alone, and takes any of it back by every key (`halo_contract::counts`). Whoever agreed ahead to what that somebody asks (identity's `AgreeAhead`) read a card that says it is anything they can do here, and theirs is taken (`in_person_or_agreed`). The founding alone places with no card, on the computer the network is founded on: the programs and powers it may name stand in `crates/founding/procedure/src/procedure/placing.rs`.

What the network itself agrees to, by the validators' vote (`send_work`, `permit`, `change_coordinators`, `open_by_link`), the card of whoever approves says in halo's words (`src/confirming.rs`, the `confirming` trait): the computer and the app by name, never a key. valset puts them under who has to approve, and asks while it answers, so halo can ask nothing of it there: what hangs on the validators' computers, such as whether a public link shows an address, is said with its condition. What an owner signs alone gets no words there, so its card stays as it is.

The two rows the vote sets, what a program needs with the programs it may act in (`grants`) and what it can do without (`optional`), say what the network lets it ask for, and give it nothing. A network that let a program have `shell` let it have `confined`, which is less of the same, so new code that asks for `confined` waits for no vote (`held_in_a_shell` in `src/placements.rs`). A computer opens to a slot what stands in both, the vote's rows and its owner's. What a program needs a slot of it is always handed, so halo refuses every write after which some slot would be handed what its computer's owner never gave it: adding to those rows while the program runs anywhere, and placing it with less than it would have (`said_yes`, `said_yes_wherever_it_runs`). The refusal names each computer and writes out the `place_within` its owner signs. So new code that wants more comes in and goes on without it, and stands still only where it says that it can't do without.

**A computer whose core is from before the rows** (`Runs`'s `reads_given` is false or untold) opens one list for all that is placed on it (`w/`), and with each power all that the power can: files of it to the network and computers outside that with `submit` and `lane`, every folder to read with `process`, every server inside with `loopback`. No owner there can give less. So halo reckons with that much (`halo_role::given::with_all_that_opens`), refuses a `place_within` that names less with the whole op written out, and has the owner of such a computer asked about every program there that may have a power, once one of them gets it. Beside each row halo keeps its powers by name (`may/`, `src/may.rs`) and writes that computer's list anew from every placement there. A halo from before the rows reads the same two, so a network that goes back to one loses nothing. What a program's code asks for no more leaves its row as that code lands (`gave::within`). On such a computer the row keeps what the core opens beside that, `upload` and `abroad`, and loses the two as the first core there that reads the rows tells so, where the code that runs doesn't name them (`surplus::reads_its_rows`): left in the row, they would be the owner's yes to later code that does. Nothing else goes with a new core, so what an owner gave ahead of a vote waits for it.

A computer reads the rows only while the row `given-by-name` names the code of the halo that runs. halo writes it once each slot has its row, and carries it over in the block its next code lands, only where the row named the code that ran until then. Where another halo ran in between, which noted nothing in the rows, the mark goes, and halo notes what each slot runs with once more, a page a run. Until it has, nothing may be placed, given or taken back.

What `gives` in `does` answers is what a program needs and what it can do without, but for a shell, `loopback` and `command`, where the program doesn't need them: those reach what is the person's own beside the program's work, so a person lets a program have one knowing which. Where a computer opens one list for all, another program there may have one of them already and the computer would hand it on, so there `gives` names it too, and the card says so.

An approved command is a row beside the power `command` (`approved/`, `src/commands.rs`), keyed by the node, the program and the name, in the shape core reads (`Approved`). The computer's halo reads it proven at each start, compares the file with it, and stops what runs once the row goes or says something else. The one place at home it reaches, where the person named one, stands under the same key in a row of its own (`approved-places/`, core's `ApprovedPlace`), which the halo reads with the other. `Approved` can't grow by it, since a halo from before reads that shape as it is and would start none of these commands. That one never looks at the second row, so its command starts and doesn't reach the place. Each approval writes both rows, so one that names no place leaves none. So these rows are the whole limit: core has no other source for any part of it, and a halo older than the grant starts none. Both ops write the power and the rows in one act, since a person who approved a command meant the program to start it. The power can also stand alone, and then lets the program start nothing. The block it was approved in stands beside it (`approved-at/`), which `commands` answers as `at`: two approvals may say the same, and a program that asks a person about one has to know it from the next. A row never stands without the power. Each write of what a program may do ends in one function (`keep` in `src/may.rs`), which ends the program's approvals there as `command` goes, so none comes back with a later placement or passes to a computer's new owner, and a rename moves both together. The person is found by following the owner's managers up to an account that is a person's. An agent, the validators' vote and an owner that no person manages are refused, since what the command acts with is a person's own. Taking back is the owner's as well, whoever that is. What would not show on the card as it is, such as a mark that turns the text around or a path with `..`, is refused, because the card is all the person sees.

What the programs on a computer asked of it, how often and how long each wait took, is told whole to one that has `counts` there (core's `halo.counted`), and any other is told its own alone. The grant is younger than what reads those figures. So a computer tells every program all of it until the row `counts-by-name` stands, and a network whose halo is older than its computers loses no figure. halo writes the row once each program whose code names `counts` among what it can do without has it by name (`src/counts.rs`): in its optional row, and in the yes of each slot that stands, since whoever placed it until then placed it with that. A vote that offered the grant before is no such yes, so the walk gives it to those slots too. The row stands for good: where a network goes back to older code and takes this one again, the walk finds it and gives nothing, so what an owner took back stays taken back. halo lands after metrics (`LANDS_AFTER`), whose earlier code names no such grant and would be told its own figures alone from then on.

What a program may do on a computer ends with its slot, whoever ended that, as the computer leaves the list and as it changes hands, so nothing is left behind that would let it do the same later without being asked for. A program's rename takes it along. A computer that changes hands, as the account it asks claims it, comes to its new owner as one that just joined.

## What came before `place_within`

`place` names powers and nothing else. The releases from before `place_within` send it, a founding by one of them too, so it does what it always did: it gives the powers it names and all that comes with them, which is writing to the network as the computer and connecting to others where the program asks for it, acting in each program the vote names, and all that a core from before the rows would open (`brought_along` in `src/gave.rs`). Its card says each of those, so nobody gets more by the older op than its owner reads.

What each slot had stands in its row since the upgrade that brought the rows, which noted it page by page as its owner's yes: no program that ran does less, and what one had without a word of its owner they now see and take back. The powers `upload` and `abroad`, which came with others until then, went on the vote's optional row for each program that had them, and stay there while the code that ran then does (`opens-unnamed/`, `src/surplus.rs`), so that code which can't name them yet goes on. Its next version keeps what it names. A slot gets its row only once they are on the vote's: a network may take the core that reads the rows before the halo that writes them, and that core opens to a program what its row says and no more. So code that lands before every slot is noted narrows the vote's rows and the powers said by name, and begins no row (`gave::within`).

An earlier halo took an owner's yes to each power and the placement in two acts, let an owner lend a computer to the network's vote as a whole, and kept slots that answered an owner's agents without naming one. Those ops and the two queries beside them keep their names and do nothing any more, since a script on any network may still send one: each op is refused saying what is sent instead (`older::refused`), but `for_owners`, which is taken and changes nothing. The rest of `src/older.rs` is for the rows that halo kept. A slot that names nobody of its owner's goes on answering the owner, whom they lent to and every agent that acts for one of them (identity's `ActsAs`), until an upgrade has written each of them into the slot's terms, a slot a run (`src/upgrade.rs`). Then it lets go of what owners lent and where they let the network place. What the network placed stands on, with the terms it had. Both walks have names that no earlier code knew, since the halo before went on making such slots after its own walk had ended, and a walk begins again only where the code before it did not name it.

An earlier upgrade ended each power an owner had said yes to for a program that stood nowhere, and wrote each computer's list from what its slots were placed with. The one before that had written, for each slot that stood, a yes to what it ran with, all but an optional `shell`, which had reached its program on every computer that let some other program have one.

Three fields stand for the same reason, since whoever reads or writes them was given out before. A founding reads the answer of `hosting` whole, so `chain_places` stands in it, always false, and it writes `for_owners` into `Genesis`, which nothing reads. A screen reads `does` whole, so `for_owners` stands there, always true.

## How much of a computer the network uses

The owner's word stands in `SHARES`, a row of the halo role whose key and shape abi names, by node: a kind left out has no limit, and no row is no limit at all. The computer's halo reads it proven beside its placements and holds what every program placed there starts to it, together (core README). No op here judges a run by it, and nothing is refused for a computer that is full. The halo tells the most it can hold that to (`lends`) after each `Describe`, which clears it, so a computer whose halo went back to a release without limits says none; `limit_use` refuses a limit on a kind that `most` doesn't name, since nobody should believe in one that isn't kept. A new owner said nothing yet, so a claim clears the share (`src/share.rs`).

## What a program logged

The lines lie on the computer alone, whose halo writes them (core's `docs/reference.md`, "The log of a placed program"). Kept here are the two rows it goes by, whose keys and shapes abi names and which it reads beside its placements: whose log it keeps (`LOG_KEPT`), and what it is asked for (`LOG_ASKS`). The first comes of `place_within` and `place` and of nothing else, since the card an owner signs them by says that the log is kept. It goes with the slot.

`read_log` defers a call until the computer signs `log_read` or the reading ends refused. `READINGS` holds the call and what it waits for (`src/logs.rs`). Only one waiting for the computer has a row in `LOG_ASKS`. The owner's own call and a reader's start there. The others wait for the owner's signature, never an op sent as the owner by agreement ahead (`waits_for_its_sender`).

For a standalone halo, with or without a node, `AReader` waits for a choice in approvals. The question comes from halo, not the caller. One choice covers all such readings for this computer and account. Yes adds the account to `READERS` and hands the readings to the computer. No ends them. When the computer first reports `Runs::in_app`, halo clears the readers and ends readings made on the strength of that list or waiting to join it. Even before that report reaches the network, a computer running in the app refuses another account's request without `exactly`. On restart both previews and readings wait for the computer to learn whether it keeps that log. A reading already waiting for its own yes still needs it if the computer moves out of the app and the caller becomes a reader.

In the app, `ToSee(owner)` puts the reading in `TO_SEE` by owner and reading number. The computer's `logs` query lists it under `asks`. Where notifications run, halo reports the request itself, with a link to review it and only a decline action. There is no approval elsewhere that could let lines out unseen.

### Show the lines to their owner

The SDK's `log-preview` takes the `LogAsked` from `asks` and a fresh random 32-byte seed per preview. `Preview::show` gives the ask to follow, `opened` starts the answer again on a new stream, `bytes` takes each piece and `finish` opens the complete answer. Only `Seen` has a `proof`. Show all its lines as plain text. Keep the seed, lines and proof out of saved state. The lane belongs to this program alone, never to a view sharing its lanes.

Another client does the same as follows. All structures here use Borsh, fields in the order given, integers little endian. A byte vector or UTF-8 string starts with its byte length as u32. An optional number is byte 0 for none or 1 and a u64.

1. Follow lane `logs` of the program filling the halo role on the requested computer. Encode `LogShow`: a fresh X25519 public key (32 bytes), the program string, optional `before` and `lines` as u32 from the request. Sign the four length-prefixed values network bytes, full lane name (normally `halo/logs`), computer key and encoded ask under `ducktape/lane-follow/v1` with the owner's account key. Send `Followed`, three byte vectors: ask, signing public key and signature. Finish writing.
2. The computer checks the signature. By default it asks its node who owns the signing key and who owns the computer. Only a match gives a preview. In proof mode there is no preview. On a new stream discard any partial answer. Open the complete age v1 file with the one-time private key. Its `LogShown` is byte 0 and an error string or byte 1 and a byte vector encoding `LogLines`: `text` then optional `older`. No complete, authenticated answer or no lines means there is nothing to allow.
3. Read whole LF-terminated lines of UTF-8 in increasing number order: number, UTC time, run or `-`, `halo` or `program`, then the message, separated by spaces. Keep the original bytes even when showing local times. A yes sends `answer_log_ask` with the computer key, reading number and `lets`: one past the last number as `before`, the actual count as `lines` and the 32-byte SHA-256 of `text` alone, including the last LF. A no sends `lets: null`. The caller can withdraw a reading the same way. Neither sends the preview.

For example, suppose reading 12 returned just `25 2026-12-31T09:08:00.109876Z 220 program writing two files` and LF. The owner allows that line with `ask: 12`, `before: 26`, `lines: 1` and `sha256` equal to `81905951dd85e3c01ae6784f88f14a161d7acc8c98983d130a9358a8d65c487f` in hex. Halo writes that count, bound and digest (`exactly`) in `LOG_ASKS`. The computer reads again and sends the text only on a match. Line 26 never comes with it.

`read_log` is refused where no call waits for its answer, which is every one signed by hand. So nobody can be brought to sign one for somebody else, and it needs no card. A reading ends refused in the same op that takes its ground away: the owner's no, the reader taken off the list, the program unplaced or renamed, the computer gone or in other hands. A `log_read` that comes after is refused. One that was on its way by then stands in a block all the same, as every refused op does, so a no is sure to keep the lines on the computer only until its halo has read the ask.

## A program hears that a node does less

No call may wait on a node that is gone or for one that will not take it. A program hears it by implementing the `placed` trait (`crates/traits/placed`), whose one op, `takes_less`, names the node. Each time one of the program's slots is taken away, whichever op took it, goes idle, loses a grant it ran with, or has its terms changed, halo has the scheduler run that op on it in the next block, a run of its own with fuel of its own. The op says which node, not what happened: the program reads the slot, and a node that still holds it has lost none of its calls.

Once a node is off the list, whichever op took it off, halo tells the same to every running program that may run on computers, whether or not the node ran it: a program that keeps a row of a computer (a login sealed to it, its build offer, what an agent reaches there) clears it when `computers` answers none for the key, and nobody lists for halo which programs those are. One that implements no such trait has nothing to clear, and its refusal holds up nothing.

A program built before the trait names an op of its own by its tag (`hears`), whose fields are the node's key and a limit, a `u64`, and halo runs that one on it as well. The name stays with the program's id whatever code comes under it, so halo tells by the trait whoever named an op too, and a program that hears both finds nothing left to do the second time.

## Lanes

A lane is a name with its wire id, the class its streams are served at most, whether it is served and whether the founding pinned it. A program that answers on one opens it itself as it starts (`halo_role::open_lane`), so no founding or person lists it. A network that ran the program before its code needed the lane never runs that start again, so the placed code that serves the lane asks as it loads whether halo lists it, and sends the program's own op that opens it where halo does not (`halo_role::placed_opens`). No vote pauses or closes a pinned lane, and an id is never handed out twice: a lane opened once 0 to 254 are given has 255, which every such lane shares, and a stream to it names it.

## A program that is renamed

A program's rename moves halo's rows for it to its new id: its grants row, optional grants and placers in the rename's block, and its slots a page a block from there (`follow`, which halo books itself), since each node reads its own slot's row. Each slot keeps the folder it ran in (its old name, where it named none), so its node relaunches it over the same local state, and the folder it left on a computer it is off goes along, for when it is placed there again. That its log is kept moves with the slot, but not the log: the computer lets go of what lies under the old name and begins one under the new. Until the last page the new id answers for every slot, moved or not, and the grants row stays readable at the old id for the nodes whose slot has not moved. halo refuses the rename while it already keeps rows for the new id.

## A computer that leaves the network

A computer that joined is a row here with its slots, its key's account in identity, and, where it keeps the chain, a member in valset. `take_out` takes back all of it as one op. halo owns the act because this list knows every computer and its owner, while most of them are no member. The member's seat goes in the same frame: halo sends the validators role `TakenOut`, which that program takes from the halo role alone and treats as the key's own `Leave`. A refusal there refuses the whole op, and the computer keeps all it had. The rest goes as `unlist` does, and past a page of slots halo books its own next page, so one frame is the whole act. The owner is whom this list names for the row (`Node::owner`), so a member with no row here has none, and one whose two keys have not named each other has one at the halo's key alone: its seat then goes by its own key or the vote.

A computer that keeps the chain runs a halo beside its node, and each has a key of its own, so the network knows that computer twice, as valset's member and as a row here. Only the two keys can tell that they are one computer. Each says so of the other (`beside`), and once both have, `take_out` of either takes out both, by either key. No key can bind another that did not name it. A key's last word stands, which is how a halo that got a new key takes its old one's place, and the pair ends when either is taken off the list or out of the network.

Who may read the logs of a computer is forgotten with its row, as it changes hands, since a new owner let nobody read yet, and as its halo says that it runs in its person's app, where each reading is asked for: back on its own it asks for each reader anew.

A key its person put on an account of theirs stays on that account, since who acts as a person is identity's to say.

## A computer that starts again

The node's halo follows the row `start_again` writes, the height it was asked at, at every computer it is linked to (core `crates/halo-node/src/placed/again.rs`), so one whose own node is stuck hears it too: what its own node says it takes at once, what another says once the next epoch closes and proves it. A height later than the one it found as it started ends it, and its process starts anew the file it was started with. Two asks in one block are one start. It is refused where the halo's own word of what it runs (`running`) does not say that it hears this.

## Coordinators

A coordinator introduces the network's nodes to each other and carries no traffic. The list has a sequence that goes up by one at each change. A founding may hand over the list and sequence its founder's node held, after its `Genesis`, and the sequence goes on from there.

To list a coordinator and to be found by the network's link through it are two choices (`src/coordinators.rs`), since one chosen keeps the network's name and the keys of its computers for whoever has the link, and one only listed keeps nothing. Both are the vote's. The second stands in a row of its own (`OPENS_BY_LINK` in `src/tables.rs`), which each node of the network reads as it is stored; with no such row nobody is told of the network. How many days one keeps a network none of whose computers connects is core's number (`abi::role::halo::REMEMBERED_DAYS`), which the coordinator goes by and the op says to whoever votes.
