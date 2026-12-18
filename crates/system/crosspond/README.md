# crosspond

Links this network to other ducktape networks, so an account here can run an op on a program there and an account there can run one here. The program fills the `crosspond` role (`crosspond-contract`, whose `Op`, `Query` and `Reply` it speaks). It keeps one row per link, each under a `LinkId` of its own, the packets this network owes each link, and the receipts and settled rows of the packets it took. It runs a light client of each linked network: a packet another network delivers runs here only once a certificate of that network's validators and a state proof show the other network committed it, and an ack or a low-water mark is taken only the same way. A user of another network acts here as the account this network's identity issues them for the link (`identity::Op::Foreign`, `Kind::Foreign { link, account }`); crosspond keeps no names. Shapes: `contract/`; checks: `src/rules.rs` and `src/light.rs`; queries: `src/queries.rs`; tables: `src/state.rs`.

## Links and their ends
Every `Open` and every `Join` makes a new link, numbered from 1 in the order they land; a link is never opened again once closed. A link knows the link at the other end that is its pair (`peer`), once one is known. A pairing is kept under the keys it pins (`paired/<network>/<their link>/<digest of the set this link trusts>`), and the same pairing under the same keys is refused `already_exists`; a `Join` that names a network under other keys pairs a link of its own and takes no one's. The relay of a link opened without a peer asks the other end for every link paired with it whose relays name it, a page at a time, and sends each a `Confirm`: only the one that pinned this network's own keys takes. When none has paired yet, the relay proves the link's `opened/` row and this network's Halos row under its newest close and asks the other end's relay to land this network's `Join` there, one Join a stream: it lands only the Join of the network and link the asking stream names, and only one crosspond admits (`placed::admits`, the checks `Join` makes, over the rows the halo proves and the validators of the newest close it proves), so a Join crosspond would refuse, or one whose pairing it holds already, costs that network no frame. Each open link writes the row `opened_key(link)` (`opened/<link>`): `Opened { network, peer, validators }`, the other network's id, the other end's link when it is known, and the sha256 of the borsh of the validator set the link trusts. The other network proves that row to pair its own link with this one: `Join` proves a row with no peer, `Confirm` one naming its own link as peer. `Close` removes it.

