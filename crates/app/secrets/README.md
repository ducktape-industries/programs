# secrets

The refs of a network's secrets, who may read each, where each value is held, and the asks a person's device makes for one. A secret is `secret/<owner>/<name>`: its value is never on chain in the clear. The vault is the secrets slot in halo with the highest slot id among those the network opened to everyone's calls (`Vault`; which slot counts is under The vault, below); it holds values in its slot folder and seals a value to the device whose ask was admitted. Every decision is this program's, through the one judge the `Ask` op runs: a delivery a person's device asks for is refused with why, waits for the value, waits for the owner, or is admitted at once for an account the owner picked.

No program takes a secret's value: a value leaves the vault only to a person's device. The path that put a value into an egress request's headers or a compute run's env was removed (it bound the judge to what a node said about an egress request and to halo slot labels); how a program may use a secret is a redesign of its own.

## Keep a value and get it back

Each step is an op or a query of this program, so any client does the whole of it: the Secrets screen of the app is one, the `ducktape` command another, and neither needs the other. Two steps happen on a person's own computer, because everyone reads what a frame carries: the value is sealed before it goes into `Store`, and what the vault answers is opened where it arrives. `ducktape seal` and `ducktape open` do those two, and a client of your own makes the same bytes from **What is sealed** below. Account 15 keeps its GitHub token here:

1. `Create` makes the secret under the account that sends it: `{"create":{"name":"github","kind":"value","label":"GitHub token","access":{"read":null,"sign":null,"inject":null}}}`.
2. The query `"vault"` answers the key of the node that keeps values. Null means that no node does yet, and nothing can be stored.
3. The value is sealed to that node, for this secret alone, and `Store` carries it. `seal` asks for the value unseen, or takes it from stdin (`< token.txt`):

   ```sh
   sealed=$(ducktape seal ducktape-industries/secrets <the vault's key> 15/github)
   printf '{"store":{"name":"github","node":"%s","sealed":"%s"}}' <the vault's key> "$sealed" | ducktape op ducktape-industries/secrets - --land
   ```

   Where another node keeps values by then, `Store` is refused: ask `"vault"` again and seal the value to that one.

4. `{"value":{"owner":15,"name":"github"}}` answers whether the vault holds it, has yet to take it, or could not and why. A value it could not take leaves the one it held in place.
5. `{"offer":{"name":"github","accounts":[18]}}` lets account 18 read it from then on, and `Withdraw` ends that.

Whoever may read it gets it so, the owner too:

1. `Ask` names the key the answer is to be sealed to, which is `ducktape wallet recipient`'s: `{"ask":{"owner":15,"name":"github","to":{"device":{"recipient":"<that key>"}},"why":"deliver"}}`. A key signs it, so an account that only a program acts for cannot ask.
2. `{"asks_of":{"key":"<the key that signed>","page":{"after":null,"limit":20}}}` lists that key's asks, each with its id and how it stands. An account the owner offered the secret to is answered at once. Any other ask, the owner's own among them, waits until the owner approves it: `{"approve":{"id":<id>}}`, or on its card in approvals.
3. Once it stands `answered`, `ducktape open <sealed> --to token.txt` opens what it holds. Only the wallet that named the key does.
4. `{"close":{"id":<id>}}` takes the answer away again.

An agent whose shell is lent `ducktape` keeps a value it made itself, under its own account, and offers it to the person it is for. Its command sends an op with `call`, which takes the JSON as an argument. Everyone reads what an agent's command says, so the sealed value may stand there and the value itself never does: it goes into `seal` straight from what makes it. Account 21 makes a password:

```sh
sealed=$(openssl rand -hex 24 | tr -d '\n' | ducktape seal ducktape-industries/secrets <the vault's key> 21/db-password)
ducktape call ducktape-industries/secrets "{\"store\":{\"name\":\"db-password\",\"node\":\"<the vault's key>\",\"sealed\":\"$sealed\"}}"
```

