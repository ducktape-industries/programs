# secrets

A secret is one value somebody needs again and nobody else should read: an API key, a token, a password. It has a
name under the account that made it, such as account 15's `github`. Its value is encrypted on the computer it was
typed on, kept by one computer of the network (the **vault**), and comes back encrypted to the one device that
asked. On the network only its maker, and whom the maker lets, can open it. Whoever runs the vault's computer could
look there too: say so to somebody who asks how safe it is, with whose computer that is.

So no agent ever sees a person's value, and none has to. An agent looks up what is there, sends the person to the
right screen, and asks them to approve who else may open it. The person alone types a value and opens one.

**Never ask for a value in a message, and never write one in an op or a command.** Everyone on the network reads
those, for good. Where somebody has pasted one already, tell them so at once: it is to be replaced where it is
used, and the new one put in here.

What doesn't belong here: a key or a login that the network's own agents think with is the model program's, whose
screen seals it to the computer that uses it. A document that only a few may read goes in a sealed folder of files.

## Keep a value for somebody

1. See whether it is here already: `{"refs": {"owner": 15, "page": {"after": null, "limit": 50}}}`, with their
   account's number, not yours.
2. Send them the Secrets screen, `duck://example-0a1b2c3d/@ducktape-industries/secrets`. There they press New
   secret, give it a name, and paste the value under it. That is all of it: the app seals the value and hands it
   to the vault. A secret is its maker's alone, so one that you made is yours, and none of theirs.
3. Before you say that it is kept, ask `{"value": {"owner": 15, "name": "github"}}`:

   | it answers | that means |
   |---|---|
   | `held` a node, `waiting` null | the vault has it |
   | `waiting` a node | the vault has yet to take it. A computer that is off takes it once it is back |
   | `untaken` a sentence | the vault doesn't have it, and why. They put the value in again |
   | all three null | no value was put in yet |

To change it, they paste a new one on the same page. For a value people share, change it first where it is used.

## Let somebody else open it

Its maker does this on the secret's page, Let someone open it, or signs the op, which you may put before them
through approvals:

```json
{"offer": {"name": "github", "accounts": [18]}}
```

Account 18 is told, finds it under Shared with you on the same screen, and opens it on a device of theirs whenever
they like. The maker is not asked again. Anyone may read whom a secret was offered to (`offered_to`), and
`shared` lists what others offered one account.

A whole team can be let in with an ownership policy that lists it: `set_access` with the policy's number as `read`.
Whoever joins the team later may ask too, and the maker approves each ask. So offer it to the few who need it at
any hour, and leave the policy for the rest.

`{"withdraw": {"name": "github", "accounts": [18]}}` ends it. It takes back nothing that was seen: when somebody
leaves, the maker changes the value where it is used, and then puts the new one in here.

## Without the app

The `ducktape` command does all of it on the person's own computer. Its owner, account 15, keeps a token:

```sh
ducktape query ducktape-industries/secrets '"vault"'            # the vault's key, or null
ducktape op ducktape-industries/secrets '{"create":{"name":"github","kind":"value","label":"GitHub token","access":{"read":null,"sign":null,"inject":null}}}' --land
sealed=$(ducktape seal ducktape-industries/secrets <the vault's key> 15/github)
printf '{"store":{"name":"github","node":"%s","sealed":"%s"}}' <the vault's key> "$sealed" | ducktape op ducktape-industries/secrets - --land
```

`seal` asks for the value unseen, or takes it from a file (`< token.txt`); it never stands in the command. To get
it back, on the computer that is to have it:

1. `{"ask":{"owner":15,"name":"github","to":{"device":{"recipient":"<key>"}},"why":"deliver"}}`, where the key is
   what `ducktape wallet recipient` prints.
2. The maker approves it, on the card approvals shows them or with `{"approve":{"id":7}}`. That goes for the
   maker's own asks as well, so that a stolen device opens nothing by itself. For an account it was offered to,
   there is nothing to approve.
