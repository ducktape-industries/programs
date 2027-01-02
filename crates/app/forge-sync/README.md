# forge-sync

forge-sync copies a repository of a linked network into this network's forge, and brings the copy in step when somebody asks. The copy, a **mirror**, is an ordinary repository for everyone who reads: they open it, search it, clone it and build from it. Nobody pushes to it but forge-sync, so it holds what the other network's chain proved and nothing else, and the repository's own checks run nothing here until somebody turns them on.

It works between two networks that crosspond links. Code from anywhere else comes in by an ordinary git push (forge's guide, `## A repository on a person's computer`).

## Mirror a repository of another network

People here build on `menu-tools`, which the linked network harbor keeps in its forge.

1. **Find the link.** crosspond's `links` answers its number here, 3 say. Where there is none, two networks have to link first (crosspond's guide, `## Link with another network`). Where `link` says no `peer` for it, the other one has yet to link back, and until it does nothing can be asked of it.
2. **See that both sides are ready.** Each network lets the other use the role `crosspond/forge-sync` (crosspond's guide, `## What each side can do over a link`). Open yours first, since their code comes in through it: until then `mirror` is refused and says so. It gives them nothing of yours: they may copy a repository only once somebody here picked it for them ("Let a linked network mirror yours", below). Their half is theirs to do. They open the role, pick which repositories yours may copy, and run forge-sync on at least one computer, or nobody packs the code there. Where the repository you want isn't picked yet, the first sync fails and says so, and by that same ask their people are asked for it, if somebody there named your network. So say in the room you share, if there is one, what you want it for, and send `sync` once they said yes.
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

## Copy the newest state of a repository

People here want to read how an app of harbor's is made and build on it, and have no use for what it looked like before. `copy` makes a mirror of one branch alone, the one harbor calls its head, which begins with what that branch stands at now. Nothing of what was changed there before is in it, so it is much smaller than a mirror and is here sooner.

```json
{"copy": {"network": "<its id>", "repo": "menu-tools", "local": "harbor-menu-tools"}}
```

It names the network and not a link to it, so it can be sent before there is one and begins as soon as one is open: one vote with crosspond's `reach` and its `decide` for the role `crosspond/forge-sync` links the two networks and begins the copy. It is for the validators' vote or the holder of forge-sync's name. `{"copied": {"network": "<its id>", "repo": "menu-tools"}}` as a query says how it stands. Each `sync` then brings what was changed since, commit by commit. Where a branch begun before the copy is merged later, its older commits stay out.

`end_copy` ends it, before there is a link too. For every branch and tag with the whole history, use `mirror`.

Somebody who can decide this by a press gets the link of the switch for it, which a page shows in its place (Links, below).

## When a sync fails

The mirror keeps what it held, `state` says `failed` with `why`, and nothing tries again. Mend the cause, then send `sync`. Most often it is one of these:

| What is wrong | Who mends it |
|---|---|
| the other network has not opened the role to this one, or no program fills it there | its people: crosspond's `accept`, or adding forge-sync |
| the other network doesn't share that repository with this one, or has none of that name, which it answers alike | its people: they were asked for it if they have it, and once they share it you send `sync` |
| this network shut the role to the other one, so `sync` is refused | whoever decides about links here, with the op the refusal names |
| no computer there runs forge-sync | its people, with halo's `place_within` |
| its forge-sync is so old that it can't say what a repository is, or for a copy that it can't send one without its history | its people, by updating it |
| the repository's name is wrong, or it has another one there now | whoever may send `mirror`: `repoint` gives it the right one and starts a sync |
| the link is closed | whoever makes a new one; then `repoint` the mirror to it |
| the repository there has another kind of ids (sha1, sha256) than the mirror | you: `end` the mirror and make one under another name |

A sync that stays at one step for long waits on the other network, and nothing ends that wait. crosspond's guide says what to look at (`## When nothing arrives`). Send `sync` all the same: where this network shut the role to that one in the middle, the refusal says so. The vote or the holder of forge-sync's name may send `sync` in the middle, which starts it afresh.

## Let a linked network mirror yours

Let it use the role `crosspond/forge-sync` here (crosspond's `accept`) and have a computer's owner put forge-sync to work on it (halo's `place_within`). That alone shares nothing. Then whoever holds this network's links (crosspond's `Holder`), or the validators' vote, picks what it may copy, by that network's id:

```json
{"share": {"network": "<its id>", "repos": {"these": ["menu-tools"]}, "asked": null}}
```

This is the whole list, so read `{"sharing": {"network": "<its id>"}}` first and keep what stands in it. `"all"` in place of the names gives every repository there is and each one made later, so take it only for a network that may have all your code. A copy can't be taken back: a shorter list, or the role shut to it, ends only what it would get from then on. Tell whoever decides so.

A network that asks for a repository it may not copy is told that this one shares none of that name with it, whether there is one or not. Where there is, the wish stands in `sharing` as `wish`, one a network at a time, and where somebody here named that network its holders of links are asked, by a request like any other. For one that only came in through an open door nobody's phone rings: its wish stands on its page of the Crosspond screen. The yes is a `share` that adds the repository, the no a `decline` with the wish's number, after which nothing more it asks for reaches anybody until `share` is sent for it.

## Let every linked network copy a branch

Code that anybody may have is published instead, so that no network has to be picked:

```json
{"publish": {"repo": "menu-tools", "branch": "main"}}
```

Every network the role is open to may then copy that branch as it stands (`copy`, above) and what is pushed to it later. It gets no other branch or tag and nothing from before its copy began: a network that should have those is given the repository with `share`. `published` lists what is published, and `branch` null ends it, which takes back no copy. What is pushed to that branch goes out with it, so publish only one that nobody pushes a secret to. The same people decide it as `share`.

## Stop mirroring

`end` forgets the mirror and archives its repository, which can still be read and cloned. A link that closes ends no mirror: it stays as it was, and only its next `sync` is refused.

## Links

The switch for a copy of a repository is `duck://example-0a1b2c3d/@ducktape-industries/forge-sync/code/<the other network's id>/https/<its public node>/<its name there>`. A page shows it in its place, as a card that says how the copy stands. Its buttons send what `link_actions` answers for that link, and `link_previews` its name. It works for a network this one was offered as it was founded, or one it has a link to.

A mirror, and a copy, opens as any repository does, as `duck://example-0a1b2c3d/@ducktape-industries/forge/harbor-menu-tools`. Say when it was last in step as you send it, since the link shows only what is there.

# Inside forge-sync

Everything below is for whoever changes forge-sync, or writes a program that speaks its protocol from another network. Nothing but protocol ops crosses the link: the `crosspond/forge-sync` role, written in `forge-sync-protocol` (`crates/protocols/forge-sync`). The only bytes that cross are packs, in parts, each carried once by crosspond's Offer and Request.

forge-sync names no program. It reaches forge through the `forge` role (`forge_contract::ROLE`), and crosspond, identity, the scheduler and halo through theirs. The founding binds `forge` to its forge and `crosspond/forge-sync` to forge-sync. On an older network without forge-sync, adding it from Software binds its role in the same change; elsewhere the validators' vote binds either.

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
5. `Packing { ask, n, ahead }`: when the page wants objects, forge-sync asks a pack of them: `PackRefs { repo, refs, haves, ask }`, the names of the refs it sets, where the other network reads version 3 of the protocol, and else `Pack { repo, wants, haves, ask }`, the ids they stand at. The haves are every mirror target the page saw, filled up to 64 with the head branch's target and the mirror's first refs, so a page of new names is not sent the history the mirror already holds under others. A want among the haves is held already and is not asked, so a page that only names what the mirror holds pushes with no pack. A copy asks `PackNewest` instead ("A copy", below). The other network answers `Pack` with `Packing { n }`, its own number for the pack, and `PackRefs` with `PackingRefs { n, refs }`, which also says what each ref stands at in it. A ref that moved since its page was read is set to that, one that is gone is left for the next sync, and where nothing is left to set the pack is let go and the sync goes on.
6. `Fetching { ask, parts, at, request, ahead }`: the other network tells `Parts { ask, parts }`. forge-sync takes it only under the ask it waits on, then asks crosspond to `Request` one part's blob. Only the end of that request, `Carried` with its request number, moves the sync on. `Unpackable { ask, why }` fails the sync with that reason, here and in the steps on either side of this one.
7. `Staging { ask, parts, at, ahead }`: every part but the last goes to forge with no ref, and forge holds its objects. `Take`, booked a block later, sends forge's `Receive` for the part from the byte forge ended at. How much one run takes is forge's to say: while it answers a `next`, the next `Take` goes on from there. Once the part is in, the next one is fetched. One part is fetched and held at a time, on a line of forge-sync's own while forge takes it.
8. `Landing { ahead }`: once the last part is here, forge-sync tells the other network `LetGo { repo, ask }` and forge takes that part the same way, with the page's commands as the refs to move. A page that wants nothing goes with no pack. Refs a run had no room for stay in `commands/` and go in the next `Take`, without the pack. A ref forge refuses makes the sync `Failed` with forge's reason.

After a page lands, or when it changed nothing, the sync goes on from `to`: to the next mirror page if the proven page is not used up, to the next `Refs` page if it is, and to `Idle` with `synced` at that height once neither side has more.

A sync waits on the other network, which may never answer. The vote or forge-sync's holder may send `Sync` again, or `Repoint` or `End`, in any state but `Making`, and `Staging` or `Landing` while a run is asked of forge, which answers by the next block. Each drops the ask it waited on, cancels the crosspond request it holds (or the one crosspond numbers later), clears what the sync kept, tells the other network `LetGo` if a pack was asked, and gives up in forge the objects it had stored there without a ref. forge drops a page of them at a time, and `Unstage`, booked page by page, asks for the next. While another sync of the mirror stores there, it waits for that one's end, since forge keeps no more than who stored an object, not for which sync. Late answers and request ends for the old sync are ignored by their numbers. No timer decides this. A failed sync lets its pack and its stages go the same way, the pack unless the other network dropped it itself. None of this depends on the other side: `LetGo` is said over any open link with nothing waiting on its answer, and crosspond may refuse a `Cancel` of a request that ended already without holding the op back. A step that must ask the other network over a link that closed, or that the role was shut to meanwhile, fails the sync with that reason.

The other network's word that a pack is built comes in a packet of its own, in the role `crosspond/forge-sync`, which crosspond takes only over a link the role is open to here. A refusal of it is told to that network alone. So `Mirror`, `Repoint` and `Sync` ask the crosspond trait (`needs_role_open`) before they ask who sent them: whoever wants a mirror hears what is missing before anybody is asked to sign for it. Over a link the other network has yet to confirm, the role is shut whatever was decided here, so the refusal says that the link waits and names nothing to sign. A sync that waits in `Packing` as this network shuts the role goes on waiting until the role is open and `Sync` or `Repoint` is sent, or `End`.

`Mirror`, `Repoint` and `Sync` answer as a sync starts and end as it does: in step, failed with why, or
stopped for a newer one or by the mirror's end.

## A copy

A copy is a mirror with a row in `copies/`, by the other network's id and its repository's name there (`src/rules/copies.rs`). The row is there from the vote on, and says whether the copy still waits for a link. forge-sync hears from crosspond where every link stands (`LINKED_KIND`), and as one to that network does, the copy's mirror is made over it and its first sync begins. A copy that has begun is not begun again by a later link: what is new comes only when somebody asks. `Copy` sent for one whose link closed goes on over the newest. forge-sync also hears from crosspond where its role shuts to that network (`LET_KIND`, as in "A pack, on the forge being mirrored"). A copy that still waits goes then, since a link opened later for chat alone would else begin it, and one that has begun stands `Shut` until its role is open again, which `Copy` in one vote with `Decide` does.

Its sync differs from any mirror's in two places. Of the refs the other side proves it keeps the head branch alone. And it asks the pack by `PackNewest { repo, branch, held, ask }`, `held` being the commit its own branch stands at, if there is one. The other network answers with the commits since `held`, or with the newest one alone ("A pack, on the forge being mirrored", below), and tells `PartsCut { ask, parts, cut }`: `cut` names each commit that has a parent neither sent nor held. Those stand in `cut/` until the page is over, and go to forge as what its `Receive` lets lack a parent (`shallow`). What the branch is cut at is git's to work out from the commits themselves, so this side keeps no boundary.

So the copy is a shallow repository, which git clones and fetches from as such. It can't be pointed at another repository: `Repoint` refuses it.

## A pack, on the forge being mirrored

Every message between two forges is taken only from the forge-sync of the network that sends it, never from an account there by itself. What a network may copy is this one's to pick (`src/rules/sharing.rs`): `shares/<network>` holds the names, or that it is all of them, and nothing is there until somebody sends `Share`. `Repo`, `Refs`, `Pack` and `PackRefs` each look there first, and refuse a repository that isn't shared in the same words as one that doesn't exist, so that nobody learns names by asking.

`Repo` begins every sync, so it is the one that keeps a wish (`wishes/<network>`). A run that is refused keeps nothing, so there forge-sync takes the packet, keeps the wish and answers the refusal itself, by the crosspond trait's `answer_later` and `answer_now` in the same run. In the next block `AskOwners` puts the wish before whoever holds this network's links (`src/rules/holders.rs`), the way crosspond puts what a network asks of it (its README, "How people are asked"). A vote on it comes back as `Voted`. `Share`, `Decline` and the role shutting each end the wish and its request, and `Share` or `Decline` with the number of one that is over is refused, so an old request decides nothing.

`published/<repository>` holds the one branch every network may copy (`Publish`). For a network the repository isn't shared with, `Repo` answers that branch as the head and `Refs` that ref alone. `PackNewest` takes it and no other, and `PackRefs` and `Pack` are refused with the reason, since a pack of the whole history for whoever asks is work and blobs nobody here chose to spend. The branch is named and not taken from the head, so that a head pointed elsewhere publishes nothing.

`Repo` answers a repository's hash and head, and `Refs` answers forge's `RefsAfter` a page at a time, its `after` and `next` being ref names.

`Pack` names a repository forge holds, at most 64 wants and 64 haves. forge keeps the objects of every repository in one store, so an object's id doesn't say whose it is: `Pack` is taken only from a network that may copy all of them. Any other asks by `PackRefs`, names of refs of the repository, whose targets this end reads itself. Both are refused while forge-sync is placed on no node, since nothing would build a pack. Each link has one live pack per repository. A new ask takes the last one's place, whose asker is told `Unpackable`. So a linked network cannot grow this forge's state or its halo's work by asking more, and every ask it was answered `Packing` gets an end.

A pack's `state` is `Open`, then `Begun { node, parts }`, then `Built { parts }`. forge-sync's halo code (`crates/app/forge-sync/halo`) moves it, on a node forge-sync is placed on:

- `Begin { n }` takes an open pack for the node that sends it. A pack begun by a node forge-sync is placed on no more may be begun again, which releases the parts it held.
- `Part { n, part }` adds one part, a blob of kind `pack` the node has put. forge-sync holds it on a line of its own, `pack/<n>/<i>`, so the node ends its own custody of the bundle at once.
- `Built { n }` offers every part to that link alone with crosspond `Offer`, and tells `Parts` under the asker's number. If the link closed by now, the pack is let go instead.
- `BuiltCut { n, cut, from }` ends a pack asked by `PackNewest` the same way, tells `PartsCut` and keeps `from` in `given/`.
- `Unpackable { n, why }` tells the asker and lets the pack go. A node sends it when a step fails, and for a pack it began that no run of it builds any more: it restarted, or the run ended refused.

Rows start the halo code, never each block. It follows the open packs, and the question to halo where else forge-sync is placed, so a pack a node began and left behind is begun again once that node's placement goes.

The halo builds from forge's declared queries only. `Closure` lists the objects the wants reach less those the haves reach. `Reaches` says what each one names and its delta base, for the first of the objects asked where one question reads no more, and the halo asks again for the rest; that gives an order where each object comes after all it needs; forge admits an object only when everything it names is held, so the parts are filled in that order, each up to 16 MiB as git-remote-duck's are. Two objects need each other when one names the other and is its delta base, as a commit stored on a newer one does; there the delta gives way. `Entries` says how forge stores each object: an entry goes out as stored when the base of its delta went out before it, and otherwise whole, so a part never rests on an object the asker may lack. A loose object is read from the node's blob.

For a pack asked by `PackNewest` (`newest/`) the halo picks the commits itself (`halo/src/newest.rs`) and begins `Closure` from their trees, each against its parents' that the asker gets or has and the held commit's. What the asker holds is only its own word, and a forge keeps the objects of every repository together, so an older commit or one of another repository named as `held` would bring the history that `Publish` keeps back. So `given/` holds a commit this network knows the asker has of that repository: the one its last pack went on from, or the newest where that went alone. forge's `Log` lists what the branch got since that one, and the pack goes on from `held` only where the branch still stands on the one given and `held` is it or one of those since. Everything else gets the newest commit alone, and its copy goes on from there: a first ask, a branch moved back or rewritten, a mirror that was lost, and one that fell further behind than forge walks at once (`Bounds.log_walk`).

A pack is let go when its asker says `LetGo`, when a newer ask takes its place, when its network may copy what it asked no longer or its role shuts to it (`Unshared` walks that network's packs and `Unpublished` every link's, a page a block, each asker told `Unpackable`), or when it cannot be built: its offers are withdrawn, its holds released and its row deleted. Two live packs of one link may name the same blob, so `offered/` keeps which pack offers which blob, and an offer is withdrawn only with the last pack that names it.

A network that may copy everything and that crosspond has heard only version 1 from, or that asked in version 1 before crosspond heard any, is still answered. Its packs are built as one blob, `whole`, and told with `Packed`. It has no `LetGo`, so its last pack of each repository stays until its next ask.

## When a link closes

crosspond tells forge-sync the end of every packet it sent and every blob it requested. Two waits hold neither: a mirror in `Packing` waits for the other network to tell its pack, and a pack held here waits for its asker to let it go. So with each pack it asks or is asked, forge-sync subscribes to where crosspond announces that the link closed (`crosspond_trait::announced_at`), and once it hears so it ends the subscription. It fails each mirror waiting on that link's pack and lets go of each pack asked over it, a page of each a block.

## When the role shuts to a network

crosspond announces that at `<crosspond>/network/<id>`, where forge-sync listens for each network it keeps a share, a wish or a copy of, or made a pack of a published branch for. It then forgets the share and the wish and lets go of the packs that network asked, so a role opened again starts with nothing shared. What becomes of a copy from it stands under "A copy".

## What it keeps

| Table | Key | Holds |
|---|---|---|
| `mirror/` | local name | each mirror: link, repository, sync state, last synced height |
| `proven/` | (local, ref) | the proven page the running sync has yet to handle, the names of earlier pages that wait among it: at most 64 rows, or one more where 64 wait |
| `commands/` | local name | the receive-pack commands of the page in flight |
| `taking/` | local name | the part forge takes, the byte its next run goes on from, and whether forge is asked now |
| `unstaging/` | local name | the mirrors whose ended sync still has objects to give up in forge |
| `next_ask`, `waiting/` | (link, ask) | the pack this network waits on, by its own number |
| `copies/` | (network, repository) | each copy: the name of its mirror, and whether it waits for a link |
| `cut/` | local name | the commits the pack in flight brings without a parent of theirs |
| `pending/` | message seq | the crosspond Request or forge Create, Receive or Unstage whose reply forge-sync waits on |
| `pack-next`, `pack/`, `open/` | pack number | each link's live pack of a repository, and which are still to build |
| `next_pack` | | the largest number there is: builds from before `Share`, which give every repository to whoever the role is open to, number a pack from there and refuse where no number is left, so putting one of them back shares nothing |
| `shares/` | network | which repositories it may copy |
| `published/` | repository | the branch of it every network may copy |
| `newest/` | pack number | of each live pack asked by `PackNewest`, its branch and what `given/` held as it was asked |
| `given/` | (network, repository) | a commit that network has of it from here, from which its next pack of a branch goes on. It stays as the role shuts, since the network keeps what it copied |
| `next-wish`, `wishes/` | network | the repository it asks for beyond those, with its request, or that its last got a no |
| `live/` | (link, repository) | the number of that link's live pack |
| `offered/` | (link, blob, pack number) | which live packs offer a blob to a link |

## On a screen

`forge-sync-view` draws the switch a link names (`crates/lib/screens/switch-card`), by `Copied` and by what forge-sync offers that reader (`src/offered.rs`). Turning it on is one vote of three parts in this order, since each needs the one before: crosspond's `Reach` and `Decide`, then `Copy`, under the name the other network has here with the repository's after it. Turning it off is `EndCopy` alone, which leaves the role and the link as they are. Opened by itself the screen says where copied code stands. Mirrors are listed by network on Crosspond's screen.

## What a network sets for it

The halo code signs `Release` to the blobs program, so forge-sync's row in halo's grants names `blobs` as a target beside `submit`.

## Not covered

The mirror is read-only. A linked network writing to this forge is a different protocol in the other direction. One object larger than a part goes alone in a part of its own size. A node lost between putting a part and releasing it keeps that one part in its custody. A pack accepted while forge-sync was placed waits open if every node leaves before one begins it, until its asker lets it go.