## Who may call each op
| Op | Who |
|---|---|
| `Open { network, name, epoch_length, epoch, kind, validators, peer }` | the validators' vote (`env.authority()`, a message from the program bound to the validators role), or an account the holder lists (`Hold`). Refused `invalid_input` for an empty or doubled validator set or an epoch of no blocks. `name` is the other network's name, the one its validators sign under, and `kind` is the certificate kind they sign with. `peer`, when given, pairs the new link with that link of the other network at once; without it the link waits for a `Confirm`. Returns the link's id |
| `Confirm { link, peer, header, opened }` | anyone: the proofs decide. For an open link with no peer yet (`already_exists` once it has one): `header` is checked as `Header` checks one, under the link's trust, and `opened` must prove the other network's `opened/<peer>` row under that header's crosspond root, naming this network, this link as its peer, and the digest of this network's seated validators. The link then has `peer` as its pair, and the header becomes its own when it proves a later height than the one it holds |
| `Repin { link, epoch, kind, validators }` | the validators' vote, or an account the holder lists. Trusts this set, signing with this certificate kind, at this epoch from now on, for a link whose headers stall because the other network's set changed too much |
| `Close { link }` | the validators' vote, or an account the holder lists. A closed link takes no send, header or delivery, and its `opened/` row goes. Each `Close`, the first or a later one, also ends the lowest `MAX_PAGE` (64) packets the link still owes: each leaves the outbox, its status becomes `Closed` (with a `Changed` event), and a `SendFor`'s `told` op goes to the program bound to its `via` with a `Delivery` refused `wrong_state`: the link closed before its ack came back. A `Close` of a closed link that owes nothing changes nothing; `Outbound` says what is left |
| `Port { role, from }` | the validators' vote, or an account the holder lists. The links whose packets may run on the program bound to `role` here, kept sorted and once each; an empty `from` closes the port |
| `Send { to, port, op, deadline }` | any account, as itself (`sender_account`), over an open link with a peer. Returns the packet's sequence number |
| `SendFor { to, port, op, deadline, account, told }` | the program bound to the `port` role here alone, for one of its accounts. The packet carries `via = Some(port)`. `told`, when given, is the start of an op of that program, kept beside the packet (never in it): once the packet's ack lands, or a `Close` of its link ends it, crosspond sends it to the program bound to `via` with the borsh of `Delivery { to, seq, result }` appended. Its outcome comes back to crosspond as a reply no row waits on, so a refusal there is dropped and the ack stands. Returns the packet's sequence number |
| `SendAbout { to, port, op, deadline, account, told, about }` | as `SendFor`, the program bound to the `port` role here alone. Beside the packet it commits the cards of `account` and then of each account of `about` (Cards, below), when the other end proved it reads them. Returns the packet's sequence number |
| `Header { link, header }` | anyone: the checks below decide |
| `DeliverProven { link, height, header, low, packets }` | anyone: each packet's proof and the low-water mark's decide |
| `DeliverCarded { link, height, header, low, packets }` | anyone: as `DeliverProven`, each packet with its cards and their proof (Cards, below) |
| `PeerReads { link, height, header, level, proof }` | anyone: the proof of the other end's `reads` row decides (Cards, below) |
| `DeliverPictures { link, pictures }` | anyone: each picture must be the one a waiting card names (Cards, below) |
| `Hold { holder }` | the validators' vote alone. Names who, beside the vote, sends `Open`, `Repin`, `Close`, `Port`, `Door`, `Relays` and `Halos`: `Vote` (the vote alone, as before any `Hold`), `Account(n)`, or `Accounts([..])`, any of which acts. The vote can always name another holder; an empty `Accounts` is refused `invalid_input`. The holder chooses which validator set speaks for a network id, as the vote does; the light client still checks every header and packet. `Query::Holder` answers it |
| `Acked { link, acked }` | anyone: each ack's proof decides |
| `Join { network, name, genesis, epoch_length, header, peer, opened, halos, halos_proof }` | anyone, while the door is set (`Door`); refused `wrong_state` while it is shut. Links another network here on its own proof, with no vote: `network` must be the genesis digest of `name` at time `genesis`, as this network's own id is (below); `header` is checked as `Header` checks one, under the validators it carries; `opened` must prove the other network's `opened/<peer>` row under that header's crosspond root, naming this network, no peer, and the digest of this network's seated validators, which its crosspond writes when it opens a link to this one; and `halos_proof` must prove that the other network's Halos row, `halos_key()`, holds exactly `halos`, at least one, under the same root, so a copy of the Join sent first cannot choose them. The new link has `peer` as its pair, trusts the header's epoch and validators, holds its header, names those halos as its `Relays`, and takes packets for the door's roles, which it keeps after the door changes. The door's welcome, if set, then goes as crosspond to the program filling its role: its `op` with the new link's id appended, whose outcome comes back as a reply no row waits on, so a refusal there leaves the Join standing. Returns the link's id (orthory 12-a, chief j-742/146-148) |
| `Door { door }` | the validators' vote, or an account the holder lists. `Some(Door { roles, welcome })` (roles kept sorted and once each) sets the roles a network that joins is ported to and the `Welcome { role, op }` sent once one is admitted; `None` shuts the door |
| `Relays { link, relays }` | the validators' vote, or an account the holder lists. The other network's halos for a link, each a node key and the address it is reached at (empty for one reached only over its own connection), kept sorted by key and once each; an empty list removes them. This network's placement carries what the link is owed to one of them, and takes streams for the link only from them |
| `Halos { halos }` | the validators' vote, or an account the holder lists. This network's own halos, the ones running its crosspond placement, in the row `halos_key()`, kept sorted by key and once each. A network joining another proves this row there, and that network names them as the new link's `Relays` |
| `Genesis { time, epoch_length }` | the validators' vote, or an account the holder lists. Keeps this network's genesis (name, `time`, `epoch_length`) for its relay's `Join`, on a network whose crosspond came after its founding (below). Refused `invalid_input`, naming both ids, when the genesis of this network's name at `time` is not the id it holds, and for an epoch of no blocks. Sent again with the same time, it replaces the epoch length |
| `Introduce { invitation }` | validators' vote only. Prepare the founding introduction for a relay-free offer: the network, the origin of its public node, who asks and who signs. No permission or link is granted. Refused if there is a pending introduction or any prior link to this network. |
| `Connect { approval }` | the introduction's asker, with a matching approval run by its signer and the voted HTTP grant actually in force for this program. Starts discovery, not a manual link. |
| `DiscoveryFailed { attempt, why }` | a node running this program, for the active attempt only. Ends the attempt with a visible reason; no link is opened. |
| `Discovered { attempt, header, halos, proof }` | a node running this program, for the active attempt only, while the approved grant holds. Requires the offered network's signed header and proof of the full Halos row, with a dialable address. Opens the offered ports and link atomically, returning the link id. |
| `Link { network }` | the validators' vote, or an account the holder lists. Opens the link the founding offered to `network` (below), as an anchored link opens at founding: no peer, the offered trust, its relays as the link's `Relays` and its roles ported to it; the offer stays. Refused `not_found` for a network no offer names and `already_exists` while a link to that network is open (`To` lists it, not closed). Returns the link's handle |
| `Spoken { role }` | anyone: crosspond reads what it writes. For a protocol role (`crosspond/<name>`, else `invalid_input`), writes `spoken/<role>` as the versions the program bound to the role names in its code's `ducktape.protocols` section (`Speaking`); a role no longer spoken keeps an empty row, so another network proves it rather than finding none |
| `Heard { link, role, versions, height, header, proof }` | anyone: the proof decides. Only for a protocol role this network ports to `link` (`wrong_state` otherwise, so another network cannot grow this one's rows): `proof` must hold the other network's `spoken/<role>` row as `versions` under the crosspond root at `height`, `header` taken as `DeliverProven` takes one. Writes `heard/<link>/<role>` with `height`, and refuses `stale` a proof below the height kept there, so an older proof never rolls a link's versions back; ends the wait `hearing/<link>/<role>`. The other network's relay lands it here over the relay stream (a `Land` a relay may make for its own link) |
| `Offer { link, port, blobs }` | the program bound to the protocol role `port`. Offers each blob, by its length, to the halos of `link`'s other end; each must be held here at that length (`not_found`). crosspond holds none of them: the offering program keeps each blob held for as long as it offers it |
| `Withdraw { link, port, blobs }` | the program bound to `port`: the offers end |
| `Request { link, port, blob, len, told }` | the program bound to `port`. Asks `link`'s other end for a blob by its sha256 id (`invalid_input` for another kind of id) and length; a request is used once. Returns the request's number. `told`, when given, is the asking program's own op prefix: once the request ends, crosspond sends it `told` followed by the borsh of `Carried { request, blob, state }` |
| `Claim { request }` | a halo this network names in `Halos`, by its node key: takes an open request to fetch (`wrong_state` once another took it) |
| `Serve { link, fetcher, asking }` | a halo this network names in `Halos`, landing it on the stream `fetcher` opened. `asking` proves the other network's request row, claimed by `fetcher`, under a header of `link`; the blob must be offered to `link` for that port at that length (`not_found`). A request is served once (`already_exists`) |
| `Received { request }` | the halo that claimed it, once blobs holds the blob here at its length (`not_yet` before) |
| `Failed { request, why }` | the halo that claimed it: the fetch ended without the bytes. Asking again is a new request |
| `Cancel { request }` | the program that asked, while the request is open or claimed |
| `Said { link, role, versions }` | a halo this network names in `Halos`, once the other end took the `Heard` it landed there or refused it `wrong_state` (not ported there) or `stale` (holding a newer proof). `versions` must be what `spoken/<role>` holds now (`wrong_state` otherwise). Writes `said/<link>/<role>`, which the relay compares with `spoken/<role>` to tell a link once per change |
| `Unspoken { link, role }` | a halo this network names in `Halos`, once the other end answered it speaks no `role`: ends the wait `hearing/<link>/<role>` (`not_found` when none waits) |

## Sending
A send commits the packet as this program's state at `commitment_key(link, seq)` (`out/<link>/<seq>`), records its status `Pending`, and tells of it with a `Changed { to, seq, status }` event. The packet names its source (this link), its destination (the link's peer), its sender's account and the name identity holds for it. A packet whose encoding is past `max_packet` of the link's network name is refused `capacity`: that is the node's block size less what a relay frame to that network carries besides the packet (its envelopes, the network's name, a crosspond program id at its longest, the fields of a `DeliverProven` with no low-water proof and the longest op proof). Sequence numbers count from 1 per link.