**What is sealed.** `Store`'s `sealed` is an age file to the X25519 form of the vault's ed25519 key. It holds borsh of (this program's id, bytes), and those bytes are borsh of (`<owner>/<name>`, the value): abi's `role::halo::Sealed` with a `Bound` in it. The node opens it for this program alone, and the vault keeps it for that secret alone, so a sealed value copied off the chain is worth nothing under another name. An answer's `sealed` is an age file to the key the ask named, and holds the value alone.

## Params

The program reads none.

## Rows

- `s/` (owner, name) → `SecretRow { kind, label, access, created }`, an owned row of kind `secrets.secret`, claimed by the owner at `Create`. Who may write the secret's value in the vault is this row's own ownership policy (`effective` on its key), so the owner shares writing the same way as any owned row.
- `r/` (owner, name, account) and `reads/` (account, owner, name): each account a secret's owner let read it, kept both ways so `OfferedTo`, and `Offered` and `Shared`, page in key order. `o/` and `t/` held the offers of before, which let no one read: a walk clears them and none becomes a row here, so nobody reads by what was once only a notice.
- `h/` (owner, name) → the node key of the vault slot holding the value, and `b/` (node, owner, name) the same both ways, so a node lists what it holds (`HeldBy`) when it hands off. `v/` lists each node that holds, awaits or must delete a value, kept as those rows come and go.
- `p/` (owner, name) → `Stored { node, sealed }`, a value sealed to the vault's node by `Store`, kept only until that node says `HeldValues` or `UntakenValues` of it; `q/` (node, owner, name) lists them by node (`Sealed`).
- `m` numbers the values: each `Store` takes the next, kept in `w/` (owner, name) while the value waits and in `l/` (owner, name) while it is held. A value stored before numbers reads as 0. Every word about a value names its number, so a late one about an older value never moves the newer.
- `x/` (node, owner, name, value) lists what a node must delete (`Deleting`): every numbered value sealed to it or held by it that was replaced, removed or handed on, until `Deleted` clears the row. `u/` (owner, name) → why the vault does not have the value put in last (it could not be taken, or it was lost), until the owner puts one in again.
- `a/` (key, id) → `AskRow { owner, name, to, why, key, by, state, at, revision }`, numbered from `n` and kept under the key that asked, so a device follows its own asks as the one prefix `a/<key>` and hears each change of them; `k/` id → key finds an ask by id; `e/` (owner, name, id) lists an owner's asks, and `open/` those of them that are not ended, so a value that moves reads no ended one. An `open/` begun after asks were kept is noted a page at a time (`open-noted` says how far), and until it is whole every ask of the secret is read in its place. `c/` id lists each ask whose owner approvals holds an open choice for.
- `behind/` (owner, name) says what became of a secret that some of its asks and readers have yet to follow: it was removed, its value moved, or who may read it changed. The op that moved it takes the first page along (50), and secrets books `Follow` for each next one, so no op grows with the asks a secret has.
- An ask's state is `WaitingValue`, `WaitingOwner`, `Admitted`, `Answered { sealed }`, `Declined` or `Failed { why }`. An ended ask stays until its asker or the secret's owner closes it.
- Tables `i/` (where a secret might be injected) and `f/` (one inject ask per run) are gone with the inject path; the program reads and writes neither.

## The vault lane

`lane` is the wire between two vaults, on halo lane `ducktape-industries/secrets/vault`, which secrets opens as it starts and as its code changes, or a vault as it loads (`Register`) where halo lists none: once `Vault` answers another node, the vault that holds values opens a stream to it, sends `Hello::Hand` and then frames of `Vec<Handed>`, each with its number and sealed to that node. Frames are a big-endian u32 length and the borsh bytes, at most a block's bytes. `Hello`'s tags 0 (a node's ask for an inject) and 1 (values without numbers) are retired and do not decode.

## The judge

An ask is a delivery: `To::Device { recipient }` names the X25519 key the device opens the answer with, so that key rides in the frame the device's own key signs and no other program holds it, and `For::Deliver` asks for the value itself. It is asked by the device as its own account and refused for an account that may not read the secret (`src/readers.rs`): its owner may, each account the owner let read it with `Offer`, and whoever its `read` policy admits. `MayRead` answers the same for anyone who asks. An ask for a secret its owner has not made is refused (`not_found`): no read policy judged it and no owner would answer it. `To`'s tag 0 (a node) and `For`'s tag 0 (an inject) are retired and do not decode.

A pick is the owner's yes to every ask of that account: one made with `Offer` is asked nothing more of its owner. Its ask is `Admitted` as it is made where a node holds the value, and otherwise waits for the value (`WaitingValue`) and is admitted as it comes. Any other ask is one its owner answers: their own, so that a lost device opens nothing until another of theirs says yes, and that of an account only the `read` policy admits, whom the owner may never have seen by name. It waits for its value where no node holds one, or halo places no secrets slot on the holder any more, and then for the owner (`WaitingOwner`), who approves it once or declines it. An `Offer` to an account whose ask waits for the owner admits that ask. A `Withdraw` from one the policy still admits leaves an ask already admitted, and makes one that waits for its value the owner's to answer.

An account that may no longer read is stopped wherever its ask had come. `Withdraw`, and a `SetAccess` that changes who may read, forget every ask whose asker may not any more, ended ones too, since an answer that stayed would open again for an account let in anew. A policy can also change in ownership, of which secrets hears nothing, so `Approve` and `Answer` judge the asker once more, and the vault asks `MayRead` before it seals: an `Answer` the chain refuses still stands in its block with the sealed value in it. What a device was sent while its account might read cannot be taken back: the owner changes the value where it is used and puts the new one in.

## The owner's choice

An ask that waits (`WaitingOwner`, `WaitingValue`) is its owner's to answer unless they picked the account that asks, and the one place they answer it is approvals, the program the `approvals` role names. secrets asks it `Choice { program: secrets, key: <id>, approve: Approve { id }, decline: Decline { id } }` (`choice_key` in the contract, by which a view finds the request with approvals' `Choice`) with the owner as its one signer and why `<asker> asks for <name> on a device`, so it lists in the owner's Waiting and their card sends one of the two ops. `c/` holds the id while that choice is open. In the frame where `Approve` or `Decline` moves the ask out of waiting, secrets sends approvals `Settle { key, by: owner, approved }`, which closes the request; a refused op leaves it open. An ask closed or removed while it waits, or whose account the owner picks, sends `WithdrawChoice { key }`, and one that waits again (its value was lost after an approval) asks a new choice. Where no program fills the role an `Ask` that would be its owner's to answer is refused, since they could not. `src/chosen.rs` is the one place secrets writes a choice.

Before choices an ask that waited was reported the owner's to the `notifications` role as object `ask`/<id>, reason `Waiting for you`. An upgrade asks a choice for each such ask (the walk "asks as choices", `src/upgrade.rs`) and withdraws that notice at the row's next `revision`; one answered, closed or moved before it is walked withdraws its notice the same way.

## Who is told

An account its owner lets read a secret is told so: secrets reports object `reader`, whose id is the hex of borsh ((owner, name), account), to that account with the reason `let in` at strength Alert, and answers `Words` for it: who lets them open which secret, its label, and the secret's own link, never a value. Letting the account out, or removing the secret, withdraws the notice. `src/noticed.rs` is the one place secrets reports.

## The vault

A vault keeps everyone's values, so a secrets slot counts as one only where halo's terms for it take everyone's calls: a call from anyone, naming no label. halo answers the newest such slot (`OpenSlot`). The validators' vote and the program's placers place such a slot, as a founding does on the founder's node. A slot its node's owner placed takes the owner's calls alone, and so does every slot of a node whose owner turns `Attach` off: it is sealed no value and handed none, whatever its id, until the vote or the placers open it (halo `Terms`). Where no slot takes everyone's calls there is no vault, and `Store` is refused saying so. Which computer keeps the values is the network's choice, so a slot stays the vault while its node is off or cannot run it, and a value stored then waits there.

A slot narrowed after it took values is the vault no more and gets no new one. What it holds stays held there, and it answers admitted asks with it, until there is another vault to hand it to. So narrowing a slot loses nobody's value, and neither does a node that is off or cannot run it for a while; taking the slot away does (halo's `PlacedSlot` answers none).

