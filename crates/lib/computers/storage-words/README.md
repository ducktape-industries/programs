# storage-words

What a program speaks to be a kind of storage: a place that has the contents of the network's files, so
that validators need not. Two kinds ship, `storage-folder` (a folder on a node) and `storage-bucket`
(a bucket of a server that speaks S3 at a public address, since a halo's `http` asks no private one,
nor its own computer or home network by a public one; a store on the halo's own machine is a folder).
Any other program that honours what follows is a third, and shows on the screen Storage
(crates/system/blobs/storage-view) with no change to the view, to blobs or to a node.

A kind has two sides, as every halo extension: a program on chain, whose ops and queries are this
crate's, and the code its placements run, which answers nodes on a lane of the program's own.

## The program

It answers `Op`, `Query` and `Reply` of this crate, whole, with the numbers they have here. A form,
each of its fields, a place and its state travel in an `abi::open::Open`: any of them may gain a field
at its end, and a reader takes those it knows. A reason a place does not work is at most `REASON` bytes
(`blob::contract::storage`), and a longer one is refused.

- `Query::Form` says how a person adds a place of this kind: a title, a note, and the fields to fill in.
  Storage draws the form from it, seals each `secret` field to the node the place is to run on, as the
  program's id and the value encoded together (`delivery` seals), and sends them as `Op::Set`. The node
  opens one for the placement of the program it names alone, and answers the value without the id.
- `Query::Place` says what one node's place is and whether it works. `set_at` is the block its settings
  were last set at, so whoever set them tells their own result from an earlier one.
- `Op::Set` and `Op::Drop` are the node's owner's, `Op::Tried` and `Op::Stand` the node's own key's.
  `Op::Lost` is halo's to send and any account may, or a node an account claimed, since it acts on what halo answers of the node alone. A
  place keeps its `label` through changed settings, and is not dropped while the network lists it.
- `Op::Lost` says a node no longer runs the program. A storage listed there tells blobs that it stopped, as
  a node that is gone can't say so itself, and once the node is off halo's list its place goes: a computer
  that leaves the network leaves no settings behind.
- `Op::Set` answers at once and ends later (awaits' README): done or failed as the node's `Tried` of those
  settings says, or withdrawn where newer settings or a `Drop` came first.
- At `init`, as it is upgraded, and on `Op::Offer`, it opens its lane on halo (`Class::Client`) and sends blobs its own
  `Offer { title }`, which is how Storage finds the kinds there are. It sends blobs a `Stand` for a
  storage listed on the node that spoke, and blobs takes that from the listed program alone.

## The place

A place holds a label, 32 random bytes written there by the first placement that finds none. The
validators' vote lists the label with the program, the node and the lane (blobs `List`). Whatever a
placement finds, it acts only where the label in the place is its row's: another disk mounted at the same
path is not filled again, and one bucket named twice is not two copies.

A trial also asks the network what it keeps of a blob, since a placement begins every `Have` and `Drop`
with that. A halo built before protocol version `Stowed` can't run the query, so a place there fails its
trial and says to update the computer, before it is listed. The updated halo tries it again as it loads.

## The lane

Each stream carries one `blob::contract::storage::Ask`, and is answered by one `Answer`, both Borsh and
read with `abi::open::read`, which lets either gain a field at its end. Core's README ("Stowed blobs")
says what a node makes of each answer.

- `Get` gives one framed body, or `Lacks`.
- `Have { seen, blobs }` asks whether it has these bodies, once it took those it had not. A node lets go
  of its own copy on this word, so it is said only of a body that outlives the place losing power, and
  one the place takes is checked against the blob's id before it is written. The label is read before the
  first body and again after the last, since a disk that goes away in between leaves a folder that takes
  bodies too: then the answer is `Stopped`.
- `Drop { seen, blobs }` deletes the bodies of custodies that are over.
- `Stopped` says why the place does nothing now.

Any member may ask, so a storage believes none of it. It asks the chain, at a block no earlier than `seen`
(blobs `Stowed`), which of these custodies stand: it takes only those that do and deletes only those that
do not. A body is named with the block its custody began (`since`), so a late `Drop` never reaches the
same bytes held again.

## storage-kind

`crates/lib/computers/storage-kind` is both sides less what is a kind's own, and both kinds here are built on it. A
new one gives `chain::Kind` (its id, its words, what it asks of a node, its form) and `placed::Bodies`
(put, get, has and delete one object by name), and copies the four small crates of
`crates/app/storage-folder`. A `put` answers once the whole object outlives the place losing
power; a `has` reads no body. `Trouble::Object` is a refusal of that one object, `Trouble::Place` of
everything, which stops the storage until a placement tries it again.