3. `{"asks_of":{"key":"<the key that signed>","page":{"after":null,"limit":20}}}` lists the ask. Once it reads
   `answered`, `ducktape open <sealed> --to token.txt` writes the value to a file.
4. `{"close":{"id":7}}` takes the answer away again.

## Keep a value you made yourself

A password that an agent makes for something it sets up is the agent's own secret, which it offers to the person it
is for. It goes into `seal` straight from what makes it, in one line, since everyone reads what an agent's command
says and prints. Account 21, once it has sent `create`:

```sh
sealed=$(openssl rand -hex 24 | tr -d '\n' | ducktape seal ducktape-industries/secrets <the vault's key> 21/db-password)
ducktape call ducktape-industries/secrets "{\"store\":{\"name\":\"db-password\",\"node\":\"<the vault's key>\",\"sealed\":\"$sealed\"}}"
```

The computer that uses the password needs it as well, and you can't get it back from here (below). So put it there
in that same line, into a file its program reads.

## When a program or an agent needs the value

Nothing here hands one over. An ask is signed by a device's key, and an agent that programs run holds none; no op
puts a value into a request, a build or a program, and nothing signs with one. What does the job instead:

- **A command.** The person keeps the key on the computer that uses it, in a file or that tool's own login. You run
  the command there through workspace, so that it reads the key itself and prints none of it.
- **A service outside, asked often.** egress's guide says how one that wants a key is asked without the key ever
  standing in a request.

Say so when you are asked for "the token in secrets", and ask for the computer in place of the value.

## When a value does not come

| what you see | what to do |
|---|---|
| `"vault"` answers null | no computer keeps values yet. The validators' vote places this program on one for everyone, with halo's `PlaceOn` |
| the ask waits for the owner | its maker has a card in approvals. Send them its link |
| the ask waits for the value | none is in the vault: the maker puts one in, and the ask goes on by itself |
| an ask is `failed`, or `untaken` says why | read the reason: most often the value has to be put in again |
| the ask is refused: may not read this secret | its maker offers it to that account |
| the vault's computer is off | nothing is lost. What waits goes on once it is back. A computer gone for good takes the values it kept with it, and each maker puts theirs in again |

## Links

- `duck://example-0a1b2c3d/@ducktape-industries/secrets` opens the reader's own secrets and what others share with
  them. Send it to somebody who is to make one.
- `duck://example-0a1b2c3d/@ducktape-industries/secrets/secret/15/github` opens one: to put its value in, open it,
  or say who else may. Send it to its maker, or to whom it was offered. Anybody else reads that it isn't shared
  with them.
- `duck://example-0a1b2c3d/@ducktape-industries/secrets/ask/7` opens one ask. For an answer, the maker's card in
  approvals is the better link.

# Inside secrets

A value leaves the vault only to a person's device. Every decision is this program's, through the one judge the `Ask`
op runs. How a program may use a secret is not designed: the path that once put a value into an egress request's
headers or a compute run's env bound the judge to what a node said, and was removed.

## What is sealed

