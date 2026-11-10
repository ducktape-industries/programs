# crosspond

Links this network to other ducktape networks, so an account here can run an op on a program there and an account there can run one here. The program fills the `crosspond` role (`abi::role::crosspond`, whose `Op`, `Query` and `Reply` it speaks). It keeps one row per link, each under a `LinkId` of its own, the packets this network owes each link, and the receipts and settled rows of the packets it took. It runs a light client of each linked network: a packet another network delivers runs here only once a certificate of that network's validators and a state proof show the other network committed it, and an ack or a low-water mark is taken only the same way. A user of another network acts here as the account this network's identity issues them for the link (`identity::Op::Foreign`, `Kind::Foreign { link, account }`); crosspond keeps no names. Shapes: `abi::role::crosspond`; checks: `src/rules.rs` and `src/light.rs`; queries: `src/queries.rs`; tables: `src/state.rs`.

## Links and their ends
Every `Open` and every `Join` makes a new link, numbered from 1 in the order they land; a link is never opened again once closed. A link knows the link at the other end that is its pair (`peer`), once one is known. A pairing is kept under the keys it pins (`paired/<network>/<their link>/<digest of the set this link trusts>`), and the same pairing under the same keys is refused `already_exists`; a `Join` that names a network under other keys pairs a link of its own and takes no one's. The relay of a link opened without a peer asks the other end for every link paired with it whose relays name it, a page at a time, and sends each a `Confirm`: only the one that pinned this network's own keys takes. Each open link writes the row `opened_key(link)` (`opened/<link>`): `Opened { network, peer, validators }`, the other network's id, the other end's link when it is known, and the sha256 of the borsh of the validator set the link trusts. The other network proves that row to pair its own link with this one: `Join` proves a row with no peer, `Confirm` one naming its own link as peer. `Close` removes it.

## Who may call each op
| Op | Who |
|---|---|
| `Open { network, name, epoch_length, epoch, kind, validators, peer }` | the validators' vote (`env.authority()`, a message from the program bound to the validators role), or an account the holder lists (`Hold`). Refused `invalid_input` for an empty or doubled validator set or an epoch of no blocks. `name` is the other network's name, the one its validators sign under, and `kind` is the certificate kind they sign with. `peer`, when given, pairs the new link with that link of the other network at once; without it the link waits for a `Confirm`. Returns the link's id |
| `Confirm { link, peer, header, opened }` | anyone: the proofs decide. For an open link with no peer yet (`already_exists` once it has one): `header` is checked as `Header` checks one, under the link's trust, and `opened` must prove the other network's `opened/<peer>` row under that header's crosspond root, naming this network, this link as its peer, and the digest of this network's seated validators. The link then has `peer` as its pair, and the header becomes its own when it proves a later height than the one it holds |
| `Repin { link, epoch, kind, validators }` | the validators' vote, or an account the holder lists. Trusts this set, signing with this certificate kind, at this epoch from now on, for a link whose headers stall because the other network's set changed too much |
| `Close { link }` | the validators' vote, or an account the holder lists. A closed link takes no send, header or delivery, and its `opened/` row goes |
| `Port { role, from }` | the validators' vote, or an account the holder lists. The links whose packets may run on the program bound to `role` here, kept sorted and once each; an empty `from` closes the port |
| `Send { to, port, op, deadline }` | any account, as itself (`sender_account`), over an open link with a peer. Returns the packet's sequence number |
| `SendFor { to, port, op, deadline, account, told }` | the program bound to the `port` role here alone, for one of its accounts. The packet carries `via = Some(port)`. `told`, when given, is the start of an op of that program, kept beside the packet (never in it): once the packet's ack lands, crosspond sends it to the program bound to `via` with the borsh of `Delivery { to, seq, result }` appended. Its outcome comes back to crosspond as a reply no row waits on, so a refusal there is dropped and the ack stands. Returns the packet's sequence number |
| `Header { link, header }` | anyone: the checks below decide |
| `DeliverProven { link, height, header, low, packets }` | anyone: each packet's proof and the low-water mark's decide |
| `Hold { holder }` | the validators' vote alone. Names who, beside the vote, sends `Open`, `Repin`, `Close`, `Port`, `Door` and `Relays`: `Vote` (the vote alone, as before any `Hold`), `Account(n)`, or `Accounts([..])`, any of which acts. The vote can always name another holder; an empty `Accounts` is refused `invalid_input`. The holder chooses which validator set speaks for a network id, as the vote does; the light client still checks every header and packet. `Query::Holder` answers it |
| `Acked { link, acked }` | anyone: each ack's proof decides |
| `Join { network, name, genesis, epoch_length, header, peer, opened, relays, relays_proof }` | anyone, while the door is set (`Door`); refused `wrong_state` while it is shut. Links another network here on its own proof, with no vote: `network` must be the genesis digest of `name` at time `genesis`, as this network's own id is (below); `header` is checked as `Header` checks one, under the validators it carries; `opened` must prove the other network's `opened/<peer>` row under that header's crosspond root, naming this network, no peer, and the digest of this network's seated validators, which its crosspond writes when it opens a link to this one; and `relays_proof` must prove that the other network's relays row for `peer`, `relays_key(peer)`, holds exactly `relays` under the same root, so a copy of the Join sent first cannot choose them. The new link has `peer` as its pair, trusts the header's epoch and validators, holds its header, names those relays as `Relays` does, and takes packets for the door's roles, which it keeps after the door changes. The door's welcome, if set, then goes as crosspond to the program filling its role: its `op` with the new link's id appended, whose outcome comes back as a reply no row waits on, so a refusal there leaves the Join standing. Returns the link's id (orthory 12-a, chief j-742/146-148) |
| `Door { door }` | the validators' vote, or an account the holder lists. `Some(Door { roles, welcome })` (roles kept sorted and once each) sets the roles a network that joins is ported to and the `Welcome { role, op }` sent once one is admitted; `None` shuts the door |
| `Relays { link, relays }` | the validators' vote, or an account the holder lists. The halos that run this network's crosspond placement for a link, each a node key and the address it is reached at, kept sorted by key and once each; an empty list removes them. The placement carries what the link is owed to the other network's relays, and serves only the relays the other network names here |