crosspond asks no one to carry a packet: its halo placement (`crates/halo-extension-crosspond`) reads what is owed on each head, proves it under the newest close, carries it over halo's `crosspond/relay` lane to one of the link's `Relays` that has an address, and lands it there as `DeliverProven` (with a `Header` when the other end holds an older one). It carries the acks it owes back the same way, landed there as `Acked`. A relay with no address is never dialed. A network whose own `Halos` name no address (a halo that dials out only) is one the other end cannot reach, so its placement also fetches, over the stream it opens, the deliveries and acks the other end owes it, proven there, and submits them here.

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
| `Outbound { to, after, limit }` | the packets owed over link `to` after sequence number `after`, in order, at most `limit` (64 if omitted or larger), and `next`, the `after` to go on from while more are owed |
| `Receipts { from, after }` | the receipts kept for link `from` after a sequence number, in order; a receipt whose run has not replied holds no result |
| `Status { to, seq }` | a sent packet's status: `Pending`, `Refused`, `Done` with the other network's result, or `Closed` when its link closed before its ack came back |
| `Ports` | each open port and the links it takes |
| `Home` | this network's id |
| `Linked { name, after, limit }` | the ids of the links whose `Open` or `Join` named the other network so, closed ones too, a page at a time |
| `To { network, after, limit }` | the ids of the links to a network, closed ones too, a page at a time |
| `Relays { after, limit }` | each link's relays, by link after `after`, at most `limit` (64 if none, `MAX_RELAYS_PAGE`), with the link to read on from |
| `Low { to }` | the newest acks' low-water mark kept for packets over link `to`, which a delivery proves |
| `Door` | the door, or none while it is shut |
| `Halos` | this network's own halos, empty for none |
| `Holder` | who beside the vote holds the link ops |
| `Genesis` | this network's genesis as crosspond kept it: name, genesis time and epoch length, the values another network's `Open` of a link here names; none before init, and no epoch length where the founding named none |
| `Introduction` | the outstanding founding invitation, preparation height and discovery state (offered, requested with approval and attempt, or failed with that attempt and reason); none without one or once linked |
| `Offered { after, limit }` | the links the founding offered, each as its anchor, by network id, a page of at most `limit` (64 if omitted or larger) with the network to go on after |
| `Spoken { role }` | the versions `spoken/<role>` holds, as another network proves them, or none |
| `Speaking { role }` | the versions the program bound to `role` names in its code now, or none: what `Spoken` would write |
| `Heard { link, role }` | the versions `link`'s other end proved it speaks in `role`, or none |
| `Offers { link, port, after, limit }` | the blobs offered to `link` for `port`, each with its length, a page of at most `limit` (64 if omitted or larger) |
| `Carriage { request }` | the request: its link, port, blob, length, asking program, told prefix and state (`Open`, `Claimed { key }`, `Received`, `Failed { why }` or `Cancelled`) |
| `Open { after, limit }` | the requests no halo has claimed, a page |
| `Claimed { key, after, limit }` | the requests the halo with node key `key` claimed and has not ended, a page |