`Store`'s `sealed` is an age file to the X25519 form of the vault's ed25519 key. It holds borsh of (this program's id, bytes), and those bytes are borsh of (`<owner>/<name>`, the value): abi's `role::halo::Sealed` with a `Bound` in it. The node opens it for this program alone, and the vault keeps it for that secret alone, so a sealed value copied off the chain is worth nothing under another name. An answer's `sealed` is an age file to the key the ask named, and holds the value alone.

## Rows

- `s/` (owner, name) → `SecretRow { kind, label, access, created }`, an owned row of kind `secrets.secret`, claimed by the owner at `Create`. `Store`, `SetAccess` and the rest find it under the account that sends them, so no ownership policy lets anybody else write a value.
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

An ask is a delivery: `To::Device { recipient }` names the X25519 key the device opens the answer with, so that key rides in the frame the device's own key signs and no other program holds it, and `For::Deliver` asks for the value itself. It is asked by the device as its own account and refused for an account that may not read the secret: its owner may, each account the owner let read it with `Offer`, and whoever its `read` policy admits. `MayRead` answers the same for anyone who asks. An ask for a secret its owner has not made is refused (`not_found`): no read policy judged it and no owner would answer it. `To`'s tag 0 (a node) and `For`'s tag 0 (an inject) are retired and do not decode.

A pick is the owner's yes to every ask of that account: one made with `Offer` is asked nothing more of its owner. Its ask is `Admitted` as it is made where a node holds the value, and otherwise waits for the value (`WaitingValue`) and is admitted as it comes. Any other ask is one its owner answers: their own, so that a lost device opens nothing until another of theirs says yes, and that of an account only the `read` policy admits, whom the owner may never have seen by name. It waits for its value where no node holds one, or halo places no secrets slot on the holder any more, and then for the owner (`WaitingOwner`), who approves it once or declines it. An `Offer` to an account whose ask waits for the owner admits that ask. A `Withdraw` from one the policy still admits leaves an ask already admitted, and makes one that waits for its value the owner's to answer.

An account that may no longer read is stopped wherever its ask had come. `Withdraw`, and a `SetAccess` that changes who may read, forget every ask whose asker may not any more, ended ones too, since an answer that stayed would open again for an account let in anew. A policy can also change in ownership, of which secrets hears nothing, so `Approve` and `Answer` judge the asker once more, and the vault asks `MayRead` before it seals: an `Answer` the chain refuses still stands in its block with the sealed value in it. What a device was sent while its account might read cannot be taken back: the owner changes the value where it is used and puts the new one in.

## The owner's choice

An ask that waits (`WaitingOwner`, `WaitingValue`) is its owner's to answer unless they picked the account that asks, and the one place they answer it is approvals, the program the `approvals` role names. secrets asks it `Choice { program: secrets, key: <id>, approve: Approve { id }, decline: Decline { id } }` (`choice_key` in the contract, by which a view finds the request with approvals' `Choice`) with the owner as its one signer and why `<asker> asks for <name> on a device`, so it lists in the owner's Waiting and their card sends one of the two ops. `c/` holds the id while that choice is open. In the frame where `Approve` or `Decline` moves the ask out of waiting, secrets sends approvals `Settle { key, by: owner, approved }`, which closes the request; a refused op leaves it open. An ask closed or removed while it waits, or whose account the owner picks, sends `WithdrawChoice { key }`, and one that waits again (its value was lost after an approval) asks a new choice. Where no program fills the role an `Ask` that would be its owner's to answer is refused, since they could not.

Before choices an ask that waited was reported the owner's to the `notifications` role as object `ask`/<id>, reason `Waiting for you`. An upgrade asks a choice for each such ask (the walk "asks as choices") and withdraws that notice at the row's next `revision`; one answered, closed or moved before it is walked withdraws its notice the same way.

## Who is told

An account its owner lets read a secret is told so: secrets reports object `reader`, whose id is the hex of borsh ((owner, name), account), to that account with the reason `let in` at strength Alert, and answers `Words` for it: who lets them open which secret, its label, and the secret's own link, never a value. Letting the account out, or removing the secret, withdraws the notice.

## The vault

A vault keeps everyone's values, so a secrets slot counts as one only where halo's terms for it take everyone's calls: a call from anyone, naming no label. halo answers the newest such slot (`OpenSlot`). The validators' vote and the program's placers place such a slot, as a founding does on the founder's node. A slot its node's owner placed takes the owner's calls alone, and so does every slot of a node whose owner turns `Attach` off: it is sealed no value and handed none, whatever its id, until the vote or the placers open it (halo `Terms`). Where no slot takes everyone's calls there is no vault, and `Store` is refused saying so. Which computer keeps the values is the network's choice, so a slot stays the vault while its node is off or cannot run it, and a value stored then waits there.

A slot narrowed after it took values is the vault no more and gets no new one. What it holds stays held there, and it answers admitted asks with it, until there is another vault to hand it to. So narrowing a slot loses nobody's value, and neither does a node that is off or cannot run it for a while; taking the slot away does (halo's `PlacedSlot` answers none).