## Sending
A send commits the packet as this program's state at `commitment_key(link, seq)` (`out/<link>/<seq>`), records its status `Pending`, and tells of it with a `Changed { to, seq, status }` event. The packet names its source (this link), its destination (the link's peer), its sender's account and the name identity holds for it. A packet whose encoding is past `max_packet` of the link's network name is refused `capacity`: that is the node's block size less what a relay frame to that network carries besides the packet (its envelopes, the network's name, a crosspond program id at its longest, the fields of a `DeliverProven` with no low-water proof and the longest op proof). Sequence numbers count from 1 per link.

crosspond asks no one to carry a packet: the nodes' relay (core `noded` `crosspond/relay.rs`) reads what is owed, carries it over halo's `ducktape/crosspond` lane to a validator of the other network that the link trusts, and lands it there as `Header` and `DeliverProven`. It carries the other network's acks back the same way, landed here as `Acked`.

## Taking acks
`Acked { link, acked }` carries `Acked { epoch, header, acks }`: the other network's settled rows (`Settled { source, destination, seq, packet, result }` at `settled_key(its link, seq)`), each with an op proof under that network's crosspond root at the height `epoch` carries. The root is the one the link's header holds for that height, or else `header`'s, which passes the checks of `Header` below and is then the link's (a closed link takes none). An ack is taken only when its proof holds under that root and its row names this link as source, the link's peer as destination, and the seq and sha256 of the packet's borsh of a packet still owed. It then leaves the outbox and its status becomes `Done` with the other network's result, and a `SendFor`'s `told` op goes to the program bound to the packet's `via` with its `Delivery` appended. Any other ack, or a header that fails, refuses the whole frame with its check's code: `Acked` is anyone's, so a frame that does not prove itself writes nothing, and every packet stays owed with its status as it was. No op writes the link's `refused` now: it keeps what an earlier build's scheduled relay last wrote. Each time the lowest packet owed to the link rises, to n, crosspond writes the row `low_key(link, n)` (`low/<link>/<n>`, holding no bytes) and deletes the one before: it holds the acks of every packet below n. n only rises, so each such row is written once. Op tag 6, the `Pump` an earlier build scheduled, is retired like tag 8.

## Taking a header
`Header` moves the link's header to a later block of the other network, and its trust to that block's epoch. The header names its certificate kind as its first byte. A kind this abi does not name does not decode, so the frame is refused before any of the certificate is read. The light client then matches the header's kind with the link's, and runs that kind's checks. The one kind, `Ed25519SimplexFinalize`, is ed25519 signatures under `<name>_FINALIZE` in a commonware simplex finalization certificate. Its checks, in order:

1. The validator set is not empty and names each key once; the certificate is a simplex finalization over that set. Its epoch must be no earlier than the trusted one, else `stale`.
2. The certificate's payload is the sha256 of the header's block.
3. The block's height lies in its epoch (from `epoch × epoch_length` to the next epoch's first, exclusive), and its last frame is the `Settled` record of a height below it: an epoch's first block settles the close before it, and any other block may settle the newest height its proposer had applied. Any finalized block is taken, so a packet proves once a block settles a height at or past it, a few blocks after it commits, not at the next epoch.
4. `roots` are leaves of the binary Merkle tree whose root that record settles (core light `roots`: each leaf the sha256 of the borsh of a program's id, root and log size, in program order), by the multi-proof `roots_proof`. A header opens only `$network` and `crosspond`; the other programs show as hashes, never by name.
5. The validators are the ones the other network recorded at `validators/<epoch>`, by an op proof under its `$network` root.
6. A quorum of those validators signed: n − (n − 1)/3 of n, each signature an ed25519 one under `<name>_FINALIZE` over the proposal.
7. More than a third of the set the link trusts signed, else `not_yet`: the relay sends the headers of the epochs between first, or the vote repins the link.

The link keeps one header: the height its block settles and the crosspond program's root from its opened leaf. A `Header` proving a later height than the one the link holds becomes the link's header, and the link trusts its epoch and set; one proving an earlier height is `stale`, and the one it holds again changes nothing. `DeliverProven` and `Acked` may carry the header their proofs are under. It is checked as a `Header` is, its root proves the frame, and it moves the link only when it proves a later height, so a header landing between a relay's frames refuses neither, and the link keeps no root but its header's.

## Taking a delivery
`DeliverProven` carries the packets the other network committed, each with its proof under the crosspond root at the height `height` carries: the root of the header the link holds, or of the header the frame carries (`not_yet` before any header when it carries none, `stale` when it carries none and the link holds a header of another height, `invalid_input` when the header it carries proves another height). The whole frame is refused `invalid_input` if one proof does not hold, a packet's source is not the link's peer or its destination not this link, or the packets are not in rising sequence order. `DeliverProven`'s `low`, when it is there, is the other network's row `low/<peer>/<n>` with its op proof under the same header's crosspond root, and the frame is refused `invalid_input` if that proof does not hold; it may come with no packets. A proven n prunes the receipts and settled rows below n whose result is written: the other network holds their acks. A receipt whose run has not replied is never pruned. The link keeps the highest n it was proven, and a proof of an n no higher prunes nothing. Op tag 8, the `Deliver` an earlier build took, is retired: those bytes decode as no op and are refused whole. Then, packet by packet:

- a packet below the next one expected runs nothing: once more if its receipt is kept, `duplicate` once it was pruned.
- a packet past the next one expected is `not_yet`: the ones before come first.
- the next one expected is taken. A packet past its deadline gets a `stale` receipt, one for a port that takes no packets from that link (neither its `Port` nor the roles its `Join` was ported to) an `unauthorized` one, and one for a role no program fills an `unsupported` one. Otherwise crosspond has identity issue the sender's account for the link (`identity::Op::Foreign { link, account, name }`, which names it again when the packet carries another name), runs the op on the program bound to the port role as that account, and the reply settles its receipt with the result or the refusal.

A receipt settles once, when its result is final: crosspond then writes the packet's row `settled_key(link, seq)` (`settled/<link>/<seq>`), `Settled` with the link's peer as source and this link as destination, the packet's sha256 and the result, which the other network's relay proves. A second write to that key is refused `wrong_state`; sequence numbers are never taken twice, so none is written. It is deleted with its receipt once a proven low-water mark is past it.

## Queries
| Query | Answer |
|---|---|
| `Link { link }` | the link's row, or none: the other network's id, its peer, its name, epoch length, trusted epoch, the height its header proves, `next_in`, `next_out`, `refused` (why an earlier build's scheduled relay last failed; no op writes it now), whether it is closed, and `validators`, the keys of the set it trusts |
| `Outbound { to, after }` | the packets owed over link `to` after a sequence number, in order |
| `Receipts { from, after }` | the receipts kept for link `from` after a sequence number, in order; a receipt whose run has not replied holds no result |
| `Status { to, seq }` | a sent packet's status |
| `Ports` | each open port and the links it takes |
| `Home` | this network's id |
| `Linked { name, after, limit }` | the ids of the links whose `Open` or `Join` named the other network so, closed ones too, a page at a time |
| `To { network, after, limit }` | the ids of the links to a network, closed ones too, a page at a time |
| `Relays { after, limit }` | each link's relays, by link after `after`, at most `limit` (64 if none, `MAX_RELAYS_PAGE`), with the link to read on from |
| `Low { to }` | the newest acks' low-water mark kept for packets over link `to`, which a delivery proves |
| `Door` | the door, or none while it is shut |
| `Holder` | who beside the vote holds the link ops |

## This network's id
Networks are named by the digest of their genesis block. At founding, init with no params takes this network's own from its name and genesis time; params naming another id are refused. Published later, crosspond takes the id as its params, and init refuses none.

## Builds
The rules and the light client build only with the `program` feature, which the program's own build turns on. Without it the crate is crosspond's contract: its `Program` impl with its types and its queries. A view links that and nothing of the light client's commonware crates. A test that runs crosspond's ops on a mock chain turns `program` on in its dev-dependency.

## Repository overview

the crosspond role: links to other ducktape networks. The validators' vote opens a link
with the other network's validator set, closes it, and opens a port (a role here whose
program takes a link's packets); with the door set, another network links itself by
proving its own open link to this one. An account's `Send` commits a packet as
crosspond's state, which the nodes' relay carries over halo; it takes back as `Acked` the
acks the other network proves: its settled rows, each under that network's crosspond
root and naming the very packet owed. Anyone submits the other network's `Header`,
`DeliverProven` and `Acked`: a light client checks the header's certificate, block,
settled roots and validator set, proves each packet under the header's crosspond root,
and runs it on the port's program as the account identity issued its sender for the link;
a proven low-water mark of the other network's acks prunes the receipts below it. Who may
call each op is in its [README](README.md)
