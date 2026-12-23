# valset

the other boot programs, the same shape: types always built, the wasm exports behind
`program`. valset holds the members and runs their rules: enroll (by invite or an open
door, with the halo address other members dial), a member moving its halo address,
leave, and the validators' vote on members, the door, and an op of the program that
fills a role (`Motion::Role`: programs changes, which include publishing a program with
the roles it fills, and halo's lanes).

`HaloCleared` names members with no direct halo address in key order for node and
egress seating. A founding validator and a member that enrolls may have no address, as a
computer behind a router has none: an empty `halo` in genesis or in `Enroll` says so, and
the member is listed there. Every supplied address is validated. A member's own signed
`ClearHalo` clears its direct address later, preserving any previous registration and its
membership. `SetHalo`, re-enrollment with an address, leaving and removal erase the mark. A core pin or program Set opts no member in.

A member's own signed `Declare { speaks }` records the node-wire extensions its node
reads, replacing what it declared before; an empty list clears it, and leaving or
removal drops it. A name is 1 to `MAX_EXTENSION` (halo's lane-name bound, 64) bytes of
`a-z`, `0-9` and `-`, and one declaration names at most `MAX_SPOKEN` (halo's page bound,
100), so `Speaking` stays bounded by the member cap times one declaration (`spoken`).
Nodes sign it through `$carrier`, read every member's declaration
with the carrier read `Speaking`, and use an extension (such as `stated`, stated
fetch) only with a peer that declares it. `Speaks { key }` answers one member's list.
What a node speaks is that node's fact: no vote or switch height decides it.

An invite ends when it is redeemed, when the validator that signed it takes it back
(`WithdrawInvite { nonce }`), or at the date its issuer signed into it.

## Protocol decisions

The same validators and managers vote with `Vote` for the execution protocol.
A founding carrying `(Genesis, Founding)` fixes the initial version at height zero.
A ledger founded with plain `Genesis` can instead enact `ImportProtocol` once.
That record binds the ledger, genesis digest, epoch length and the pre-version
history to the decision height. Its first version starts at the later of the
requested block and the block after the next epoch opening. Nodes check the
founding facts against the ledger, not a table of network names.

Once that version is active, `Upgrade` extends the latest (version, first block)
with a higher version and an exact start after the opening that settles the vote.
The vote changes neither program code nor a machine's local contract stamp.
Anyone can read `ProtocolStart` and page through `Upgrades` in activation order.
`ProtocolAt { height }` answers the version in force at one block, as enacted so far.
The start is immutable; each new adoption occupies its own first-block key.
`Ballots` pages through pending votes including these motions. `Motions` omits
protocol votes to keep old readers working; follow its cursor even on an empty page.
A competing decision or a closed activation window takes a protocol motion off
`Ballots`. Pages advance over examined votes, so a page can be empty with a cursor.

`Core` names, for the latest adopted protocol version only, each platform's node and halo
binaries: a blob held on this network, by its sha256 id and length. A motion naming another
version, no platform, a platform twice, or a binary not held at its length is refused before
anyone votes. Enacting it holds every binary (line `core/<version>/`) and keeps the record at
`protocol/core/<version>`, replacing an earlier one for that version; `Core { version }`
answers it. Nodes and the app take a version's binaries from this record, never from a file
outside the chain. A followed network's core release arrives through release
(`crates/app/release`), which fetches its binaries, and release's ring account asks the
validators for this vote. `Motions` omits it, as it omits protocol votes.

## The web app

`Web { archive }` puts up the page a person opens in a browser, which every node of the network
serves under `/app`. The archive is a blob of kind `web` (`web::KIND`) held on this network: a zstd
tar of the page's files. A motion naming an archive not held here, a blob of another kind, or the
archive the network serves already is refused before anyone votes. Enacting it keeps the record at
`web`, the archive and the one before it, and holds both, each on a line of its own
(`web/<archive>`), letting go of any older one. A vote for the one before goes back to it with no
bytes to send. `Web` answers the record. Nodes read it as the block that wrote it applies, take the
archive from the network's blobs and serve it in place of the page they had.

The page runs with the authority of whoever opens it, their keys included, so only this vote puts
one up. A followed network's web app arrives through release (`crates/app/release`), which fetches
the archive, and release's ring account asks the validators for the vote; a network that runs no
release votes for its node's pack's on the Updates page (`crates/app/updates-view`). `web::FILE`
names the archive in a pack, whose founding procedure casts this vote on a new network. `Motions`
omits it, as it omits protocol votes; `Ballots` lists it.
