# compute

compute builds and tests on the network's own computers. A run is one command with its inputs: a computer that has room takes it, places the inputs in an empty folder, runs the command there with nothing of the computer's in reach, and keeps the log and whatever the command leaves behind in files, where everybody can read it. Nothing stays alive from one run to the next. Runs wait in a line when the computers are full and start by themselves, and whoever asked hears the end.

A network starts with no computer that takes runs. Until somebody lends one, a run waits, and its first note says so.

## Ask for a run

An agent asks through a tool file, a file in its own `tools` folder that turns a run into a call of its own (harness's guide, `## Tool files`). Say Ada wants to know whether the tests of her repository `shop` pass at a commit. This whole file does it for any commit:

```toml
name = "shop_tests"
description = "Run shop's tests at one commit. It answers at once; I hear when they end, with the outcome and the log's last lines."

[input]
commit = { type = "string", description = "the full commit id" }

[[step]]
compute = {}

[step.body]
command = ["sh", "-c", "make deps && make test"]
workdir = "shop"
inputs = [{ path = "shop", forge = { repo = "shop", commit = "$commit" } }]
cache = { line = "shop", writes = true }
turn = "ahead"
keep = { to = "/home/ada-helper/runs/shop" }
```

Name a folder in `keep.to` that nobody guards, your home's for one, or one whose write list lets compute in: compute writes there itself, whoever asked, so where a list leaves it out the command runs and nothing is kept. The end says `passed` or `failed` with the command's exit code, `errored` where the run itself could not be done and so says nothing of the code, or `cancelled`. The log is then at `<keep.to>/log`, and each file the command wrote to `$OUT` is under `<keep.to>/out`.

Where a file isn't worth it, or you keep none, as a product that works here from outside, `network_call` asks for one run: compute's op `run`, with the same words as its `body` and an empty `deliver`. The answer comes once the run is over, and is how it ended.

What makes runs worth asking for:

- **Join steps with `&&`, and leave pipes out.** A shell answers with its last command's exit alone, so `make test | tail -40` passes on a red test. The end carries the log's last lines anyway.
- **Read why it failed before you ask again.** The log is in files, and the same run on the same commit fails the same way. Only `errored` is worth another try as it stands, once its line says that the reason has passed.
- **Give each thing you build a `cache` line of its own.** A build that finds its last one there builds only what changed. Two trees built in one line push each other out.
- **Say who waits.** `turn` is `"ahead"` where somebody does, and `"last"` for what nobody does: a `last` run goes only while no other wants the place, so it may wait for hours and holds up nobody.
- **Don't ask how it stands.** Its notes and its end come to you by themselves. Tell whoever waits that it runs, and end your turn.

A run that should happen on every push or before every merge isn't yours to remember: forge-ci asks compute for it by itself, from a workflow file in the repository. And what is no build or test, a script over your own files or a look at a computer, is workspace's, which takes no build's place.

## What a run may say

The words of a run's `body`. compute refuses one it doesn't know, by its name, so no run starts as less than you asked for.

| word | what it says |
|---|---|
| `command` | the command and its arguments, as they are. A shell only where you need one |
| `toolchain` | a name some computer offers (`offers` lists them), put first on `PATH`. Without it the run has the tools in the computer's own system folders |
| `inputs` | what lies in the folder as it starts, each at its own `path`: `forge: {repo, commit}`, a checkout, with `depth` for a shallow one, or `target: {branch, commit}` to bring a branch to compare with; `files: {path}`, a file or a whole folder as files holds it when you ask; `blob`, by its id. A file from files isn't executable, so name what runs it: `["sh", "check.sh"]` |
| `workdir` | the folder among the inputs where the command starts |
| `env` | variables by name. `WORK`, `OUT` and `CACHE` are set for you |
| `cache` | `{line, writes}`: the folder at `$CACHE` that outlives the run, by a name of yours. `writes` false only reads it |
| `turn` | `first`, `ahead`, nothing, `last`: when it goes among the runs you have waiting. A computer may keep places for `first` alone |
| `label` | what people read it as while it runs |
| `reads` | which programs of a network that only members read the command may read: `{these = ["ducktape-industries/release"]}`, `"everything"` or `"nothing"`. Without it, what everybody's runs may (below) |
| `keep` | `to`, the folder; `outputs = "blobs"`, or a `kind`, puts each output as a blob in place of a file, as a program's wasm is wanted |

It can't ask for cores or memory: it has what its computer lets this network use, shared with whatever else runs there, and `ended_runs` says what the last ones took. It reaches the internet only at the ports its computer offers, and has nobody at a keyboard. Where it must run on one computer, the step names a label its owner or the vote gave it: `compute = { labels = ["host=build-1"] }`, or `["node=<key>"]` for one that its owner lends to some accounts.

## Say what runs may read of the network

A command runs other people's code, such as a build's libraries, and can send on whatever it reads. So on a network that only its members read, a run answers to the network for what its command reads. A network begins with its repositories alone, since a build fetches the git dependencies it names, and one that ran compute before this could be said goes on with everything. `may_read` answers what holds now.

Whoever holds compute's name changes it with `allow_reads`, or the validators' vote where nobody does. Without an account it holds for everybody's runs. With one it is what that account's runs may read as well, and each of those says so itself in `reads`. A check says it in its workflow file, under the job's `with`, which forge-ci passes on only where a protected branch holds that file: nobody gets more by writing it on a branch. Say your release job reads which versions are out:

```json
{"allow_reads": {"account": 41, "reads": {"these": ["ducktape-industries/release"]}}}
```

Before you narrow a network, read the logs of the runs that matter: a run's log ends with the programs its command read. Then give the few accounts that need more what they need, and only then say `{"allow_reads": {"account": null, "reads": {"these": ["ducktape-industries/forge"]}}}`. A run that waits is held to what holds as it starts. A computer whose core is older than this can't hold a command to less than everything, and a run there says so in its notes.

## Attach a computer

A computer takes runs once compute is put to work on it. An agent does that with ops alone, asking the owner and the validators for what they alone sign. Nobody types anything on a computer that is in the network already.

1. **Pick one that can.** halo's `does` for its key shows this program: nothing under `lacks` means that it confines runs. That takes a Mac, or Linux with systemd and bubblewrap installed: from 6.12 on as it is, and from 6.7 on with pasta (the package passt) there too, which gives each run a network of its own. A Mac's `git` and `cc` are of its developer tools (`xcode-select -p` names their folder), which every run there reads. The table below says what mends each reason. A computer that isn't here yet comes in as halo's `## Bring a computer in` says. One that sleeps or travels makes a poor choice, since what it has taken waits with it.
2. **Put compute there.** halo's `## Put a program to work on a computer`, with what halo's `does` answers under `gives`: `process` there lets it run confined commands. Each folder the next step's `offer` names, a toolchain's or one under `read`, stands under `folders` of the same `place_within`, with `writable` false. Where `read` names the system's own folders beside another, those stand there too. Whoever its owner names in `callers` then has runs there by naming the computer's label, `node=<key>`: an agent of theirs, a colleague, or the account of a program that asks by itself, as forge-ci does for a repository's checks. For everybody's runs the owner says `"everyone"`, and the validators' vote sends the computer the runs that name none, as that part of halo's guide shows. On a network with one computer that is two ops in one request to its owner. halo's `does` answers the slot's id, and compute's `terms` its labels, by which the owner's own runs go on naming it.
3. **Offer it what the work needs.** With nothing said, a run finds the tools of the computer's own system folders and reaches only its own node. More is the owner's `offer`, whole, of folders compute was given there and no others: `toolchains`, each a name and the folder it lies in; `read`, the folders a run may read, empty for the system's own and named with them where you add others; `connect`, the TCP ports it may reach on any host: a build that downloads needs 443, and 53 to look names up.

   ```json
   {"offer": {"node": "<key>", "offer": {"read": [], "toolchains": [["node-26", "/opt/node-26"]], "connect": [443, 53]}}}
   ```

   A computer takes 8 runs at once until its owner says another number with `at_once`. Two is kinder on a laptop somebody works at. Where others wait behind some runs, as every change of a merge line waits behind its tests, the owner keeps places for those with `keep_for_first`: of `at_once` 6 with 2 kept, other runs get four, and one whose `turn` is `first` finds a place as it is asked for. Runs take what CPUs, memory and disk the computer has, unless its owner limits what this network may use of it, all its programs together (halo's `## Limit how much of a computer the network uses`): nothing has to be said for a computer to take runs.
4. **Try it** with a run of a second: the tool above with `command = ["uname", "-a"]`, no `inputs` and `turn = "ahead"`. It passed, and its log names the computer's system. For checks, push a workflow file as forge-ci's guide shows and read the check.

| The computer or a run's end says | What mends it |
|---|---|
| `bubblewrap is not installed: …` or `bwrap is not on this computer's PATH` | its person installs bubblewrap; then start the computer again with halo's `start_again`, since it looks once, as it starts |
| `pasta is not installed: …` | its person installs the package passt, or a Linux from 6.12 on; then `start_again` |
| `… AppArmor here lets a program make namespaces only under a profile that allows it userns, so give … one` | its person gives the program it names a profile, as below; then `start_again` |
| `pasta gives a run no network of its own: …`, with no word of AppArmor | its person installs a newer passt, or a Linux from 6.12 on; then `start_again` |
| nothing: a run that downloads stands still, and `uses` shows its `cpus` at 0 each time you ask | on Linux, a pasta from before 23 November 2026 can lose a large download for good where the last number in `/proc/sys/net/ipv4/tcp_rmem` is over 16777216, as on recent kernels: its person installs a newer passt, which the next run there uses; `cancel` the run that stands and ask for it again |
| `this kernel's Landlock is ABI …, below ABI 4 (Linux 6.7), …` or `this kernel offers no Landlock …` | a Linux from 6.7 on |
| of builds: `this kernel's Landlock is ABI …, below ABI 6 (Linux 6.12), …` | its core is from before builds ran on such a Linux: bring the core up to date. Said of commands kept to a folder alone, it holds no build up |
| `bwrap gives a run no /proc of its own: …`, with no word of AppArmor | the computer is a container that masks `/proc`: its person unmasks it, or picks another |
| `start it where systemd's user manager runs, or as its service with Delegate=yes and DelegateSubgroup=halo` | its person starts ducktape from the app or their own desktop session, not from a bare login |
| `confined runs need Linux or macOS, …` | another computer |
| `memory ran out on this computer and a part of the run was ended` | it says nothing of the code, so the run ends `errored`: the run takes less, or fewer run beside it (`at_once`), or its owner lets the network use more, where there is a limit |
| on a Mac, `git` or `cc` finds no developer tools | its person says `xcode-select --install` there; then start the computer again with halo's `start_again` |
| on a Mac, `…/usr/bin/git: Operation not permitted`, or `Library not loaded: …` and `git: error: unable to locate xcodebuild` | its core is from before runs read the developer tools, a full Xcode's last: bring the core up to date, or offer in `read` the folder `xcode-select -p` answers there, and where that lies in an app the whole app, like `/Applications/Xcode.app` |
| `the chunks were refused: … this frame holds none` | the computer has no account to keep the log with: halo's `writes` says why |

Ubuntu 24.04 lets a program make namespaces only under an AppArmor profile that allows it `userns`, and brings none for `bwrap` or `pasta`. Where the computer names one of them and no file in `/etc/apparmor.d` there names that program's path, its person writes the profile there as a file of its own and loads it with `apparmor_parser -r`. AppArmor reads that folder at every start, so it stands after a restart too. A path that a file there names already has its profile, as later Ubuntu releases bring one for `bwrap`: it may hold the program tighter than these do, and loading another of its name takes its place, so whether to change it is the owner's to say. The path in the profile's first line is the one the computer names. For `/usr/bin/bwrap`:

```
abi <abi/4.0>,
include <tunables/global>
profile bwrap /usr/bin/bwrap flags=(unconfined) {
  userns,
}
```

and for `/usr/bin/pasta`, which goes on as `pasta.avx2` beside it where the processor has AVX2:

```
abi <abi/4.0>,
include <tunables/global>
profile pasta /usr/bin/pasta{,.avx2} flags=(unconfined) {
  userns,
}
```

## Empty a computer before it stops

`at_once` with 0 hands it nothing more, and what it runs goes on to its end, which `glances` with its key shows. Then it can restart with nobody's work lost, and `at_once` with null fills it again. Don't withdraw its offer for this: runs that only it takes would be told that nobody takes them.

## See what runs and what waits

`glances` with a computer's key lists what it runs, and without one what waits, each with who asked and since when. A run that waits while computers stand idle wants something none of them has, as its first note says, or the places left there are kept for runs whose turn is `first` (`kept_for_first`). `cancel` ends one of yours by the number its first note gave.

`"longest_waits"` answers for each turn (`first`, `ahead`, `usual`, `last`) which run has waited longest for a place and when that wait began (`since`, in Unix milliseconds). Look up its `id` with `run`. The wait ends as soon as a computer takes the run. If the computer gives it back, the same run number starts a new wait. A run already in line when compute began keeping times has no time to read and is left out. A network that goes back to code that keeps no times and then takes this code again drops the times kept before, since a run that left the line meanwhile would seem to wait still: the runs then in line are left out until they join again. With no measured wait in a turn, `id` is null and `since` is the time of the reading, so the wait measures zero.

A task that waits for a run waits on the run's own address, `duck://example-0a1b2c3d/@ducktape-industries/compute/run/<n>`, and wakes as the run ends.

## See what a computer and its runs use

`uses` answers for each computer what this network uses of it, and for each run that goes on there what it takes: CPUs on average over the last minute or two, memory, and on the disk what build caches keep. It is never the whole computer, which its owner may be using for other things. `ended_runs` answers the last 20 runs that ended on one computer, each with the CPU time and the most memory it took, how long it was there, how many runs it shared the computer with and whether memory ran out. Read it before you say that a build is slow for want of something: one that took one CPU of twenty waits for itself, and one that shared them with seven others waits for those.

How much of the computer its owner lets this network use is halo's to answer (`lent`), and there is none until somebody sets it. What a computer doesn't measure is null, never nothing: a Mac counts little besides a finished run's CPU time, and a computer whose core is from before halos counted this says how much of its disk is free alone (`disks`).

A network that keeps figures over time can follow how many runs wait (`runs-waiting`) and the longest current wait in each turn (`longest-wait`, from `longest_waits`). To hear when even the runs that others wait behind cannot get a place, set a trigger on `longest-wait` for `first` alone. The figure measures microseconds.

For each computer, compute names five figures (`figures.rs`, the `figures` trait): the CPU time used, the memory and disk used, how much a build could still write there (`build-disk-room`) and how much of the disk is free (`build-disk-free`). A computer with build caches is never short of the last while the one before it still has room, since old build files give way. Each of these five names a computer by the key it goes by in every figure (`ComputerUse::computer`, halo's contract `computer`): its node's where it keeps a copy of the chain, else its halo's. `build-disk-free` alone keeps to the halo's key, under which it was kept and watched before the others came.

## Links

- `duck://example-0a1b2c3d/@ducktape-industries/compute` opens Compute: the computers that take runs, what each offers and runs, and what waits. Send it when somebody asks what the machines are doing. On a network where nobody lends one it says how to add one. A run's own address opens the same page, not the run.
- What a run left is a folder in files: send that folder's link, which outlives the run.

# Inside compute

## Which computer a run goes to

compute hands a run at once to the node whose compute slot's terms take its want, whose offer holds the toolchain it names and which holds fewer runs than its slot runs at once, the one with the most places free: a small machine fills last, which leaves its places for the runs no other takes. A run handed so books no `unclaimed` expiry, which only a run left waiting needs. With no such node the run waits in one queue, indexed by its kind (account, labels, toolchain), until a place frees: when a node's run ends, its node gives it back or the node's offer, limit or terms move (`fill`), compute hands that node queued runs it takes.

Each place goes to the account that holds the fewest of that node's places, the one waiting longest when several hold as few, so one account's many runs hold up no other's. Within an account it goes by turn, and of one turn to the oldest. A run counts only the places its account's runs of its own turn and of those before it hold, so what an account asks for later turns holds up none of what is waited on. A run whose turn is `last` goes only while no other waits for the place, whoever's it is, and how long it has waited puts no other run of its account earlier.

The last places of a node may be kept for runs whose turn is `first` (`keep_for_first`): any other run is handed to it only while more than those are free, so `first` runs that go on there leave the others fewer places and never more. Without that a merge line loses its place between any two rounds. A place is given away in the block its run ends in, and the next round is asked for some blocks later, once forge has landed the change and made the next squash. Whoever waits in between takes the place for as long as it runs, one whose turn is `last` too, since nobody else waits then. A kept place stands empty for that while. A run says its turn itself, and compute takes its word: whoever the node's slot lets have runs there may take a kept place. Its owner chose who those are (`callers` in the slot's terms), so nobody checks the word.

The node starts every run it is handed at once and the machine's OS shares its cores among them. A stopped node holds at most its slot's runs and is handed nothing more; `lost` hands its runs again once it holds compute's placement no more. A run ends once, on the chain, and that end is what its asker hears: `cancel` ends it there and then, without waiting for a node that may answer no more, and leaves a row that asks the node to stop the run. The node follows those rows, also the ones written while it was away, stops the run, keeps nothing more of it and takes the row away with `stopped`; `lost` takes away a gone node's.

`Terms` answers what halo rules for a node's slot. A computer that had no offer while every run needed one waits for an offer or a new placement, once a network's compute is upgraded.

## What is used

The computer's halo counts and compute keeps what it says. compute's placed code asks its halo (`process`, `Used`) and sends the answer as `Uses`: as runs are handed to a computer that ran none, as each run there is over, and while any goes on, 60 blocks after the last word (`TOLD_EVERY`). Nothing but compute's own row carries that on. The placed code follows the row of its computer; at each write that lists a run it waits for the block 60 later and speaks if nobody has since. A row that lists no run ends it, so a computer that runs nothing sends nothing, and what `uses` answers of one stands as it was when its last run ended.

`Uses` lists the runs the halo holds, one that has ended too until its end is taken in. Compute puts each beside the runs it has handed to the computer (`used.rs`): one that goes on stands in the computer's row, with an average that begins as it was handed over or 60 blocks ago, whichever is later; one that is over is told of in `ended_runs`, where its end already stands. A halo counts CPU time from nothing again as it starts, so compute adds up what came between two words and its total only grows. Words are counted side by side, as two runs end together, and land in either order. So each names the last word its computer had read before it counted (`after`): a count lower than the last is of a halo that began again only where it names that last one, and any other was counted earlier, so nothing that was measured moves by it. What other programs used while no run went on isn't added: no word was said over that time, and it would stand as the next run's.

## How what a run left goes in

The halo puts the bytes of a run's log and out as blobs, and compute's placed code then names the path of each. files looks up every path and every blob in the commit that names them, so one commit of hundreds of small files would hold up everybody's block. The placed code therefore sends them in parts of about a hundred small files (`in_parts`), as `KeptPart`, each once the one before it is in. The last goes with how the run ended, in `KeptFiles`; a run that left no more than one part sends only that. The run is open until then, so its end, the `snapshot` it names (the last part's, which holds the whole folder) and the end of the halo's own hold on the blobs (`Taken`) all come after everything is in.

Meanwhile a row of the run (`parts_in/`, `parts.rs`) names the last snapshot it wrote and any refusal by files:

- Before writing another part, compute asks files when the folder last changed (`Changed`). A change in that folder by someone else would leave compute unable to say that its last snapshot holds all the parts. It stops writing then, just as when files refuses a part. Either way no later one goes in, and the run ends saying why. A change elsewhere does not stop it.
- A run cancelled between two parts ends there. What is in stays, since a path keeps only what was put there last and taking it out would not bring back what it held before, and the announced end of the run says so.
- Code of compute that loads anew finds the run its halo still holds and sends every part again, over the same paths.
- Where the computer loses a run or gives it back, the note that it is queued again says if the attempt wrote any files. Those files stay too. A run that is handed out again sends what its new attempt leaves, writing over any paths it names again. A part names the block its attempt was handed out at, so a late one of the attempt before is refused.

## What confines a run

On Linux the halo's cgroup v2 is delegated to it, by the service the line that brought it in installs, or, for a node or halo started from the app, a shell or `ducktape start`, by the user's systemd as it starts, with `bwrap` on its `PATH`. `bwrap` shows each run its own processes alone, and where `pasta` is on the `PATH` too, that gives it a network of its own. From Linux 6.12 on the kernel's Landlock also keeps a run from signalling a process outside it and from reaching an abstract socket there. Before that only `bwrap` and `pasta` do, so there a halo without `pasta` takes no run. On macOS Seatbelt confines each run, and tools must use the run's writable folders, not the host account's shared temporary files or caches. All runs are the operating system account the halo runs as: a build that needs administrative rights or another account runs elsewhere. The halo reads once, as it starts, whether it can.

On a network that only its members read, each step of a run finds an address of its own in `DUCKTAPE_NODE`, which answers blobs, where the network stands and the programs the step may read, and ends with the step. A step that fetches a forge input reads the program that keeps the repositories, the requester's command what its run may (`may_read.rs`), and compute's own steps find no address. compute judges a run as it is asked, so that its asker hears a refusal at once, and again as it starts, when the placed code asks compute (`run_reads`): what was allowed may have changed while it waited. A program in `reads` is looked up by its name, so one that was renamed since is meant still.

A run fetches its forge inputs inside its confinement with the `git`, and gives their files their times with the `awk`, `find` and `xargs`, of the folders it reads. `git-remote-duck` needs no install: each of compute's steps runs the halo's own under that name. A run's log and out reach files as blobs the halo signs with its own key, and files takes them only from a key that acts as an account.

## A run's body

A run's body is JSON, and the `runner` trait holds the type of a job, `Job` (`crates/traits/runner`): a program writes it with `written` and asks for the run by that trait, never naming compute, and compute reads it with `read` as it takes the run. Beside the job's words a body may say `reads`, which is compute's own and no word of the trait: compute's contract reads the two as one `Body` (`contract/src/reads.rs`). What it has a computer do is a `Workload` (`workload.rs`), read there and then too: a body no computer could start, such as one with a forge input whose commit is a branch's name, is refused to whoever asks and handed to no computer. Which names a repository may have is forge's to say, and compute's chain side asks no forge, so the placed code refuses a name that is none. It turns the same reading into the steps its halo runs (`process` `StepsThatRead`), so the halo knows nothing of it. The body grows by an optional field, in a Set of compute that ships before any caller writes it.

- No path reaches above `work`, and no input lies in or above another, so none is written through another's files or into a repository's `.git`. compute holds the blobs its inputs name from when it takes the run, queued or at a node, until the run ends, so whoever put them may end their upload meanwhile. A blob the network does not hold as the run is asked is held by nothing.
- A `files` input is read as the run is asked, at its `snapshot` or else as files stands: a file becomes the chunks that hold it, a folder one input for each file under it. However long the run waits, it is placed what files held then. A path or a snapshot files does not hold, and a link, are refused there and then.
- A forge input is a repository whose `origin` is the forge repository, checked out at `commit` by a step of its own before the command. With `depth` it holds that commit and the commits under it to that depth; without it, the commit's whole history. Both come through a git line the node keeps for every run, which only these steps see: forge sends the line what it lacks, and the checkout gets its own copy from there, so no command reads or writes the line. A checkout begins with nothing, so a depth asked of forge brings it the whole snapshot: only one of a repository the line has never held is. On a disk whose copies share their blocks (`cp --reflink=always`, as on btrfs and XFS), that copy is all the line's objects. The checkout names its commit before it asks the line for the depth, so git sends nothing it holds and only says where the history ends: to pack the snapshot out of the line and index it again took 8 to 41 s on a busy computer, and this 2 to 11 s. Such a checkout may hold objects its commits do not reach. On another disk a depth is packed out of the line. A `target` is fetched the same way and `refs/remotes/origin/<branch>` names it. `refs/placed/commit` names the input's own commit: git tells a server only what a ref reaches, so a command's own `git fetch` there brings what the checkout lacks and not the whole repository again. A commit is a full lowercase hex id, a repo a name forge takes, a branch a name git takes that does not begin with `-`, so no text of a body reaches git as an option. If a fetch fails, the run ends `errored` with git's words in its log. There is one exception: a restart can cut off git's connection to the node. When compute loads and finds a run its halo still holds from before the load, a failed fetch puts that run back in the queue under the same number. The fetch step creates an empty `source` in the run tree's `unfetched` folder and removes it before the command starts. Compute recognises a failed fetch by that file alone beside the log, with no outputs. Commands must leave that folder alone. If the new attempt cannot fetch the commit either and there was no further reload, it ends `errored`. forge alone holds commits, so a run that makes one another run needs pushes it to forge.
- A run that names no `cache` has the requester's own line, written. The line keeps the time each file of the last kept run's forge inputs came with, in its `times` folder, and a file whose content is the same gets that time back before the command, so a build tool that goes by file times, as cargo and make do, builds again only what changed. A file the last command touched, and every file of a folder that gained or lost a name since, is as new as its checkout. Every run that writes a line passes this step, one with no forge input too, so the times are never of another checkout than the builds beside them. A compute that lacks the step breaks that, so the code Set after such a rollback keeps its times in a folder of another name. A toolchain's own variables may point a build tool into the line, as cargo's `CARGO_TARGET_DIR`: a run that builds two trees gives each a folder of its own under `$CACHE`, or one is linked with what the other built.
- The git dependencies a build fetches, which cargo keeps in the build line where the toolchain's `CARGO_HOME` points into it, are kept in a line of their own as well, one for each requester and the forge repositories its inputs name. cargo fetches a dependency's every branch with its whole history to find the one commit a build names, and nothing where it holds that commit, so a build line that is new, was emptied to make room or fetched earlier gets what is kept there before the command. Every run that passed adds what is not kept yet, one that only reads its build line too: a computer that is handed no other kind would else fetch all of it in each run. A command may have written anything into the folder this comes from, and settings into its home. So git fetches it from there without the home's settings, runs nothing the folder's own settings name, and names each object by what it holds. It fetches into a copy of what is kept, which takes its place once each commit in it, held by a ref or not, has everything it reaches: where a command wrote other code over a dependency's, or there is no room for the copy, what was kept stays. The refs that hold the objects stand under `refs/kept`, where cargo writes none, so neither a branch that is gone nor a ref a command made is in the way of what cargo fetches later. `env` reaches neither step: they find the `CARGO_HOME` of the toolchain. No command sees that line, and a run with no forge input has none. A compute before this one kept the run's folder as it was, in the line `sources`; this one's is `fetched sources`, so neither finds what the other kept.
- `"ahead": true` is the earlier word for the turn `ahead`, and a body says one of the two.
- `keep.outputs` `blobs`, or a `keep.kind`, puts each file of `out` as a blob of that kind (`output` unless named), which compute holds under the keep folder as a file there would stand: the output of the same name of a later run keeping to that folder takes its place, and it goes once the folder does, by a removal of it or of one above it, or by a move elsewhere. files tells no one below a folder that it went, so compute looks as runs end, at the next two folders each time, and one of a few hundred is let go of within as many runs. A program that goes on naming an output after that holds it on a line of its own, as programs does from the block a change naming it is scheduled in. The outputs of a CI program's check are that program's to hold.

## What a run tells

A run tells its caller events (`Told` in the contract crate), each a word and one JSON value on the `event:` and `data:` lines of a text/event-stream answer:

- `alive` `{run, log?: {bytes, line}}`: a beat of a run handed out before compute stopped asking its nodes for them. Nothing sends one now.
- `note` `{line, accepted?: {run}, requeued?: {run, node, why}}`: a line for a person, and with `accepted` the id to cancel the run by, or with `requeued` why it starts again. Each line names the run by its number and its body's `label`, or else its keep folder, so two that go at once are told apart. Where no computer offered takes the run as things stand, the accepted line says so and what the run wants. One that is only full is no such case.
- `ended` `{run, outcome, exit_code, line, tail, kept, outputs, node}`, the last one: `kept` `{path, snapshot}` says where its log and out are, or is null when none or only part were kept, `outputs` lists `{path, blob, size}` when they were kept as blobs, and `node` is the key of the node that had it, or null where none did. A run that passed and whose folder files did not take ends `errored` where that loses its out, since it was asked for what it leaves there: out files, and blobs too, which compute holds only while the folder stands. One that lost only its log keeps its outcome, and its line says that the log is gone. Where some of many files are in and files refuses the rest, the line says that they were kept only in part.
- `refused` `{run, error}`, the last one of a run that never started.

A reader passes over a word or a field it does not know, and takes an outcome it does not know as `errored`, so compute may add either in a Set of its own.

Every run is asked of its halo as one `StepsThatRead` ask, or as `Steps` where the halo's `process.takes` does not name that; a halo that names neither refuses it, and the run ends refused with the halo's words.

## Announced

compute announces each run at the subscriptions role, at the run's own address, in the words of what was asked for (`crates/app/subscriptions/README.md`):

| Kind | When | Settles | Asks |
|---|---|---|---|
| `asked` | the run is taken; one refused at once never is | no | no |
| `started` | a computer is handed it, again each time it goes to another | no | no |
| `ended` | it passed or failed | yes, closed | where it failed |
| `errored` | it could not run or be kept: refused by its node, cut, expired, its folder refused | yes, closed | yes |
| `withdrawn` | it was cancelled | yes, closed | no |

A run asked with a low turn may wait for hours for a place by its asker's own wish, so what a computer keeps anyone waiting for is the time from `started`. Exactly one of the last three comes, as the run closes, by the account that asked for it, with `{ run, outcome }` as an `ended` line of the stream as its event. The first two name no account: Now shows what an account did last, and a run has no name there.

## A run another program asks for

A program asks for a run by the `runner` trait's `run` (`crates/traits/runner`), which any program at the network's `runner` role answers; forge-ci asks a check's run so. The first note says the run's own `duck://` address and, where no computer of the network offers or none of those that do takes the run, what it waits for, so whoever asked is not left to wait for an end that may never come. The `pending` trait's `withdraw` and `rejoin` are for the program that asked the run, which names it by the delivery it asked for. That trait's `named` and `sent_on` ask for a run in the words of `Run` itself, for a program that sends an op on and gets its answer for whoever wrote it, as harness and connect do: it takes a `Run` whose `deliver` is empty, and is answered how the run ended. Any other `Run` such a program sends as its writer's own, and it is refused, since there is no program to tell.

A CI program from before that trait sent `Check`, which is refused now with those words. The runs such a one had asked for end with the update (`CarryOn`), since nobody hears their words any more, and forge-ci runs each of those checks again as its own update lands.