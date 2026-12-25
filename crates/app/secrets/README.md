# secrets

The refs of a network's secrets, the policies each names, where each value is held, and the asks a person's device makes for one. A secret is `secret/<owner>/<name>`: its value is never on chain in the clear. The vault is the secrets slot in halo with the highest slot id (`Vault`); it holds values in its slot folder and seals a value to the device its owner approved. Every decision is this program's, through the one judge the `Ask` op runs: a delivery a person's device asks for is refused with why, waits for the value, or waits for the owner.

No program takes a secret's value: a value leaves the vault only to a person's device. The path that put a value into an egress request's headers or a compute run's env was removed (it bound the judge to what a node said about an egress request and to halo slot labels); how a program may use a secret is a redesign of its own.

## Params

The program reads none.

## Rows

- `s/` (owner, name) → `SecretRow { kind, label, access, created }`, an owned row of kind `secrets.secret`, claimed by the owner at `Create`. Who may write the secret's value in the vault is this row's own ownership policy (`effective` on its key), so the owner shares writing the same way as any owned row.
- `o/` (owner, name, account) and `t/` (account, owner, name): the offers an owner made of a secret, kept both ways so `OfferedTo` and `Offered` page in key order.
- `h/` (owner, name) → the node key of the vault slot holding the value, and `b/` (node, owner, name) the same both ways, so a node lists what it holds (`HeldBy`) when it hands off. `v/` node lists each node `b/` holds a value under, kept as `b/` gains and loses its rows, so `Unplaced` pages the holders halo no longer places. A node is in `v/` while it holds, awaits or must delete a value.
- `p/` (owner, name) → `Stored { node, sealed }`, a value sealed to the vault's node by `Store`, kept only until that node says `HeldValues` or `UntakenValues` of it; `q/` (node, owner, name) lists them by node (`Waiting`).
- `m` numbers the values: each `Store` takes the next, kept in `w/` (owner, name) while the value waits and in `l/` (owner, name) while it is held. A value stored before numbers reads as 0. Every word about a value names its number, so a late one about an older value never moves the newer.
- `x/` (node, owner, name, value) lists what a node must delete (`Deleting`): every numbered value sealed to it or held by it that was replaced, removed or handed on, until `Deleted` clears the row. `u/` (owner, name) → why the value put in last could not be taken, until the owner puts one in again.
- `a/` (key, id) → `AskRow { owner, name, to, why, key, by, state, at, revision }`, numbered from `n` and kept under the key that asked, so a device follows its own asks as the one prefix `a/<key>` and hears each change of them; `k/` id → key finds an ask by id; `e/` (owner, name, id) lists an owner's asks, and `open/` those of them that are not ended, so a value that moves reads no ended one. An `open/` begun after asks were kept is noted a page at a time (`open-noted` says how far), and until it is whole every ask of the secret is read in its place. `c/` id lists each ask whose owner approvals holds an open choice for.
- `behind/` (owner, name) says what became of a secret that some of its asks and offers have yet to follow: it was removed, or its value moved. The op that moved it takes the first page along (50), and secrets books `Follow` for each next one, so no op grows with the asks a secret has.
- An ask's state is `WaitingValue`, `WaitingOwner`, `Admitted`, `Answered { sealed }`, `Declined` or `Failed { why }`. An ended ask stays until its asker or the secret's owner closes it.
- Tables `i/` (where a secret might be injected) and `f/` (one inject ask per run) are gone with the inject path; the program reads and writes neither.

## The vault lane

`lane` is the wire between two vaults, on halo lane `ducktape-industries/secrets/vault`, which secrets opens as it starts, or a vault as it loads (`Register`) where halo lists none: once halo places a newer secrets slot, the vault that holds values opens a stream to it, sends `Hello::Hand` and then frames of `Vec<Handed>`, each with its number and sealed to the newer vault's node. Frames are a big-endian u32 length and the borsh bytes, at most a block's bytes. `Hello`'s tags 0 (a node's ask for an inject) and 1 (values without numbers) are retired and do not decode.

## The judge

An ask is a delivery: `To::Device { recipient }` names the X25519 key the device opens the answer with, so that key rides in the frame the device's own key signs and no other program holds it, and `For::Deliver` asks for the value itself. It is asked by the device as its own account and refused for an account the `read` policy does not admit. An ask for a secret its owner has not made is refused (`not_found`): no read policy judged it and no owner would answer it. One whose value no node holds yet, or whose holder runs no secrets slot any more, waits for its value (`WaitingValue`); any other waits for the owner (`WaitingOwner`), who approves it once or declines it. `To`'s tag 0 (a node) and `For`'s tag 0 (an inject) are retired and do not decode.

