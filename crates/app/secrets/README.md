# secrets

The refs of a network's secrets, the policies each names, where each value is held, and the asks a person's device makes for one. A secret is `secret/<owner>/<name>`: its value is never on chain in the clear. The vault is the secrets slot in halo with the highest slot id (`Vault`); it holds values in its slot folder and seals a value to the device its owner approved. Every decision is this program's, through the one judge the `Ask` op runs: a delivery a person's device asks for is refused with why, waits for the value, or waits for the owner.

No program takes a secret's value: a value leaves the vault only to a person's device. The path that put a value into an egress request's headers or a compute run's env was removed (it bound the judge to what a node said about an egress request and to halo slot labels); how a program may use a secret is a redesign of its own.

## Params

The program reads none.

## Rows

- `s/` (owner, name) → `SecretRow { kind, label, access, created }`, an owned row of kind `secrets.secret`, claimed by the owner at `Create`. Who may write the secret's value in the vault is this row's own ownership policy (`effective` on its key), so the owner shares writing the same way as any owned row.
- `o/` (owner, name, account) and `t/` (account, owner, name): the offers an owner made of a secret, kept both ways so `OfferedTo` and `Offered` page in key order.
- `h/` (owner, name) → the node key of the vault slot holding the value, and `b/` (node, owner, name) the same both ways, so a node lists what it holds (`HeldBy`) when it hands off. `v/` node lists each node `b/` holds a value under, kept as `b/` gains and loses its rows, so `Unplaced` pages the holders halo no longer places.
- `p/` (owner, name) → `Stored { node, sealed }`, a value sealed to the vault's node by `Store`, kept only until that node says `Held`; `q/` (node, owner, name) lists them by node (`Stored`).
- `a/` (key, id) → `AskRow { owner, name, to, why, key, by, state, at, revision }`, numbered from `n` and kept under the key that asked, so a device follows its own asks as the one prefix `a/<key>` and hears each change of them; `k/` id → key finds an ask by id; and `e/` (owner, name, id) lists an owner's asks.
- An ask's state is `WaitingValue`, `WaitingOwner`, `Admitted`, `Answered { sealed }` or `Declined`. A declined ask stays until its asker closes it.
- Tables `i/` (where a secret might be injected) and `f/` (one inject ask per run) are gone with the inject path; the program reads and writes neither.

## The vault lane

`lane` is the wire between two vaults, on halo lane `ducktape-industries/secrets/vault`: once halo places a newer secrets slot, the vault that holds values opens a stream to it, sends `Hello::Hand` and then frames of `Vec<Handed>`, each value sealed to the newer vault's node. Frames are a big-endian u32 length and the borsh bytes, at most a block's bytes. `Hello`'s tag 0 (a node's ask for an inject) is retired and does not decode.

## The judge

An ask is a delivery: `To::Device { recipient }` names the X25519 key the device opens the answer with, so that key rides in the frame the device's own key signs and no other program holds it, and `For::Deliver` asks for the value itself. It is asked by the device as its own account and refused for an account the `read` policy does not admit. A secret not made yet, or one whose holder runs no secrets slot any more, waits for its value (`WaitingValue`); any other waits for the owner (`WaitingOwner`), who approves it once or declines it. `To`'s tag 0 (a node) and `For`'s tag 0 (an inject) are retired and do not decode.

An ask that waits (`WaitingOwner`, `WaitingValue`) is reported the owner's to whichever program fills the `notifications` role (attribution, where a founding seats it; none, and nothing is reported), as object `ask`/<id>, reason `Waiting for you`, at the strength its maker gives (alert), withdrawn once it leaves waiting or is closed; `put_ask` and `forget` are the one place each writes it, at the row's `revision`. `Register` (anyone) registers the `Label` hook with conversations, which names an ask by who asks for which secret, path `[ask, <id>]`, so the app's one notification stream raises it and its banner opens the ask. `Discussable` answers null: an ask has no conversation.

## The vault

