# blobs

blobs records each bundle of blobs an account puts, by id, framed length (the header
`<kind> <length>\0` and the content) and kind, and refuses
an entry for a blob a program already put (`blob_put`) whose kind or framed length is
another, which no validator would receipt; a current validator receipts a bundle once
its node holds every blob, and two thirds of the current validators make it held, which
is when the host serves its blobs to a program. A key's second receipt changes nothing by
itself, but it counts the receipts again: a validator sends its own once more when others left
and the receipts already there are enough of those who stay.

A bundle keeps each blob it names readable until its putter ends that custody. `Taken {
blobs }`, from an account, drops the sender's own bundles' custody of each listed blob that
stays readable without it, which is when a program holds it on a line: from then on the
program's lines alone keep it, and once they let go every node drops it. A listed blob no
program holds keeps its bundles, and another account's bundles are left as they are. The
putter sends Taken once the program it uploaded for holds what it put: compute's placed code
does for a run's kept chunks, which files holds, and for its outputs, which compute holds while the
folder the run kept to stands, or the CI program does whose check it ran; harness does for the
chunks an agent's own commit to files names, and the app for a view's `op.put` once an op of that
view naming the digests applies, so no view ends custody itself. A program that names a blob holds
it, so that nothing it names goes with the upload: programs holds the code each name runs, ran just
before and is to run by a change that waits. The kernel puts the bundle
of a `$reads` answer in its caller's name and ends it with `Release`, as the caller holds the
answer or as the read expires. Whoever puts a bundle ends it; one its putter forgets stays for the
life of the network.

`Release { from, to, kind }` drops the sender's own claims, in its bundles numbered `from`
up to but not including `to`, on every blob of `kind` they name, whether or not a program
holds it, and returns how many it dropped: a putter lets go of what its older bundles still
keep a range at a time, and every node drops a blob nothing else holds once its last claim
goes. `Put` is any account's, `Receipt` a current validator's node key's, `Taken` and
`Release` any account's for its own bundles, and `Index` anyone's.

`Release` reads only the sender's own bundles: each bundle is indexed by its putter as it is
put, and Release walks that index, so however many bundles other accounts put, they cost it
nothing. One `Release` frame spends a page of 1024 on the sender's bundles in its range, one
for each bundle it reads and one for each blob of `kind` it ends, and stops after the bundle
that reaches it, so a frame's work is a page and at most one bundle's however wide the range. It
returns `released` with `next`: the bundle to send as `from` to go on, or null once the range
is walked. A putter releases a long run of
bundles as one stream of these frames.

Either one also takes the blob out of the bundle's record, and a bundle left naming nothing
is deleted. A node wants what the records still name and it lacks, so a blob whose custody
ended is never pulled again, at a start or while it runs. A `Release` over bundles whose
claims an earlier `Release` already dropped still takes those blobs out of their records.

`Held { blob }`, which a node asks for each read of a blob no program put, reads one row: a blob
has a row for each bundle that is held and names it, written as the bundle's receipts reach their
quorum and gone as that claim ends. `Taken` reads the sender's own claims on a blob, each indexed
by its putter and blob. A node answers whether a blob is readable by asking `Held` here, so `Taken`
drops a claim's rows before it asks, the one `Held` reads among them, and puts them back where
nothing else keeps the blob. So bundles other accounts put naming the same blob, which may never be
held, cost neither one anything.

`Index { limit }` indexes the bundles recorded before blobs kept these rows, `limit` of them a
frame after the last one the walk reached, and returns whether it reached the last bundle. Until
it has, `Held` and `Taken` read every bundle that names the blob, and `Release` does not see an
older bundle the walk has not reached yet; that bundle's claims are found by a `Release` sent
after the walk passes it. On a network whose first bundle was put with these rows there is
nothing to index. Anyone sends it, and sending it again after the end changes nothing.
An upgrade walks it by itself (`crates/sdk/moves`): core owns the ops blobs takes, so the run blobs
books for itself is `Index`, and an `Index` blobs sends itself is the next page of that walk.