## Protocol roles and carrying blobs
A protocol role is a role named `crosspond/<name>`. Its program speaks one protocol: an op and an answer, written in versions, each the sha256 of the record of the `(Op, Answer)` it was written in (the `protocol` crate). The program names the versions it speaks, oldest first, in its code's `ducktape.protocols` section, which programs keeps growing (a change that would leave a protocol role speaking a list that does not begin with the one it speaks now is refused). A packet to a protocol role carries an `Envelope { version, op }`, and the program takes it through its entry (`Program::CROSSPOND`), which checks the op and its answer against that version's record before and after the program runs it. A sender writes in the newest version both ends speak: crosspond keeps `spoken/<role>` for this network and `heard/<link>/<role>` for each link it ports a protocol role to, proven from the other network's `spoken/` row.

What a link speaks is pushed by the network that speaks it, once per change. On each head a halo lands `Spoken` for each protocol role whose row is behind its program's code. A link's relay is due while some `spoken/<role>` differs from `said/<link>/<role>`, what that link was last told: it then proves the row, lands `Heard` on the other network over the relay stream, and records `Said` once that chain took it or refused it as settled (`wrong_state`: the other end ports no such role to this link; `stale`: it holds a newer proof). Any other refusal fails the pass and the row stays due. A role this network newly ports to a link (`Port`, or a link opened with its ports) waits in `hearing/<link>/<role>`; the link's relay is due while one waits, asks the other end's `Spoken` once, and lands `Heard` or, when it speaks none, `Unspoken`; the other end then tells this one when it starts. With nothing changed and nothing waiting, the relay idles.

