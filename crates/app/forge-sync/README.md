# forge-sync

forge-sync keeps a mirror of a repository that a linked network's forge holds, in this network's forge. It also answers the networks that mirror this forge's repositories. Nothing but protocol ops crosses the link: the `crosspond/forge-sync` role, written in `forge-sync-protocol` (`crates/protocols/forge-sync`). The only bytes that cross are packs, each carried once by crosspond's Offer and Request.

forge-sync names no program. It reaches forge through the `forge` role (`forge_contract::ROLE`), and crosspond, identity, the scheduler and halo through theirs. A network that runs forge-sync binds the `forge` role to its forge and the `crosspond/forge-sync` role to forge-sync, by the validators' vote. It then ports that role to each link it syncs over.

Every step handles one page of refs, at most crosspond's `MAX_PAGE` (64), so no op's work grows with the size of a repository. Both sides are read by ref name, with forge's `RefsAfter`, whose cursor is a ref name and so outlasts forge's writes between blocks.

## A sync, from the mirroring network

`Mirror { local, link, repo, hash }` is sent by the vote or by the holder of forge-sync's name. forge-sync creates `local` in this forge as its own repository, with force and delete allowed so the mirror can follow the other repository exactly. It is the only account that writes there, so the mirror's refs only ever come from what the other chain proved.

Anyone may send `Sync { local }` while the mirror is idle or failed. A sync walks both sides in name order, one page at a time, and its `state` moves through these steps:

1. `Reading { ask, after }`: forge-sync asks `Refs { repo, after, limit }` for the next page after the name `after`, under a fresh `ask` number of its own. The answer comes back through crosspond's ack, proven under the other network's root, as `Answered { local, ask, delivery }`; an answer under any other `ask` is ignored. A page past 64 refs, a name outside `refs/`, an id of the wrong width, names out of order, or a `next` that is not the page's last name fails the sync. The page is kept in `proven/`.
2. `Stepping { after, bound }`: `Compare`, booked a block later, reads the mirror's next page after `after` with `RefsAfter`. It handles every name up to `to`, the lower of the proven page's end (`bound`) and the mirror page's end; past `to`, one side has not been read yet. A name on both sides with the same target needs nothing. A proven name the mirror lacks or holds elsewhere becomes a receive-pack command `<old> <new> <ref>` and a want, and a mirror name the other side does not have becomes a deletion. Every mirror target seen is a have. The page's commands are kept in `commands/`.
3. `Packing { ask, n, ahead }`: when the page wants objects, forge-sync sends `Pack { repo, wants, haves, ask }` under a fresh ask. The other network answers `Packing { n }`, its own number for the pack.
4. `Fetching { pack, request, ahead }`: the other network tells `Packed { ask, pack }`. forge-sync takes it only under the ask it waits on, then asks crosspond to `Request` the blob once. `Unpackable { ask, why }` fails the sync with that reason. Only the end of the sync's own request, `Carried` with its request number, moves it on.
5. `Landing { ahead }`: forge-sync pushes the page's commands to `local`, with the pack when there is one. forge's report decides: every ref `ok` moves on; anything else is `Failed` with forge's lines.

After a page lands, or when it changed nothing, the sync goes on from `to`: to the next mirror page if the proven page is not used up, to the next `Refs` page if it is, and to `Idle` with `synced` at that height once neither side has more.

A sync waits on the other network, which may never answer. The vote or forge-sync's holder may send `Sync` again in any state but `Landing` (forge answers a push in the next block): it drops the ask it waited on, cancels the crosspond request it holds (or the one crosspond numbers later), clears a page of what the sync kept, and starts over under a fresh ask. Late answers and request ends for the old sync are ignored by their numbers. No timer decides this.

## A pack, on the forge being mirrored

`Refs` answers forge's `RefsAfter` a page at a time, its `after` and `next` being ref names.

`Pack` names a repository forge holds, at most 64 wants and 64 haves. Each link has one live pack per repository: a new one lets the last go first, withdrawing its offer and releasing its hold if it was built, and deleting its row. So a linked network cannot grow this forge's state or its halo's work by asking more. forge-sync's halo code (`crates/halo-extension-forge-sync/halo`) builds each open pack on the next head, on a node forge-sync is placed on. It builds from forge's declared queries only. `Closure` lists the objects the wants reach less those the haves reach, a page at a time. `Entries` says how forge stores each object: a packed entry goes into the pack as stored, and each delta base it names is asked again until none is new. A loose object is read from the node's blob. gitcore writes the pack, which the node puts as a blob of kind `pack`, and then it submits `Built { n, pack }`. If any step fails, it submits `Unpackable { n, why }` instead, which tells the asker and deletes the row. Only a node forge-sync is placed on may send either op.

On `Built`, forge-sync holds the blob under line `pack/<n>/`, offers it to that link alone with crosspond `Offer`, and tells `Packed` under the asker's number.

## What it keeps

| Table | Key | Holds |
|---|---|---|
| `mirrors/` | local name | each mirror: link, repository, hash, sync state, last synced height |
| `proven/` | (local, ref) | the proven page the running sync has yet to handle, at most 64 rows |
| `commands/` | local name | the receive-pack commands of the page in flight |
| `next_ask`, `waiting/` | (link, ask) | the pack this network waits on, by its own number |
| `pending/` | message seq | the crosspond Request or forge Push whose reply forge-sync waits on |
| `next_pack`, `packs/`, `open/` | pack number | each link's live pack of a repository, and which are still to build |
| `live/` | (link, repository) | the number of that link's live pack |

## Not covered

The mirror is read-only. A linked network writing to this forge is a different protocol in the other direction. The pack builder holds a whole pack in memory on the node.
