# secrets

The refs of a network's secrets, who may use each, where each value is held, and the asks for them. A secret is `secret/<owner>/<name>`: its value is never on chain in the clear. The vault is the secrets slot in halo with the highest slot id (`Vault`); it holds values in its slot folder and seals each to the key that asks. Every decision is this program's, through one judge that the `Ask` op and the `Judge` query share: an inject a node asks for over the vault's lane, or a delivery a person's device asks for on chain, is admitted, waits for the owner, waits for the value, or is refused with why.

## Params

The program reads none.

## Rows

- `s/` (owner, name) → `SecretRow { kind, label, access, created }`, an owned row of kind `secrets.secret`, claimed by the owner at `Create`. Who may write the secret's value in the vault is this row's own ownership policy (`effective` on its key), so the owner shares writing the same way as any owned row.
- `o/` (owner, name, account) and `t/` (account, owner, name): the offers an owner made of a secret, kept both ways so `OfferedTo` and `Offered` page in key order.
- `i/` (owner, name) → `InjectRow { uses, trusted }`: where the secret may be injected (each `Use` a destination's chain path as `ducklink::path` spells it, or an http origin, with the pin `egress_contract::destination` gives for the endpoint the owner allowed; matched once each path's program is read as the id it runs as now, through programs `Program`, so a path written under a name a Rename moved still matches) and the halo slot labels a node must carry to receive it.
- `h/` (owner, name) → the node key of the vault slot holding the value, and `b/` (node, owner, name) the same both ways, so a node lists what it holds (`HeldBy`) when it hands off. `v/` node lists each node `b/` holds a value under, kept as `b/` gains and loses its rows, so `Unplaced` pages the holders halo no longer places.
- `p/` (owner, name) → `Stored { node, sealed }`, a value sealed to the vault's node by `Store`, kept only until that node says `Held`; `q/` (node, owner, name) lists them by node (`Stored`).
- `a/` (key, id) → `AskRow { owner, name, to, why, key, by, state, at, revision }`, numbered from `n` and kept under the key that asked, so a node or a device follows its own asks as the one prefix `a/<key>` and hears each change of them; `k/` id → key finds an ask by id; `e/` (owner, name, id) lists an owner's asks; and `f/` (node, run address, owner, name) → id keeps one inject ask per run and secret.
- An ask's state is `Admitted`, `WaitingOwner`, `WaitingValue`, `Answered { sealed }` (a delivery) or `Declined`. A declined ask stays until its asker, having ended the run it was for, closes it.

## The vault lane

