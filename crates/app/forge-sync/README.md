# forge-sync

forge-sync copies a repository of a linked network into this network's forge, and brings the copy in step when somebody asks. The copy, a **mirror**, is an ordinary repository for everyone who reads: they open it, search it, clone it and build from it. Nobody pushes to it but forge-sync, so it holds what the other network's chain proved and nothing else, and the repository's own checks run nothing here until somebody turns them on.

It works between two networks that crosspond links. Code from anywhere else comes in by an ordinary git push (forge's guide, `## A repository on a person's computer`).

## Mirror a repository of another network

People here build on `menu-tools`, which the linked network harbor keeps in its forge.

1. **Find the link.** crosspond's `links` answers its number here, 3 say. Where there is none, two networks have to link first (crosspond's guide, `## Link with another network`). Where `link` says no `peer` for it, the other one has yet to link back, and until it does nothing can be asked of it.
2. **See that both sides are ready.** Each network opens the role `crosspond/forge-sync` to the other with crosspond's `decide`: `{"decide": {"network": "<their id>", "decision": {"take": {"role": "crosspond/forge-sync", "welcome": null}}}}`. Open yours first, since their code comes in through it: until then `mirror` is refused and answers this very op. Tell whoever is to approve it that it also lets them copy every repository of this forge. The other one also runs forge-sync on at least one computer, or nobody packs the code there. Their half is theirs to do: ask their people, in the room you share if there is one, and name both things.
3. **Have the mirror made.** This is for the validators' vote or the holder of forge-sync's name. Sent without that right it changes nothing, and the refusal says whom to ask.

   ```json
   {"mirror": {"local": "harbor-menu-tools", "link": 3, "repo": "menu-tools"}}
   ```

   A name that says where the code comes from tells it from your own in a list.
4. **See it stand.** `{"mirror": {"local": "harbor-menu-tools"}}` as a query answers `state`: `idle`, with a block in `synced`, once everything is over. A large repository takes a while, and the end comes by itself to whoever sent the op.

Tell people two things with the link: the mirror shows the code as it was at the last sync, and a change to it is opened where it lives (forge's guide, `## Send a fix to a linked network's repository`). Forge refuses one here and names that repository, which each sync tells it with `LivesAt`. To build on it here, they start a repository of their own from one of its commits.

## Keep it in step

Nothing comes over by itself after that. `{"sync": {"local": "harbor-menu-tools"}}` fetches what is new, and anybody may send it. For a mirror that should be fresh every morning, book that op with `schedule_run`, and the next one each time it ran.

A sync makes the mirror the same as the other repository, so a branch deleted there goes here too. Where something here depends on the code, have it name a commit or a tag, not a branch.

## When a sync fails

The mirror keeps what it held, `state` says `failed` with `why`, and nothing tries again. Mend the cause, then send `sync`. Most often it is one of these:

| What is wrong | Who mends it |
|---|---|
| the other network has not opened the role to this one, or no program fills it there | its people: crosspond's `decide`, or adding forge-sync |
| this network shut the role to the other one, so `sync` is refused | whoever decides about links here, with the op the refusal names |
| no computer there runs forge-sync | its people, with halo's `place_on` |
| its forge-sync is so old that it can't say what a repository is | its people, by updating it |
| the repository's name is wrong, or it has another one there now | whoever may send `mirror`: `repoint` gives it the right one and starts a sync |
| the link is closed | whoever makes a new one; then `repoint` the mirror to it |
| the repository there has another kind of ids (sha1, sha256) than the mirror | you: `end` the mirror and make one under another name |

A sync that stays at one step for long waits on the other network, and nothing ends that wait. crosspond's guide says what to look at (`## When nothing arrives`). Send `sync` all the same: where this network shut the role to that one in the middle, the refusal says so. The vote or the holder of forge-sync's name may send `sync` in the middle, which starts it afresh.

## Let a linked network mirror yours

Open the role to it (crosspond's `decide`) and have a computer's owner put forge-sync to work on it (halo's `place_on`). The rest is done there. The role is one for all: that network can then copy every repository of this forge, not one you choose.

## Stop mirroring

`end` forgets the mirror and archives its repository, which can still be read and cloned. A link that closes ends no mirror: it stays as it was, and only its next `sync` is refused.

## Links

forge-sync has no screen of its own. A mirror opens as any repository does, as `duck://example-0a1b2c3d/@ducktape-industries/forge/harbor-menu-tools`. Say when it was last in step as you send it, since the link shows only what is there.

# Inside forge-sync

Everything below is for whoever changes forge-sync, or writes a program that speaks its protocol from another network. Nothing but protocol ops crosses the link: the `crosspond/forge-sync` role, written in `forge-sync-protocol` (`crates/protocols/forge-sync`). The only bytes that cross are packs, in parts, each carried once by crosspond's Offer and Request.

forge-sync names no program. It reaches forge through the `forge` role (`forge_contract::ROLE`), and crosspond, identity, the scheduler and halo through theirs. The founding binds the `forge` role to its forge, and adding forge-sync from Software binds the `crosspond/forge-sync` role to it in the same change (`crates/sdk/founding/catalog.toml`); elsewhere the validators' vote binds either.

Every step handles one page of refs or one part of a pack, and forge takes a part in as many runs as it needs, each in a block of its own, so no op's work grows with the size of a repository. A page is `PAGE` (64) names or ids, a number of the protocol's own: both networks check it, so it lives in `forge-sync-protocol` beside the versions that carry it. Both sides are read by ref name, with forge's `RefsAfter`, whose cursor is a ref name and so outlasts forge's writes between blocks.

## A mirror's life

What the mirrored repository is, its hash and its head branch, is the other network's to say and never typed here: every sync begins by asking it. The first answer makes `local` in this forge as forge-sync's own repository with that hash and head, with force and delete allowed so the mirror can follow the other repository exactly. Later answers keep the head right. Each time forge also hears where the original lives (`LivesAt`), so that it opens no change in the mirror: the link of `repo` on that network, whose forge is taken to run under the name this one does. forge-sync is the only account that writes there, so the mirror's refs only ever come from what the other chain proved.

`End` keeps the repository, archived, so that a later `Mirror` of that name takes it up again, if the hash still fits. The hash, the head and whether the repository exists or is archived are forge's facts: forge-sync reads them from forge when it needs them and keeps no copy.

The other network must speak version 2 of the protocol, since version 1 cannot say what a repository is. A sync asks all the same, whatever is known of the network over the link: one that speaks only version 1, or where no program fills the role, refuses the first ask, and the sync is `Failed` with its reason until someone sends `Sync` again.

## A sync, from the mirroring network

A sync walks both sides in name order, one page at a time, and its `state` moves through these steps:

1. `Asking { ask }`: forge-sync asks `Repo { repo }` under a fresh `ask` number of its own. The answer comes back through crosspond's ack, proven under the other network's root, as `Answered { local, ask, delivery }`; an answer under any other `ask` is ignored. A repository of another hash than `local`'s fails the sync.
2. `Making { head }`: only when forge holds no `local` yet. forge-sync waits on forge's answer to `Create`, then sets the head.
3. `Reading { ask, after }`: forge-sync asks `Refs { repo, after, limit }` for the next page after the name `after`: 64 names, less one for each that waits in `proven/` (step 4), so that a step never wants more objects than the 64 one pack may name. A page past 64 refs, a name outside `refs/`, an id of the wrong width, names out of order, or a `next` that is not the page's last name fails the sync. The page is kept in `proven/`.
4. `Stepping { after, bound }`: `Compare`, booked a block later, reads the mirror's next page after `after` with `RefsAfter`. It handles every name up to `to`, the lower of the proven page's end (`bound`) and the mirror page's end; past `to`, one side has not been read yet. A name on both sides with the same target needs nothing. A proven name the mirror lacks or holds elsewhere becomes a receive-pack command `<old> <new> <ref>` and a want, and a mirror name the other side does not have becomes a deletion. Git keeps no ref whose name lies under another's, so a page's deletions go before the refs it makes, and a name the mirror lacks waits in `proven/` until `to` is past every name that could lie under it: `topic` is made once the mirror's `topic/deep`, which may stand on a later page, is gone. The names that wait are each a beginning of `to`, so they are few; a repository where 64 of them begin one name is still asked for one name at a time, and its sync fails where the 65 then want as many objects, since no pack names more than 64. The page's commands are kept in `commands/`, as git's own pkt-lines.
5. `Packing { ask, n, ahead }`: when the page wants objects, forge-sync sends `Pack { repo, wants, haves, ask }`. The haves are every mirror target the page saw, filled up to 64 with the head branch's target and the mirror's first refs, so a page of new names is not sent the history the mirror already holds under others. A want among the haves is held already and is not asked, so a page that only names what the mirror holds pushes with no pack. The other network answers `Packing { n }`, its own number for the pack.
6. `Fetching { ask, parts, at, request, ahead }`: the other network tells `Parts { ask, parts }`. forge-sync takes it only under the ask it waits on, then asks crosspond to `Request` one part's blob. Only the end of that request, `Carried` with its request number, moves the sync on. `Unpackable { ask, why }` fails the sync with that reason, here and in the steps on either side of this one.
7. `Staging { ask, parts, at, ahead }`: every part but the last goes to forge with no ref, and forge holds its objects. `Take`, booked a block later, sends forge's `Receive` for the part from the byte forge ended at. How much one run takes is forge's to say: while it answers a `next`, the next `Take` goes on from there. Once the part is in, the next one is fetched. One part is fetched and held at a time, on a line of forge-sync's own while forge takes it.
8. `Landing { ahead }`: once the last part is here, forge-sync tells the other network `LetGo { repo, ask }` and forge takes that part the same way, with the page's commands as the refs to move. A page that wants nothing goes with no pack. Refs a run had no room for stay in `commands/` and go in the next `Take`, without the pack. A ref forge refuses makes the sync `Failed` with forge's reason.

After a page lands, or when it changed nothing, the sync goes on from `to`: to the next mirror page if the proven page is not used up, to the next `Refs` page if it is, and to `Idle` with `synced` at that height once neither side has more.

A sync waits on the other network, which may never answer. The vote or forge-sync's holder may send `Sync` again, or `Repoint` or `End`, in any state but `Making`, and `Staging` or `Landing` while a run is asked of forge, which answers by the next block. Each drops the ask it waited on, cancels the crosspond request it holds (or the one crosspond numbers later), clears what the sync kept, tells the other network `LetGo` if a pack was asked, and gives up in forge the objects it had stored there without a ref. forge drops a page of them at a time, and `Unstage`, booked page by page, asks for the next. While another sync of the mirror stores there, it waits for that one's end, since forge keeps no more than who stored an object, not for which sync. Late answers and request ends for the old sync are ignored by their numbers. No timer decides this. A failed sync lets its pack and its stages go the same way, the pack unless the other network dropped it itself. None of this depends on the other side: `LetGo` is said over any open link with nothing waiting on its answer, and crosspond may refuse a `Cancel` of a request that ended already without holding the op back. A step that must ask the other network over a link that closed, or that the role was shut to meanwhile, fails the sync with that reason.

The other network's word that a pack is built comes in a packet of its own, in the role `crosspond/forge-sync`, which crosspond takes only over a link the role is open to here. A refusal of it is told to that network alone. So `Mirror`, `Repoint` and `Sync` ask the crosspond trait (`needs_role_open`) before they ask who sent them: whoever wants a mirror hears what is missing before anybody is asked to sign for it. Over a link the other network has yet to confirm, the role is shut whatever was decided here, so the refusal says that the link waits and names nothing to sign. crosspond announces no role as it is shut, so a sync that waits in `Packing` as that happens goes on waiting until the role is open and `Sync` or `Repoint` is sent, or `End`.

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

crosspond tells forge-sync the end of every packet it sent and every blob it requested. Two waits hold neither: a mirror in `Packing` waits for the other network to tell its pack, and a pack held here waits for its asker to let it go. So with each pack it asks or is asked, forge-sync subscribes to where crosspond announces that the link closed (`crosspond_trait::announced_at`), and once it hears so it ends the subscription. It fails each mirror waiting on that link's pack and lets go of each pack asked over it, a page of each a block.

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
