# forge-sync

forge-sync keeps a mirror of a repository that a linked network's forge holds, in this network's forge. It also answers the networks that mirror this forge's repositories. Nothing but protocol ops crosses the link: the `crosspond/forge-sync` role, written in `forge-sync-protocol` (`crates/protocols/forge-sync`). The only bytes that cross are packs, in parts, each carried once by crosspond's Offer and Request.

forge-sync names no program. It reaches forge through the `forge` role (`forge_contract::ROLE`), and crosspond, identity, the scheduler and halo through theirs. The founding binds the `forge` role to its forge, and adding forge-sync from Software binds the `crosspond/forge-sync` role to it in the same change (`crates/sdk/founding/catalog.toml`); a network founded before that binds either by the validators' vote. It then ports that role to each link it syncs over.

Every step handles one page of refs or one part of a pack, and forge takes a part in as many runs as it needs, each in a block of its own, so no op's work grows with the size of a repository. A page is `PAGE` (64) names or ids, a number of the protocol's own: both networks check it, so it lives in `forge-sync-protocol` beside the versions that carry it. Both sides are read by ref name, with forge's `RefsAfter`, whose cursor is a ref name and so outlasts forge's writes between blocks.

## A mirror's life

`Mirror { local, link, repo }` is sent by the vote or by the holder of forge-sync's name, and starts the first sync. What the repository is, its hash and its head branch, is the other network's to say and never typed here: every sync begins by asking it. The first answer makes `local` in this forge as forge-sync's own repository with that hash and head, with force and delete allowed so the mirror can follow the other repository exactly. Later answers keep the head right. No sync after the first starts by itself: a mirror stands where its last sync left it (`synced`) until someone sends `Sync`. forge-sync is the only account that writes there, so the mirror's refs only ever come from what the other chain proved.

`Repoint { local, link, repo }` gives a mirror another link or another repository and syncs from there. `End { local }` forgets the mirror and archives its repository; a later `Mirror` of that name takes the repository up again, if the hash still fits. The hash, the head and whether the repository exists or is archived are forge's facts: forge-sync reads them from forge when it needs them and keeps no copy.

