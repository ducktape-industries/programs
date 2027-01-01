# blobs

blobs keeps what is too large for an op until a program takes it over: a file, a program's code, the body of a request. The bytes travel beside the op and get an id made of what they are; the op that uses them names that id. From then on the program it named keeps them, files a file and programs a program's code, and nobody sees blobs at work. It is no place to store anything: a person's document or picture goes into files, and there a path and a history come with it.

It also says where the network's large contents lie: on every validator's disk, as on a new network, or in storages somebody listed.

## Put something large on the network

Mostly a tool does it for you: `files_write` and `forge_commit` put what they need themselves, and a tool file's `keep` puts an answer into files. By hand it takes two steps, the bytes and then the op that names them.

- **From a conversation**, `blob_put` takes text, or a file of files, with a `kind`, one word that says what it is for, such as `part` for a request's body. Name the id it answers in a later op of yours, such as egress's `request`.
- **From a command you run on a computer** (workspace), `ducktape blob put <kind> <path>` puts a file of any size and answers its id once the network holds it. In a person's own terminal the same is `ducktape blob put --kind <kind> --wait <path>`. Take this for anything big: `blob_put` reads the whole content inside a block, and everybody waits for that block.
- **A file of files** stands on the network already, in blobs of its own that files' `spans` names in order. A request's body takes those as they are, and a command on a computer fetches the file without any put (files' guide, `## Take a file to a computer and back`), however long it is.

`held` with the id says since when the validators hold it. null means that no upload of it has finished, and an op that names it then may be refused: read `held` before you ask somebody to sign one. For what `blob_put` put it stays null and later ops may name it all the same; send the `entry` it answers as a `put` where it has to stand on its own, such as a program's code that waits for a vote.

## Let go of what you put

An upload stays on every validator's disk until whoever put it ends it, however long ago it was. For an agent harness does that once the conversation it was put in closes: a request's body and a git pack go, and of everything else what a program holds by then. Two things are left over.

- **What waits for somebody.** A body named by an op that a person has yet to approve goes with the conversation that put it. Keep that conversation open until they answered, or put it again.
- **What nobody ever used**, such as code that was never set, and whatever a person put from a terminal, stays for good. End it by hand:
  - `{"taken": {"blobs": [{"sha256": "<id>"}]}}` ends only what a program keeps by now, so it can lose nothing. It answers how many it ended; 0 says that no program holds it. Put everything you want ended in one list: of a long one it ends the first few as it lands, which is what it answers, and the rest by itself over the next blocks.
  - `{"release": {"from": 12, "to": 13, "kind": "output"}}` drops it whoever still needs it. `held` answers the bundle, here 12, and the kind. Take one bundle at a time, and leave kind `program` and `chunk` to `taken`: a running program or somebody's file may stand on that upload alone.

Only the account that put a bundle ends it, so for a person's they sign it.

## Keep large contents off the validators' disks

Every validator keeps every file whole. When a disk fills up, or before somebody puts a photo archive in, the contents of files can go to a storage instead: a folder on a computer with a big disk, or a bucket such as R2 or S3. What the network decides, who writes and what stands where, stays with the validators; only the bodies move.

1. Set a place up with one of the programs `offers` names: storage-folder for a folder, storage-bucket for a bucket. Each says how in its own words, and its `place` says when the place works and gives its label.
2. Have the validators list it: `list` with that label, the program, the computer's key and the lane its `form` names. Refused while a program still reads such contents in its blocks, which `readers` names; that program is updated first.
3. Watch `stowage` until the storage has what is `here`.
4. Then `copies` says how many storages must have a body before a validator deletes its own. 0, as a network begins, deletes nothing.

Say what they take on before step 4. Whoever runs the bucket can read what lies in it. And with `copies` 1, a file lies in that one storage alone. When that disk dies, or the bucket's bill goes unpaid, the files are gone with no way back. Two storages in two places and `copies` 2 lose nothing to one accident.

`copies` 0 brings every body back to the validators, which needs room on their disks. Do that, and wait until `gone` in `stowage` is zero, before you `unlist` the last storage: what lies in it alone can't be read from then on. `storages` says for each whether it works and why it stopped.

`list`, `unlist` and `copies` are the validators' vote, asked for as an op of the role `blobs`: valset's guide, `## Have the validators decide something`. A person does all of it on Storage, whose link is under `## Links`.

## Links

`duck://example-0a1b2c3d/blobs` opens Storage: each storage, whether it works, how much it has and how many must have a file before validators delete it. `duck://example-0a1b2c3d/blobs/storage/<name>` opens one of them.

# Inside blobs

## Bundles

blobs records each bundle of blobs an account puts, by id, framed length (the header `<kind> <length>\0` and the content) and kind, and refuses an entry for a blob a program already put (`blob_put`) whose kind or framed length is another, which no validator would receipt; a current validator receipts a bundle once its node holds every blob, and two thirds of the current validators make it held, which is when the host serves its blobs to a program. A key's second receipt changes nothing by itself, but it counts the receipts again: a validator sends its own once more when others left and the receipts already there are enough of those who stay. A bundle that names only blobs a held bundle names is held as it is put, since a quorum said already that it holds each: nobody receipts it, and whoever put it may end the earlier bundle from then on with no block between in which the blob is not readable. The call that put a bundle ends as the bundle is held, or as its putter lets it go before.

A bundle keeps each blob it names readable until its putter ends that custody. `Taken { blobs }`, from an account, drops the sender's own bundles' custody of each listed blob that a program holds: from then on the program alone keeps it, and once it lets go every node drops it. A listed blob no program holds keeps its bundles, whoever else uploaded it too, and another account's bundles are left as they are. A run ends 16 claims at most, a claim being one blob in one bundle, and writes few large bundles again, so neither a long list nor a blob in many bundles holds up a block (`src/taken.rs`). What the op has no room for stays as rows, and blobs books itself one run after another for them, in the network's line of work nobody waits for: each takes the front list as far as a run goes, whoever sent it, so one that needs many runs holds the next up and stops none. Whoever sent the op may be gone by then, and sends nothing more. What a run finds decides: a blob no program holds by then keeps its bundles, and a bundle its putter put after the op landed keeps the blob, since it is another upload. On a network with no scheduler nothing runs later, and the op ends the whole list itself. The putter sends Taken once the program it uploaded for holds what it put: compute's placed code does for a run's kept chunks, which files holds, and for its outputs, which compute holds while the folder the run kept to stands, or the CI program does whose check it ran; crosspond's relay does for the blobs it brought over a link, which the program that asked holds; harness does for the chunks an agent's own commit to files names, and ends the other bundles an agent put once the conversation that sent them closed, `ducktape-sealed` for what it put once the op that names it lands, and the app for a view's `op.put` once an op of that view naming the digests applies, so no view ends custody itself. A program that names a blob holds it, so that nothing it names goes with the upload: programs holds the code each name runs, ran just before and is to run by a change that waits, egress an open request's body, and compute the inputs of a run queued or at a node. The kernel puts the bundle of a `$reads` answer in its caller's name and ends it with `Release`, as the caller holds the answer or as the read expires. Whoever puts a bundle ends it; one its putter forgets stays for the life of the network.

`Release { from, to, kind }` drops the sender's own claims, in its bundles numbered `from` up to but not including `to`, on every blob of `kind` they name, whether or not a program holds it, and returns how many it dropped: a putter lets go of what its older bundles still keep a range at a time, and every node drops a blob nothing else holds once its last claim goes. `Put` is any account's, `Receipt` a current validator's node key's, `Taken` and `Release` any account's for its own bundles, and `Index` any account's. A validator's node key may hold no account, so `Receipt` and `Stow` alone take one that holds none. A range walks past the bundles other accounts put; a `Release` that names one bundle alone, `n` to `n + 1`, is refused when another account put it, saying which.

`Release` reads only the sender's own bundles: each bundle is indexed by its putter as it is put, and Release walks that index, so however many bundles other accounts put, they cost it nothing. One `Release` frame spends a page of 1024 on the sender's bundles in its range, one for each bundle it reads and one for each blob of `kind` it ends, and stops after the bundle that reaches it, so a frame's work is a page and at most one bundle's however wide the range. It returns `released` with `next`: the bundle to send as `from` to go on, or null once the range is walked. A putter releases a long run of bundles as one stream of these frames.

Either one also takes the blob out of the bundle's record, and a bundle left naming nothing is deleted. A node wants what the records still name and it lacks, so a blob whose custody ended is never pulled again, at a start or while it runs. A `Release` over bundles whose claims an earlier `Release` already dropped still takes those blobs out of their records.

`Held { blob }`, which a node asks for each read of a blob no program put, looks up the lowest numbered held bundle naming it by the blob's id, without scanning even on a miss. Each such bundle has a row in `held/`, written at quorum and gone as the claim ends. `holder/` keeps the first of them, with whether another may stand behind it. Only letting go of that first claim when another may remain reads the next two rows, for the new first and whether it stands alone. The order is by bundle number, not by the arrival of receipts. `Taken` reads the sender's own claims on a blob, each indexed by its putter and blob. For a blob no program holds a node answers whether it is readable by asking `Held` here, so while `Taken` asks about a blob, `Held` tells nothing of it (`taken-asked`), and what is readable then is held by a program. So bundles other accounts put naming the same blob, which may never be held, cost neither one anything.

## Storages

A network may keep the bodies no block reads, such as file chunks, in storages, so a validator's disk holds little more than the state. Core's README ("Stowed blobs") says what the kernel and each node do; this program holds the few rows the network decides with, and no row for a blob:

- `List { storage }`, by the validators' vote, lists a place: its name, the label written in it, the program that runs it, its halo node and its lane. `Unlist { name }` takes one off, and what it has stays there, so listing the same place again opens it. One place is never listed twice.
- `Copies { copies }`, by the vote too, says how many listed storages must have a body before a validator deletes its own: 0, as a network begins, for never, and it brings every body back.
- `Stand { label, stopped }` is how a storage does, said by the program it is listed with as that changes. It also has every node ask the storages again.
- `Offer { title }` is a program saying it runs storages, so the screens offer it.
- `Stow { page }`, by a current validator's key, says the next page of the pass over what programs held before the first storage was listed, as that validator's node found it: each blob's kind and length comes from its body, which no block reads. This program keeps the id of the page each validator said last, and once a quorum said the same one the kernel stows its blobs and the pass moves on. A page carries how many kinds its pass covers, and a kind said since begins another. Nodes send it by themselves.

A program whose blocks read such bodies loses them at the first listing, so `List` refuses the network's first storage while there is one, and `Readers` names it. The kernel keeps who did from the version these storages came with, and a program that runs other code since is named no more.

`Storages` answers the list with how each does, `Stowed` what the network keeps of blobs, and `Stowage` how far the node that answers is: what is on its disk, what is not (let go of, or still to come back) and what each storage told it. Which storage has which body is each validator's to ask, on the storage's lane, and is never here. A storage gives a body to any computer that asks, and on a network that answers its own accounts and computers alone to that network's members.

When the last program lets go of a body that a bundle still names, the kernel leaves the blob in this program's name, since the bundle keeps it readable. `Taken` does not count that as a program holding it, and `Taken` and `Release` give it up with the claim.

## Bundles before the index

`Index { limit }` indexes the bundles recorded before blobs kept these rows, `limit` of them a frame after the last one the walk reached, and returns whether it reached the last bundle. Until it has, `Held` reads every bundle that names the blob, a `Taken` waits as rows for the end of the walk, and `Release` does not see an older bundle the walk has not reached yet; that bundle's claims are found by a `Release` sent after the walk passes it. On a network whose first bundle was put with these rows there is nothing to index. Any account sends it, and sending it again after the end changes nothing. An upgrade walks it by itself (`crates/sdk/moves`): core owns the ops blobs takes, so the run blobs books for itself is `Index`, and an `Index` blobs sends itself is the next page of a walk. A second index, `holder/`, is filled from `held/` a page at a time, and refilled from scratch after a return to older code. Until the walk ends, `Held` reads `held/` as before. As soon as claims are indexed each run also ends the next part of a long `Taken`, without waiting for this second index. An upgrade that lands while such rows are left goes on with them.