The vault is this program's code on the node. It follows the values sealed to its node (`q/<node>`), every ask (`a/`), halo's secrets slots open to everyone (`open_slots_key`, which `Vault` is read from), what it must delete (`x/<node>`) and what it holds (`b/<node>`). It sends each op with halo's `land`, which answers with the chain's verdict, and settles each value and each ask by itself, so one that fails never keeps the next from its answer.

- **A value sealed to it.** Whoever puts it in seals it to the node for this program, bound to its secret (What is sealed, above; `bound_to` in the contract). The vault opens it, takes it only where the secret it names is the one it was stored for, keeps it in its folder under the sha256 of (owner, name, number), and says `HeldValues`. One that does not open, or names another secret or none, it says `UntakenValues` of, with why, and `Value` answers that to the owner. One that is the vault no more still takes what was sealed to it, then hands it on.
- **An admitted ask.** An asker that may no longer read the secret is answered `Unanswerable`, with nothing sealed. Else the value is sealed to the key its device named and `Answer`ed. When it cannot be sealed, or the chain refuses the answer, the vault says `Unanswerable` with why. A value it holds by the chain but not in its folder it says `LostValues` of, so every open ask of it waits for the owner to put it again.
- **Another vault.** Once `Vault` answers another node, whether by a slot placed, opened, narrowed or taken away, the vault hands what it holds to it on `Hello::Hand`; that one keeps only a value whose number the chain says the handing node holds, and says `HeldValues` from it.
- **A value to delete.** The vault removes its file and says `Deleted`. The row waits for a vault that was off, so a removed value leaves its disk once it runs again.
- **A node halo no longer places** can say nothing, and where it was the only vault no other is there to say it, so the program lets go of its values itself. halo tells it by `Lost` when a slot was taken away or its computer left the network, and while `PlacedSlot` answers none there, each value the node held or was yet to take is lost, and what it was to delete is dropped, a page a block. A node that is down but still placed keeps its values until its slot is taken away.
- **A run that ended refused.** The halo hands it back: `Unfinished` after a load follows everything again, and `Unanswered` carries the rows that run was handed, which the vault takes up as it does new ones.

## Uses nothing makes

`Access { read, sign, inject }` names an ownership policy id for each, or null. `sign` and `inject` name uses nothing
makes, so `Create` and `SetAccess` refuse either policy and `Create` refuses a `Key`: no secret holds a permission
that would take effect unasked the day a program learns that use. A row written before the refusal keeps what it
holds until its access is next set.

## What a node or anyone sends

Every op of a person's acts on the sender's own secret, keyed by `sender_account`. The rest:

- `HeldValues { values, from }`: signed by a node halo places a secrets slot on; `from` null takes values `Store` sealed to that node, `from` a node takes a handoff, by the vault's node alone, of values that node held. `LostValues` comes from the node holding them, `UntakenValues` from the node they are sealed to. A value named by a number that no longer stands is passed over, and one a node says it holds is listed for it to delete.
- `Unplaced { node, secrets }` passes over a secret the node doesn't hold, so a page sent again changes nothing. `Held` and `Dropped` are `HeldValues` and `LostValues` of number 0, for a vault from before numbers.
- Each op that moves a held value rewrites every open ask of its secret, a page a block, so the keys that asked hear it: a lost value puts each back to waiting for its value, and a value held again moves each waiting for it on, to admitted for an account the owner picked and to waiting for the owner for any other; an owner-waiting ask keeps its state. An owner's once-approval does not outlive the value it was for: an ask that has not heard yet is not answered.
- `Follow`, `Lost` and `CarryOn` book their own next page, and any account may send them. `Lost` books one only where the scheduler ran it.
- Tags that decode no more: op 6 (`SetInject`), queries 4 (`Inject`) and 12 (`Judge`). `Stored` and `Waiting` are refused: a node runs the vault code of before for as long as the new does not load there, that code asks for its values with these, and it would keep the secret's name as part of the value. What waits meanwhile the new code reads from `Sealed` as it is placed.