`lane` is the wire between a node that runs an inject and the vault, on halo lane `ducktape-industries/secrets/vault`. The node opens a stream to the node `Holder` names, sends one `Hello::Ask(Asked { owner, name, at, account, dest, pin, height })` and reads one `Told`: `Admitted { sealed }` (the value sealed to the asking node), `WaitingOwner`, `WaitingValue` or `Refused { why }`, the judge's verdict on the lane's `from`. Frames are a big-endian u32 length and the borsh bytes, at most a block's bytes. `lane::take` is that exchange from the run's side: it opens an admitted value with the node's key, and files the run's `Ask` once when the owner or the value is awaited; `lane::follow` and `lane::followed` are the follow of `a/<node>` that tells the node when an ask is admitted or declined, and `lane::close` closes a run's asks once it ends. egress (a request's headers) and compute (a run's env) inject through it.

## The judge

An inject (`For::Inject { at, account, dest, pin }`) is refused unless the asking key is the node it is sealed to (an empty lane `from`, a relay's, is refused), `uses` holds (`dest`, `pin`), each path's program read as the id it runs as now (programs `Program`), and the slot on that node running the program `at` (a run's chain path, like `egress/request/7`) names, read the same way, carries a label in `trusted` (halo `SlotOf`, `Terms`). A secret not made yet, or one whose holder runs no secrets slot any more, waits for its value. Then an ask of that node for that run the owner approved is admitted, and so is an account the `inject` policy admits; any other waits for the owner. A delivery (`For::Deliver`) is asked by the device itself as its own account, for an account the `read` policy admits, and always waits for the owner. The device names in `To::Device` the X25519 key it opens the answer with, so that key rides in the frame the device's own key signs and no other program holds it.

An ask that waits for its owner (`WaitingOwner`, `WaitingValue`) is the owner's in attribution (object `ask`/<id>, reason `Waiting for you`), withdrawn once it leaves waiting or is closed; `put_ask` and `forget` are the one place each writes it, at the row's `revision`. `Register` (anyone) registers the `Label` hook with conversations, which names an ask by who asks for which secret and where, path `[ask, <id>]`, so the app's one notification stream raises it and its banner opens the ask. `Discussable` answers null: an ask has no conversation.

## The vault

The vault's code is `crates/halo-extension-secrets/halo`, which builds this program and its placed code. Placed, it follows the values sealed to its node (`q/<node>`), every ask (`a/`), halo's secrets slots (`slots_key`) and what it holds (`b/<node>`). It opens each stored value, which the app seals to its node as (this program, value), keeps it in its folder under the sha256 of (owner, name), and says `Held`. On its lane it judges each `Hello::Ask` at its own head, and judges a waiting verdict again with `query.at` at the asker's height only when that height is past its own head, so an asker the judge refuses never makes it wait; an admitted value goes back sealed to the lane's `from` as (the run's program, value), which `Open` on that node checks. A value it holds by the chain but not in its folder is `Dropped`, so every open ask of it waits for the owner to put it again. Once halo places a newer secrets slot, the vault hands what it holds to it on `Hello::Hand`, in frames of `Handed` values sealed to the newer node; the newer vault keeps only those the chain says the handing node holds, and says `Held` from it. A node halo no longer places can say nothing, so its unplacing by the placers is the one fact that its values are gone: on every change of halo's secrets slots, including the seed when it is placed, the current vault pages `Unplaced` and sends `Unplaced { node, secrets }` for each page of `HeldBy` of each such node. A node that is down but still placed keeps its values until a placer unplaces it. An admitted delivery is sealed to the key its device named and `Answer`ed. A removed `b/` row removes its file.

## Permissions

`Access { read, sign, inject }` names an ownership policy id for each, or null for the owner alone. A caller is admitted when ownership's policy admits them (its owner, or a listed party, or anyone):

- `read`: the value itself.
- `sign`: a signature by a `Key` secret; the key never leaves the vault.
- `inject`: a value put into one run by an executor: the account that asked for the run must be admitted, and the executor's slot must carry a label the secret trusts.

Sharing is ownership: list an account on the policy (`ownership edit`), or link a policy that already lists the people meant. `Offer` only tells accounts, so the secret lists in their `Offered`; it grants nothing.

## Who may call each op

Every op acts on the sender's own secret, keyed by `sender_account`: anyone may call any op, and it reaches only secrets under their own account.

- `Create { name, kind, label, access }`: anyone. A blank name, or one the sender already holds, is refused.
- `SetAccess { name, access }`, `Relabel { name, label }`: the owner of the secret. Unchanged writes nothing.
- `Remove { name }`: the owner. Drops the ref and every offer of it.
- `Offer { name, accounts }`: the owner of an existing secret. `Withdraw { name, accounts }`: the owner.
- `Remove` also drops the secret's uses, its held and stored value, and its asks.
- `SetInject { name, uses, trusted }`, `Store { name, node, sealed }`: the owner. `Store` goes to the node `Vault` answers.
- `Held { secrets, from }`: signed by the vault's node alone; `from` null takes values `Store` sealed to it, `from` a node takes a handoff of values that node held. `Dropped { secrets }`: signed by the node holding them. `Unplaced { node, secrets }`: anyone, refused while halo places a secrets slot on `node`; each named secret `node` still holds is no longer held, and one it no longer holds is passed over, so a page sent again changes nothing. Each `Held`, `Dropped` and `Unplaced` rewrites every open ask of its secret, so the keys that asked hear it: a lost value puts each back to waiting for its value; a value held again moves each waiting for it on (admitted when the inject policy admits its account, else waiting for the owner); an admitted or owner-waiting ask keeps its state. An owner's once-approval does not outlive the value it was for.
- `Ask { owner, name, to, why }`: signed by the key the answer is for; one inject ask per node, run and secret. `Approve { id }`, `Decline { id }`: the secret's owner; a declined ask stays `Declined` until its asker closes it. `Answer { id, sealed }`: signed by the node holding the value, for an admitted delivery. `Close { id }`: signed by the key that asked.

## Queries

Answered for anyone, each bounded by its page: `Ref { owner, name }`, `Refs { owner, page }`, `Offered { account, page }`, `OfferedTo { owner, name, page }`, `Inject { owner, name }`, `Vault`, `Holder { owner, name }`, `HeldBy { node, page }`, `Stored { node, page }`, `Ask { id }`, `Asks { owner, page }`, `AsksOf { key, page }`, `Judge { owner, name, to, why, from }`, `Unplaced { page }` (the nodes `v/` lists on which halo places no secrets slot; each page asks halo `SlotOf` for its nodes). `Vault` reads halo's secrets slots to the end of their pages; there are as many as the placers place.