## The owner's choice

An ask that waits (`WaitingOwner`, `WaitingValue`) is its owner's to answer, and the one place they answer it is approvals, the program the `approvals` role names. secrets asks it `Choice { program: secrets, key: <id>, approve: Approve { id }, decline: Decline { id } }` with the owner as its one signer and why `<asker> asks for <name> on a device`, so it lists in the owner's Waiting and their card sends one of the two ops. `c/` holds the id while that choice is open. In the frame where `Approve` or `Decline` moves the ask out of waiting, secrets sends approvals `Settle { key, by: owner, approved }`, which closes the request; a refused op leaves it open. An ask closed or removed while it waits sends `WithdrawChoice { key }`, and one that waits again (its value was lost after an approval) asks a new choice. Where no program fills the role an `Ask` is refused, since no owner could answer it. `src/chosen.rs` is the one place secrets writes a choice.

Before choices an ask that waited was reported the owner's to the `notifications` role as object `ask`/<id>, reason `Waiting for you`. `IndexChoices` asks a choice for each such ask and withdraws that notice at the row's next `revision`; one answered, closed or moved before it is walked withdraws its notice the same way. secrets reports nothing else to the role. `Register` (anyone) opens the vault lane unless halo lists it, and registers the `Label` hook with conversations, which still names such a notice by who asks for which secret, path `[ask, <id>]`. `Discussable` answers null: an ask has no conversation.

## The vault

The vault's code is `crates/halo-extension-secrets/halo`, which builds this program and its placed code. Placed, it follows the values sealed to its node (`q/<node>`), every ask (`a/`), halo's secrets slots (`slots_key`), what it must delete (`x/<node>`) and what it holds (`b/<node>`). It sends each op with halo's `land`, which answers with the chain's verdict, and settles each value and each ask by itself, so one that fails never keeps the next from its answer.

- **A value sealed to it.** The app seals it to the node as (this program, value). The vault opens it, keeps it in its folder under the sha256 of (owner, name, number), and says `HeldValues`. One that does not open it says `UntakenValues` of, with why, and `Value` answers that to the owner. A vault that is no longer the newest still takes what was sealed to it, then hands it on.
- **An admitted ask.** The value is sealed to the key its device named and `Answer`ed. When it cannot be sealed, or the chain refuses the answer, the vault says `Unanswerable` with why. A value it holds by the chain but not in its folder it says `LostValues` of, so every open ask of it waits for the owner to put it again.
- **A newer vault.** Once halo places a newer secrets slot, the vault hands what it holds to it on `Hello::Hand`; the newer vault keeps only a value whose number the chain says the handing node holds, and says `HeldValues` from it.
- **A value to delete.** The vault removes its file and says `Deleted`. The row waits for a vault that was off, so a removed value leaves its disk once it runs again.
- **A node halo no longer places** can say nothing, so its unplacing by the placers is the one fact that its values are gone: on every change of halo's secrets slots, including the seed when it is placed, the current vault pages `Unplaced` and sends `Unplaced { node, secrets }` for each page of `Values` and `Waiting` of each such node and `Deleted` for each page of its `Deleting`. A node that is down but still placed keeps its values until a placer unplaces it.
- **A run that ended refused.** The halo hands it back: `Unfinished` after a load follows everything again, and `Unanswered` carries the rows that run was handed, which the vault takes up as it does new ones.

## How a call ends

`Store` ends as the vault holds the value or cannot take it, or as another replaced it or its secret
was removed. `Ask` ends as its answer is there, it was declined, it cannot be answered or it is closed.

## Permissions

`Access { read, sign, inject }` names an ownership policy id for each, or null for the owner alone. `read` is the value itself, delivered to a device once the owner approves the ask: a caller is admitted when ownership's policy admits them (its owner, or a listed party, or anyone).

`sign` and `inject` name uses nothing makes: no op signs with a `Key` secret, and no op puts a value into a program's run. `Create` and `SetAccess` refuse either policy and `Create` refuses a `Key`, so no secret holds a permission that would take effect unasked the day a program learns that use. A row written before the refusal keeps what it holds until its access is next set.