The other network must speak version 2 of the protocol, since version 1 cannot say what a repository is. A sync asks all the same, whatever is known of the network over the link: one that speaks only version 1, or where no program fills the role, refuses the first ask, and the sync is `Failed` with its reason until someone sends `Sync` again. The network that holds the repository runs forge-sync on at least one node (halo's `PlaceOn`), or no pack is built there and the sync fails, saying so.

## A sync, from the mirroring network

Any account, or a node an account claimed, may send `Sync { local }` while the mirror is idle or failed. A sync walks both sides in name order, one page at a time, and its `state` moves through these steps:

1. `Asking { ask }`: forge-sync asks `Repo { repo }` under a fresh `ask` number of its own. The answer comes back through crosspond's ack, proven under the other network's root, as `Answered { local, ask, delivery }`; an answer under any other `ask` is ignored. A repository of another hash than `local`'s fails the sync.
2. `Making { head }`: only when forge holds no `local` yet. forge-sync waits on forge's answer to `Create`, then sets the head.
3. `Reading { ask, after }`: forge-sync asks `Refs { repo, after, limit }` for the next page after the name `after`: 64 names, less one for each that waits in `proven/` (step 4), so that a step never wants more objects than the 64 one pack may name. A page past 64 refs, a name outside `refs/`, an id of the wrong width, names out of order, or a `next` that is not the page's last name fails the sync. The page is kept in `proven/`.
4. `Stepping { after, bound }`: `Compare`, booked a block later, reads the mirror's next page after `after` with `RefsAfter`. It handles every name up to `to`, the lower of the proven page's end (`bound`) and the mirror page's end; past `to`, one side has not been read yet. A name on both sides with the same target needs nothing. A proven name the mirror lacks or holds elsewhere becomes a receive-pack command `<old> <new> <ref>` and a want, and a mirror name the other side does not have becomes a deletion. Git keeps no ref whose name lies under another's, so a page's deletions go before the refs it makes, and a name the mirror lacks waits in `proven/` until `to` is past every name that could lie under it: `topic` is made once the mirror's `topic/deep`, which may stand on a later page, is gone. The names that wait are each a beginning of `to`, so they are few; a repository where 64 of them begin one name is still asked for one name at a time, and its sync fails where the 65 then want as many objects, since no pack names more than 64. The page's commands are kept in `commands/`, as git's own pkt-lines.
5. `Packing { ask, n, ahead }`: when the page wants objects, forge-sync sends `Pack { repo, wants, haves, ask }`. The haves are every mirror target the page saw, filled up to 64 with the head branch's target and the mirror's first refs, so a page of new names is not sent the history the mirror already holds under others. A want among the haves is held already and is not asked, so a page that only names what the mirror holds pushes with no pack. The other network answers `Packing { n }`, its own number for the pack.
6. `Fetching { ask, parts, at, request, ahead }`: the other network tells `Parts { ask, parts }`. forge-sync takes it only under the ask it waits on, then asks crosspond to `Request` one part's blob. Only the end of that request, `Carried` with its request number, moves the sync on. `Unpackable { ask, why }` fails the sync with that reason, here and in the steps on either side of this one.
7. `Staging { ask, parts, at, ahead }`: every part but the last goes to forge with no ref, and forge holds its objects. `Take`, booked a block later, sends forge's `Receive` for the part from the byte forge ended at. How much one run takes is forge's to say: while it answers a `next`, the next `Take` goes on from there. Once the part is in, the next one is fetched. One part is fetched and held at a time, on a line of forge-sync's own while forge takes it.
8. `Landing { ahead }`: once the last part is here, forge-sync tells the other network `LetGo { repo, ask }` and forge takes that part the same way, with the page's commands as the refs to move. A page that wants nothing goes with no pack. Refs a run had no room for stay in `commands/` and go in the next `Take`, without the pack. A ref forge refuses makes the sync `Failed` with forge's reason.

After a page lands, or when it changed nothing, the sync goes on from `to`: to the next mirror page if the proven page is not used up, to the next `Refs` page if it is, and to `Idle` with `synced` at that height once neither side has more.

A sync waits on the other network, which may never answer. The vote or forge-sync's holder may send `Sync` again, or `Repoint` or `End`, in any state but `Making`, and `Staging` or `Landing` while a run is asked of forge, which answers by the next block. Each drops the ask it waited on, cancels the crosspond request it holds (or the one crosspond numbers later), clears what the sync kept, tells the other network `LetGo` if a pack was asked, and gives up in forge the objects it had stored there without a ref. forge drops a page of them at a time, and `Unstage`, booked page by page, asks for the next. While another sync of the mirror stores there, it waits for that one's end, since forge keeps no more than who stored an object, not for which sync. Late answers and request ends for the old sync are ignored by their numbers. No timer decides this. A failed sync lets its pack and its stages go the same way, the pack unless the other network dropped it itself. None of this depends on the other side: `LetGo` is said over any open link with nothing waiting on its answer, and crosspond may refuse a `Cancel` of a request that ended already without holding the op back. A step that must ask the other network over a link that closed fails the sync with that reason.

`Mirror`, `Repoint` and `Sync` answer as a sync starts and end as it does: in step, failed with why, or
stopped for a newer one or by the mirror's end.

## A pack, on the forge being mirrored

Every message between two forges is taken only from the forge-sync of the network that sends it, never from an account there by itself. A link whose port is open may copy any repository here, as everyone on this network may.

`Repo` answers a repository's hash and head, and `Refs` answers forge's `RefsAfter` a page at a time, its `after` and `next` being ref names.

`Pack` names a repository forge holds, at most 64 wants and 64 haves. It is refused while forge-sync is placed on no node, since nothing would build it. Each link has one live pack per repository. A new ask takes the last one's place, whose asker is told `Unpackable`. So a linked network cannot grow this forge's state or its halo's work by asking more, and every ask it was answered `Packing` gets an end.

A pack's `state` is `Open`, then `Begun { node, parts }`, then `Built { parts }`. forge-sync's halo code (`crates/halo-extension-forge-sync/halo`) moves it, on a node forge-sync is placed on:

- `Begin { n }` takes an open pack for the node that sends it. A pack begun by a node forge-sync is placed on no more may be begun again, which releases the parts it held.
- `Part { n, part }` adds one part, a blob of kind `pack` the node has put. forge-sync holds it on a line of its own, `pack/<n>/<i>`, so the node ends its own custody of the bundle at once.
- `Built { n }` offers every part to that link alone with crosspond `Offer`, and tells `Parts` under the asker's number. If the link closed by now, the pack is let go instead.
- `Unpackable { n, why }` tells the asker and lets the pack go. A node sends it when a step fails, and for a pack it began that no run of it builds any more: it restarted, or the run ended refused.

Rows start the halo code, never each block. It follows the open packs, and halo's rows of the nodes forge-sync is placed on, so a pack a node began and left behind is begun again once that node's placement goes.

The halo builds from forge's declared queries only. `Closure` lists the objects the wants reach less those the haves reach. `Reaches` says what each one names and its delta base, for the first of the objects asked where one question reads no more, and the halo asks again for the rest; that gives an order where each object comes after all it needs; forge admits an object only when everything it names is held, so the parts are filled in that order, each up to 16 MiB as git-remote-duck's are. Two objects need each other when one names the other and is its delta base, as a commit stored on a newer one does; there the delta gives way. `Entries` says how forge stores each object: an entry goes out as stored when the base of its delta went out before it, and otherwise whole, so a part never rests on an object the asker may lack. A loose object is read from the node's blob.

A pack is let go when its asker says `LetGo`, when a newer ask takes its place, or when it cannot be built: its offers are withdrawn, its holds released and its row deleted. Two live packs of one link may name the same blob, so `offered/` keeps which pack offers which blob, and an offer is withdrawn only with the last pack that names it.

A network that crosspond has heard only version 1 from, or that asked in version 1 before crosspond heard any, is still answered. Its packs are built as one blob, `whole`, and told with `Packed`. It has no `LetGo`, so its last pack of each repository stays until its next ask.

## When a link closes

crosspond tells forge-sync the end of every packet it sent and every blob it requested. Two waits hold neither: a mirror in `Packing` waits for the other network to tell its pack, and a pack held here waits for its asker to let it go. So with each pack it asks or is asked, forge-sync names crosspond an op with `Watch`, `Closed { link }`, which crosspond sends once as the link closes. It fails each mirror waiting on that link's pack and lets go of each pack asked over it, a page of each a block. Any account, or a node an account claimed, may send it for a link that is closed.

## What it keeps

| Table | Key | Holds |
|---|---|---|
| `mirror/` | local name | each mirror: link, repository, sync state, last synced height |
| `proven/` | (local, ref) | the proven page the running sync has yet to handle, the names of earlier pages that wait among it: at most 64 rows, or one more where 64 wait |
| `commands/` | local name | the receive-pack commands of the page in flight |
| `taking/` | local name | the part forge takes, the byte its next run goes on from, and whether forge is asked now |
| `unstaging/` | local name | the mirrors whose ended sync still has objects to give up in forge |
| `next_ask`, `waiting/` | (link, ask) | the pack this network waits on, by its own number |
| `pending/` | message seq | the crosspond Request or forge Create, Receive or Unstage whose reply forge-sync waits on |
| `next_pack`, `pack/`, `open/` | pack number | each link's live pack of a repository, and which are still to build |
| `live/` | (link, repository) | the number of that link's live pack |
| `offered/` | (link, blob, pack number) | which live packs offer a blob to a link |

## What a network sets for it

The halo code signs `Release` to the blobs program, so forge-sync's row in halo's grants names `blobs` as a target beside `submit`.

## Not covered

The mirror is read-only. A linked network writing to this forge is a different protocol in the other direction. One object larger than a part goes alone in a part of its own size. A node lost between putting a part and releasing it keeps that one part in its custody. A pack accepted while forge-sync was placed waits open if every node leaves before one begins it, until its asker lets it go.