The vault's code is `crates/halo-extension-secrets/halo`, which builds this program and its placed code. Placed, it follows the values sealed to its node (`q/<node>`), every ask (`a/`), halo's secrets slots open to everyone (`open_slots_key`, which `Vault` is read from), what it must delete (`x/<node>`) and what it holds (`b/<node>`). It sends each op with halo's `land`, which answers with the chain's verdict, and settles each value and each ask by itself, so one that fails never keeps the next from its answer.

- **A value sealed to it.** Whoever puts it in seals it to the node for this program, bound to its secret (What is sealed, above; `bound_to` in the contract). The vault opens it, takes it only where the secret it names is the one it was stored for, keeps it in its folder under the sha256 of (owner, name, number), and says `HeldValues`. One that does not open, or names another secret or none, it says `UntakenValues` of, with why, and `Value` answers that to the owner. One that is the vault no more still takes what was sealed to it, then hands it on.
- **An admitted ask.** An asker that may no longer read the secret is answered `Unanswerable`, with nothing sealed. Else the value is sealed to the key its device named and `Answer`ed. When it cannot be sealed, or the chain refuses the answer, the vault says `Unanswerable` with why. A value it holds by the chain but not in its folder it says `LostValues` of, so every open ask of it waits for the owner to put it again.
- **Another vault.** Once `Vault` answers another node, whether by a slot placed, opened, narrowed or taken away, the vault hands what it holds to it on `Hello::Hand`; that one keeps only a value whose number the chain says the handing node holds, and says `HeldValues` from it.
- **A value to delete.** The vault removes its file and says `Deleted`. The row waits for a vault that was off, so a removed value leaves its disk once it runs again.
- **A node halo no longer places** can say nothing, and where it was the only vault no other is there to say it, so the program lets go of its values itself. halo tells it by `Lost` when a slot was taken away or its computer left the network, and while `PlacedSlot` answers none there, each value the node held or was yet to take is lost, and what it was to delete is dropped, a page a block. A node that is down but still placed keeps its values until its slot is taken away.
- **A run that ended refused.** The halo hands it back: `Unfinished` after a load follows everything again, and `Unanswered` carries the rows that run was handed, which the vault takes up as it does new ones.

