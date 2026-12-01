# blobs

blobs records each bundle of blobs an account puts, by id, length and kind, and refuses
an entry for a blob a program already put (`blob_put`) whose kind or framed length is
another, which no validator would receipt; a current validator receipts a bundle once
its node holds every blob, and two thirds of the current validators make it held, which
is when the host serves its blobs to a program.

A bundle keeps each blob it names readable until its putter ends that custody. `Taken {
blobs }`, from an account, drops the sender's own bundles' custody of each listed blob that
stays readable without it, which is when a program holds it on a line: from then on the
program's lines alone keep it, and once they let go every node drops it. A listed blob no
program holds keeps its bundles, and another account's bundles are left as they are. The
putter sends Taken once the program it uploaded for holds what it put (compute's placed code
does for a run's kept chunks and outputs). `Put` is any account's, `Receipt` a current
validator's node key's, `Taken` any account's for its own bundles.