Sharing is ownership: list an account on the policy (`ownership edit`), or link a policy that already lists the people meant. `Offer` only tells accounts, so the secret lists in their `Offered`; it grants nothing.

## Who may call each op

Every op acts on the sender's own secret, keyed by `sender_account`: anyone may call any op, and it reaches only secrets under their own account.

- `Create { name, kind, label, access }`: anyone. A blank name, or one the sender already holds, is refused.
- `SetAccess { name, access }`, `Relabel { name, label }`: the owner of the secret. Unchanged writes nothing.
- `Remove { name }`: the owner. Drops the ref, its held and stored value, which their nodes then delete, and every offer and ask of it, a page a block; until the last is gone `Create` refuses the name.
- `Offer { name, accounts }`: the owner of an existing secret. `Withdraw { name, accounts }`: the owner.
- `Store { name, node, sealed }`: the owner. It goes to the node `Vault` answers.
- `HeldValues { values, from }`: signed by a node halo places a secrets slot on; `from` null takes values `Store` sealed to that node, `from` a node takes a handoff, by the vault's node alone, of values that node held. `LostValues { values }`: the node holding them. `UntakenValues { values }`: the node they are sealed to. `Deleted { node, values }`: that node, or anyone once halo places no secrets slot on it. A value named by a number that no longer stands is passed over, and one a node says it holds is listed for it to delete. `Unplaced { node, secrets }`: anyone, refused while halo places a secrets slot on `node`; each named secret `node` still holds is no longer held, one still sealed to it reads as untaken, and any other is passed over, so a page sent again changes nothing. Each that moves a held value rewrites every open ask of its secret, a page a block, so the keys that asked hear it: a lost value puts each back to waiting for its value, and a value held again moves each waiting for it on to waiting for the owner; an owner-waiting ask keeps its state. An owner's once-approval does not outlive the value it was for: an ask that has not heard yet is not answered.
- `Held { secrets, from }`, `Dropped { secrets }`: `HeldValues` and `LostValues` of number 0, for a vault from before numbers.
- `Ask { owner, name, to, why }`: signed by the device the answer is for, as its own account; refused for a secret not made and where no program fills the approvals role. `Approve { id }`, `Decline { id }`: the secret's owner, as their approvals card sends them. The first answer stands: the same one again writes nothing, and the other one is refused saying what was answered, so a late press on a second device neither undoes an approval nor wipes a value already sent. The owner takes an approval back with `Close`. A declined ask stays `Declined` until one of them closes it. `Answer { id, sealed }` and `Unanswerable { id, why }`: signed by the node holding the value, for an admitted ask. `Close { id }`: signed by the key that asked, or sent by the secret's owner, who clears the ask of a device that is gone; an ask closed already, or gone with its secret, stays gone, and `Approve` or `Decline` of it is refused saying so.
- `Follow { owner, name }`: anyone, though secrets books it itself. It takes the next page of a secret's asks and offers along and changes nothing once all have followed.
- `CarryOn`: anyone: the next page of what an upgrade began (`crates/sdk/moves`); nobody has to send it.
- `IndexChoices { page }`: anyone; an upgrade walks it by itself (`src/upgrade.rs`), once the programs at the approvals and notifications roles have landed where they come together with it. It walks `k/` a page at a time (`page.limit` asks) and answers the next cursor, null at the end: each ask that waits with no open choice is asked one and its old notice withdrawn, and one of a secret never made is dropped. Walking again changes nothing.
- Tag 6 (`SetInject`) is retired and does not decode.

## Queries

Answered for anyone, each bounded by its page: `Ref { owner, name }`, `Refs { owner, page }`, `Offered { account, page }`, `OfferedTo { owner, name, page }`, `Vault`, `Holder { owner, name }`, `HeldBy { node, page }`, `Stored { node, page }`, `Ask { id }`, `Asks { owner, page }`, `OpenAsks { owner, page }` (those not ended), `AsksOf { key, page }`, `Value { owner, name }` (the node holding the value, the node yet to take the one put in last, or why it could not), `Values { node, page }`, `Waiting { node, page }` and `Deleting { node, page }` (each value with its number), `Unplaced { page }` (the nodes `v/` lists on which halo places no secrets slot; each page asks halo `SlotOf` for its nodes). `Vault` reads halo's secrets slots to the end of their pages; there are as many as the placers place. Tags 4 (`Inject`) and 12 (`Judge`) are retired and answer nothing.