## How a call ends

`Store` ends as the vault holds the value or cannot take it, or as another replaced it or its secret
was removed. `Ask` ends as its answer is there, it was declined, it cannot be answered or it is closed.

## Permissions

`Access { read, sign, inject }` names an ownership policy id for each, or null for none. `read` is the value itself, delivered to a device once the owner approves the ask: a caller is admitted when ownership's policy admits them (its owner, or a listed party, or anyone).

`sign` and `inject` name uses nothing makes: no op signs with a `Key` secret, and no op puts a value into a program's run. `Create` and `SetAccess` refuse either policy and `Create` refuses a `Key`, so no secret holds a permission that would take effect unasked the day a program learns that use. A row written before the refusal keeps what it holds until its access is next set.

Sharing with a person is `Offer` and `Withdraw`, and whoever is offered a secret opens it with no approval: each op adds or takes off the accounts it names and leaves every other one as it is, so two devices of one owner never undo each other. The `read` policy is how a team or anyone ownership can name reads beside them: list an account on the policy (`ownership edit`), or link one that already lists the people meant. The two add up, and an account stops reading once neither lets it. The secrets screen shows both to the owner.

## Who may call each op

Every op acts on the sender's own secret, keyed by `sender_account`: any account may call any op, and it reaches only secrets under itself.