A packet reaches a protocol role's port from a plain `Send` by any account of the other network (its `via` is `None`) as well as from a `SendFor` of the program bound to that role there, so the receiving program authenticates the sending account itself.

Bytes cross a link only as a blob both ends agreed to: the other end's program offers it for a port, this end's program requests it, once. A halo of this network in `Halos` claims the request, dials the link's relay with a proof of its claimed request row and asks for it; the other end's relay checks it holds the blob, lands `Serve`, which spends the request there, and streams the blob's kind and length, then its bytes in frames of at most a block. The fetching halo puts the bytes with the node's `blobs` call, checks they are the blob asked for by the sha256 id it answers, and lands `Received`; a broken stream, a refusal or other bytes land `Failed`. A request whose relay is not reached stays claimed for the next head. A halo that leaves `Halos` fails what it claimed (`claims/<key>/` names them). No timer ends a request: its asker cancels it.

## The founding introduction

The default pack offers a trust anchor without a relay snapshot. Once the founding knows the team, its vote names the asker and founder and the public node to ask. The relay still has only Lane and Submit. The asker proposes a halo Grants vote with the same grants and targets plus Http through approvals. The founder signs in their own app. Http is a general public Internet permission until revoked, not a grant for one host. A decline, a missing answer or an unapplied vote starts no request.

After checking the signer's frame and the grant, the asker sends `Connect` with that approval number. The placement follows the introduction row and requests only Halos from the configured origin's `/v1/prove`, carrying a cursor while the node answers Before. The chain checks the certificate against the offered network's validators and the row against its signed crosspond root before installing any key and address. The public node is not a trust anchor. The node signing the result must hold this program's slot: a historical proof supplies authenticity, not evidence that a relay just requested it. If the request, proof or landing fails, the placement reports the reason. The asker can explicitly start another attempt under the same approval without another signature. Old completions cannot end a newer attempt. No timer starts one. Opening any link to that network consumes the introduction, so an old reply cannot change a manual link or reopen a closed one. The usual Join and Confirm follow. None of this changes Door.