The vault's code is `crates/halo-extension-secrets/halo`, which builds this program and its placed code. Placed, it follows the values sealed to its node (`q/<node>`), every ask (`a/`), halo's secrets slots (`slots_key`) and what it holds (`b/<node>`). It opens each stored value, which the app seals to its node as (this program, value), keeps it in its folder under the sha256 of (owner, name), and says `Held`. An admitted delivery is sealed to the key its device named and `Answer`ed. A value it holds by the chain but not in its folder is `Dropped`, so every open ask of it waits for the owner to put it again. Once halo places a newer secrets slot, the vault hands what it holds to it on `Hello::Hand`, in frames of `Handed` values sealed to the newer node; the newer vault keeps only those the chain says the handing node holds, and says `Held` from it. A node halo no longer places can say nothing, so its unplacing by the placers is the one fact that its values are gone: on every change of halo's secrets slots, including the seed when it is placed, the current vault pages `Unplaced` and sends `Unplaced { node, secrets }` for each page of `HeldBy` of each such node. A node that is down but still placed keeps its values until a placer unplaces it. A removed `b/` row removes its file.

## Permissions

`Access { read, sign, inject }` names an ownership policy id for each, or null for the owner alone. A caller is admitted when ownership's policy admits them (its owner, or a listed party, or anyone):

- `read`: the value itself, delivered to a device once the owner approves the ask.
- `sign` and `inject`: kept in the row and judged by nothing. No op signs with a `Key` secret, and no op puts a value into a program's run.

Sharing is ownership: list an account on the policy (`ownership edit`), or link a policy that already lists the people meant. `Offer` only tells accounts, so the secret lists in their `Offered`; it grants nothing.

## Who may call each op

Every op acts on the sender's own secret, keyed by `sender_account`: anyone may call any op, and it reaches only secrets under their own account.

- `Create { name, kind, label, access }`: anyone. A blank name, or one the sender already holds, is refused.
- `SetAccess { name, access }`, `Relabel { name, label }`: the owner of the secret. Unchanged writes nothing.
- `Remove { name }`: the owner. Drops the ref, every offer of it, its held and stored value, and its asks.
- `Offer { name, accounts }`: the owner of an existing secret. `Withdraw { name, accounts }`: the owner.
- `Store { name, node, sealed }`: the owner. It goes to the node `Vault` answers.
- `Held { secrets, from }`: signed by the vault's node alone; `from` null takes values `Store` sealed to it, `from` a node takes a handoff of values that node held. `Dropped { secrets }`: signed by the node holding them. `Unplaced { node, secrets }`: anyone, refused while halo places a secrets slot on `node`; each named secret `node` still holds is no longer held, and one it no longer holds is passed over, so a page sent again changes nothing. Each `Held`, `Dropped` and `Unplaced` rewrites every open ask of its secret, so the keys that asked hear it: a lost value puts each back to waiting for its value, and a value held again moves each waiting for it on to waiting for the owner; an owner-waiting ask keeps its state. An owner's once-approval does not outlive the value it was for.
- `Ask { owner, name, to, why }`: signed by the device the answer is for, as its own account. `Approve { id }`, `Decline { id }`: the secret's owner; a declined ask stays `Declined` until its asker closes it. `Answer { id, sealed }`: signed by the node holding the value, for an admitted ask. `Close { id }`: signed by the key that asked.
- Tag 6 (`SetInject`) is retired and does not decode.

## Queries

Answered for anyone, each bounded by its page: `Ref { owner, name }`, `Refs { owner, page }`, `Offered { account, page }`, `OfferedTo { owner, name, page }`, `Vault`, `Holder { owner, name }`, `HeldBy { node, page }`, `Stored { node, page }`, `Ask { id }`, `Asks { owner, page }`, `AsksOf { key, page }`, `Unplaced { page }` (the nodes `v/` lists on which halo places no secrets slot; each page asks halo `SlotOf` for its nodes). `Vault` reads halo's secrets slots to the end of their pages; there are as many as the placers place. Tags 4 (`Inject`) and 12 (`Judge`) are retired and answer nothing.