- `Create { name, kind, label, access }`: any account, or a node an account claimed. A blank name, or one the sender already holds, is refused.
- `SetAccess { name, access }`, `Relabel { name, label }`: the owner of the secret. Unchanged writes nothing. Changed access lets go of every ask whose asker may not read any more, a page a block.
- `Remove { name }`: the owner. Drops the ref, its held and stored value, which their nodes then delete, and every reader and ask of it, a page a block; until the last is gone `Create` refuses the name.
- `Offer { name, accounts }`: the owner of an existing secret, which lets each account open it from then on, with no approval, and tells it so. An account let in already, or the owner's own, is passed over, and a number no account has is refused, since whoever got that number later would read. `Withdraw { name, accounts }`: the owner. It ends what `Offer` began and lets go of the asks those accounts made, a page a block.
- `Store { name, node, sealed }`: the owner. It goes to the node `Vault` answers.
- `HeldValues { values, from }`: signed by a node halo places a secrets slot on; `from` null takes values `Store` sealed to that node, `from` a node takes a handoff, by the vault's node alone, of values that node held. `LostValues { values }`: the node holding them. `UntakenValues { values }`: the node they are sealed to. `Deleted { node, values }`: that node, or any account, or a node an account claimed, once halo places no secrets slot on it. A value named by a number that no longer stands is passed over, and one a node says it holds is listed for it to delete. `Unplaced { node, secrets }`: any account, or a node an account claimed, though `Lost` leaves nothing for it to do, refused while halo places a secrets slot on `node`; each named secret `node` still holds is no longer held, that one and one still sealed to it read as untaken, and any other is passed over, so a page sent again changes nothing. Each that moves a held value rewrites every open ask of its secret, a page a block, so the keys that asked hear it: a lost value puts each back to waiting for its value, and a value held again moves each waiting for it on, to admitted for an account the owner picked and to waiting for the owner for any other; an owner-waiting ask keeps its state. An owner's once-approval does not outlive the value it was for: an ask that has not heard yet is not answered.
- `Held { secrets, from }`, `Dropped { secrets }`: `HeldValues` and `LostValues` of number 0, for a vault from before numbers.
- `Ask { owner, name, to, why }`: signed by the device the answer is for, as its own account; refused for a secret not made, for an account that may not read it, and where its owner is to answer it and no program fills the approvals role. `Approve { id }`, `Decline { id }`: the secret's owner, as their approvals card sends them. The first answer stands: the same one again writes nothing, and the other one is refused saying what was answered, so a late press on a second device neither undoes an approval nor wipes a value already sent. The owner takes an approval back with `Close`. A declined ask stays `Declined` until one of them closes it. `Answer { id, sealed }` and `Unanswerable { id, why }`: signed by the node holding the value, for an admitted ask. `Close { id }`: signed by the key that asked, or sent by the secret's owner, who clears the ask of a device that is gone; an ask closed already, or gone with its secret, stays gone, and `Approve` or `Decline` of it is refused saying so.
- `Follow { owner, name }`: any account, or a node an account claimed, though secrets books it itself. It takes the next page of a secret's asks and readers along and changes nothing once all have followed.
- `Lost { node, limit }`: any account, or a node an account claimed, though halo has it sent. It changes nothing while halo places a secrets slot on `node`, and books its next page only where the scheduler ran it.
- `CarryOn`: any account, or a node an account claimed: the next page of what an upgrade began (`crates/sdk/moves`); nobody has to send it.
- Tag 6 (`SetInject`) is retired and does not decode.

## Queries

Answered for anyone, each bounded by its page: `Ref { owner, name }`, `Refs { owner, page }`, `Offered { account, page }` and `Shared { account, page }` (the secrets others let an account read, by name alone or each with its label; one read by a policy alone is in neither, since only ownership knows whom a policy admits), `OfferedTo { owner, name, page }`, `MayRead { owner, name, account }`, `Words { change }` (the notifications role's alone), `Vault`, `Holder { owner, name }`, `HeldBy { node, page }`, `Ask { id }`, `Asks { owner, page }`, `OpenAsks { owner, page }` (those not ended), `AsksOf { key, page }`, `Value { owner, name }` (the node holding the value, the node yet to take the one put in last, or why the vault does not have that one; all null where no value was ever put in, which is how a reader tells a new secret from one whose value is gone), `Values { node, page }`, `Sealed { node, page }` and `Deleting { node, page }` (each value with its number), `Unplaced { page }` (the nodes `v/` lists on which halo places no secrets slot; each page asks halo `PlacedSlot` for its nodes). `Vault` is one read, halo's `OpenSlot`. Tags 4 (`Inject`) and 12 (`Judge`) are retired and answer nothing. `Stored { node, page }` and `Waiting { node, page }` (deprecated) are refused: a node runs the vault code of before for as long as the new does not load there, that code asks for its values with these, and it would keep the secret's name as part of the value. What waits meanwhile the new code reads from `Sealed` as it is placed.