## This network's id
Networks are named by the digest of their genesis block. At founding, init takes this network's own from its name and genesis time, and keeps the name and time (`genesis`) for its relay's `Join`. Its params, if any, are a `Founding`: this network's epoch length, which consensus keeps and no program reads, kept beside them for the same `Join`, and the links it opens at once (`Anchor`: the other network's id, name, epoch length, the epoch and validators to trust, its halos as the link's `Relays`, and the roles ported to it), each with no peer, so its relay joins there, and the links it only offers, kept as anchors for an explicit `Link` or an approved introduction. Published later, crosspond takes the id as its params and keeps no genesis until its steward sends `Genesis { time, epoch_length }`: the network's genesis time, which must derive the id it holds from its name, and its epoch length. The same rule keeps the genesis at founding. Until then its relay sends no `Join`, and says so in the halo's log.

## Builds
The rules and the light client build only with the `light` feature, which the program's `program/` crate and the placed relay turn on. Without it the crate is crosspond's contract: its `Program` impl with its types and its queries. A view links that and nothing of the light client's commonware crates. A test that runs crosspond's ops on a mock chain turns `light` on in its dev-dependency.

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

## Cards

A card is what a network says of one of its own accounts to a linked one: identity's `HomeCard`
(its name, its picture's blob id, when it changed there and whether it is a person, an agent with
its standing or a program's own account). Cards ride beside packets, never inside them, so a
packet and its ack are the same bytes whether cards ride or not, and a network whose crosspond
reads no cards takes the packets as before.

Each network's crosspond writes the row `reads` (`reads_key`) once it sends or takes anything: the
highest packet shape it reads, `READS_CARDS` (1) for packets with cards. `PeerReads` takes the
other end's row, proven under its crosspond root by the header the link holds or the one the op
carries, into `peer-reads/<link>` (a lower level than the one kept changes nothing);
`Query::PeerReads { link }` answers it. The relay asks the other end's relay for that proof over
a stream opened with `Meta::Reads(<their link>)`, which a relay of a build that reads no cards
ends at once, while the link is non-idle and nothing is kept yet.

`Send`, `SendFor` and `SendAbout` commit beside every packet the row `cards/<link><seq>`
(`cards_key`): the sender's card, then the card of each account of `about` in order, accounts of
other networks and repeats left out, as many as fit beside the packet in one relay frame
(`cards_room`). So the cards are there whenever the other end turns out to read them, however late
its relay learns that. `Query::Cards { to, seq }` answers it; it goes with the packet's ack or a
`Close`. Once the other end proved it reads cards, the relay delivers a run of packets with cards
as `DeliverCarded`, each packet and its cards proven under the same root; a run without cards, or
any run to an end that reads none, goes as `DeliverProven`.

`DeliverCarded` takes packets as `DeliverProven` does, whatever becomes of a picture. Each packet
taken first sends identity `ForeignCard` for every card it carries but its sender's, then issues
its sender with `ForeignCard` when the sender's card rides and `Foreign` otherwise, and runs as the
account that answers. A card naming a picture this network doesn't hold goes to identity without
the picture (identity takes no card whose picture it can't hold) and is kept in
`waiting/<link><account>` until its picture comes; a newer card of the account replaces it, one
whose picture is held removes it, and a `Close` removes a page of them. `Query::Waiting { link,
after, limit }` names each waiting account with the picture its card names.

Pictures cross on their own op, `DeliverPictures { link, pictures }`: each is kept as a blob on the
line `picture/<link><account>` and must be the picture that account's waiting card names
(`invalid_input` otherwise, and for a picture no card waits for); the card then goes to identity
whole. The relay asks the other end once per round which pictures its cards wait for
(`Ask::Waiting`) and lands them, packed into as few frames as fit; a relay that fetches asks for
the pictures its own cards wait for (`Ask::Pictures`). A relay serves a picture only when it is the
one its own identity's card of that account names, and passes over one its node doesn't hold or
that fills more than a frame alone: that card keeps waiting, and no packet waits for it.
