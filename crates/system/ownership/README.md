# ownership

the ownership role: who may write each owned key a program holds. The kernel asks it
once per run that wrote owned keys (the kernel's `ownership::Ask::Guard`, which reaches
`Program::kernel`, never an `Op`); it records each new
key's owner and the policy its owner's defaults choose, and admits a change or delete
only where the key's policy admits the actor. Its owners' ops: `Create`, `CreateFor`, `Edit`,
`Amend`, `Regrant`, `Retire`, `Switch`, `Relink`, `AmendItem`, `Transfer`, `SetDefault`; and
`Adopt`, which a program sends to record owners for owned rows of its own that no claim
recorded: those it kept before the guard, each on the policy matching what the access program
enforces for it today (its one-time `AdoptOwners`), and those it writes with no claim (a plain
`set`) since who writes them is not the owner's default to say, each on one policy per list it
names; and `Offer`, `Withdraw` and `Take`, by which a program hands the records of its
keys to another as it hands their rows

## An item's key

Ownership knows an item by its program and the key its row was claimed at, and everyone who asks who
may write that item names the two. So the key is the program's contract, whatever table the row is
kept in: the program answers it from a function of its contract (chat `owned_key`, forge
`owned_repo_key`, files `guard_key`), a test of the program holds its bytes, and no reader builds one
from a table. A program that moves such a row keeps its records under the key they have.

## Changing a policy

Two people, or one person on two devices, change the same policy from what each read a moment
before. What both changed stands, because an op says only what is to change and ownership changes
the policy as it stands:

- `Amend { policy, name, add, remove }` adds and removes parties and renames.
- `Regrant { policy, name, to, add, remove }` picks anew who may write: anyone, the owner alone, or
  the parties listed, which are those it lists now, less `remove`, plus `add`. Two who narrow an
  open policy at once both have their person on it.
- `AmendItem { program, key, name, add, remove, like }` lets a party write one item, or stops
  letting them, and leaves every other item on its policy as it is: the item links to `like` where
  that policy of its owner's still says exactly what the item is to say, else to a new one called
  `name`. A sender names the policy it saw say so (policy-view `link::Act`); one that changed
  or was retired since is passed over.

`Edit` writes a policy whole, its name and everyone who may write, and a list sent whole was read
earlier, so it lets back in whoever was taken away since. It is for a sender that means to say all
of it.

A change that is already so applies and writes nothing, no revision either: the same change again,
`Retire` of a policy retired already, the same `Switch`, `Relink` to the policy an item is on,
`Transfer` to the one who owns it. A change to a policy whose items were switched to another would
reach none of them, so it is refused naming that one, as is retiring it. A retired policy still
governs the items on it and still takes a change.

Two may take out one party at once, so taking out whoever is not there applies, and the answer names
them: `Amend`, `Regrant` and `AmendItem` answer `Amended { not_listed }`, `SetMembers`
`MembersSet { not_members }`. A number that was a guess shows there. Whoever may not make the change is
told so before they are sent to its owner, with whom the list does name, and nobody is asked to sign a
change that takes out nobody (the contract's `absent`, whose words `files_set_list` uses too).

## What a refusal says

A write the guard refuses names the item, whose it is, the policy that kept the writer out and the
item's key whole, which its owner needs for `AmendItem`, `Relink` and `Transfer`. It names whom to
ask, through the program that fills the approvals role (`program`'s `Env::ask_to_sign`), and the
two things they can sign: this one op, or an `AmendItem` that lets the writer into this item from
then on. Where the policy is one the item's owner made, it says too that `Amend` of it does so for
every item it governs. An op on a policy, an item or a group that is another's ends with whom to ask
the same way. An account number is not always someone who can sign: identity says what the account
is, and where it is a program's own, a resource's, a computer's or another network's, the refusal says that nobody
signs for it (identity-contract's `nobody_signs_for`). `src/refusals.rs` words them all; whom to ask
is worded once, by the contract's `signer::asked_to_sign`, for this program and for any other that
refuses an op as someone else's to send: hand it the `Party` that may.

`SetDefault` with a policy that is not the sender's sends nobody to that policy's owner, whose
signature on it would set the owner's own default. It says what a default takes and sends whoever asked
the sender: to this op, or, where the number is a team's, to the `Create` of a policy that lists the
team. `Switch` to a policy of another owner's is refused the same way, with no one to ask.

## What a policy reads as

An op names a policy or a group by its number, which tells whoever is asked to sign it nothing. So its
description carries each as a link of this program's (`policy/<id>`, `group/<id>`, `src/links.rs`), and
`LinkPreviews { paths, page }` answers the link_previews contract (`store::labels`) for them: a policy as
who may write by it now, with the name its owner gave it after that (`only ada (account 9) may write ·
Only me (#2)`), since a name says nothing of what it lets in, and a group as its name and number. One
whose items were switched reads as who may write them since. An app that does not ask shows the number.

## Handing an item over

An item links to a policy of its owner's. `Transfer { program, key, to }` changes the owner, so it
moves the item to the new owner's policy in the same op: the one a new item of theirs gets, by
their most specific default (`SetDefault`), else their Only me. The former owner's policy no longer
lets anyone write it, and no `Edit`, `Amend`, `Regrant` or `Switch` of that policy reaches it: they, and whoever they
had let in, write it only where the new owner's policy lists them. The new owner links it to
another policy of theirs with `Relink`.

## Handing records over

A program that hands owned rows to another program moves their records with them, owner, policy
and kind kept. The giver, in its own message as its own account, sends `Offer { to }` (until
`Withdraw { to }`); the taker writes each row unclaimed and, likewise as itself, sends
`Take { from, keys }`, each pair the giver's key and a key of its own that has no record. A key
the giver keeps no record of is passed over, and once its record left, the giver deletes its
key with nothing guarding it. Chat hands its message ids and custom emoji to conversations so.

## Hearing of a hand-over

`Transfer` changes who owns a key without the key's program running. A program that keeps something
by its keys' owners sends `Watch { deliver }`, in its own message as its own account
(`ownership::watch`, which sends nothing where it watches already): from then on each `Transfer` of a
key of its sends it `deliver ++ borsh(KeyEvent::Transferred { key })`. `deliver` is the opening byte of
the program's own op that takes the event, and an empty one stops it. The event says which key; its
owner now is `Record`'s to say, so a program reads it there and needs no check of who sent the event.
A refusal of the message never undoes the hand-over. A claim, `Adopt`, `Moved` and `Take` are the
program's own doing and tell it nothing. `Watching { program }` answers the bytes a program watches
with, and a renamed program goes on watching under its new id. forge lists each repository under its
owner this way.

## Parties

An owner, and each party a `Listed` policy names, is an account, a program (which acts as its
account), a foreign account, a group or the validators' vote.

A program an op or query names, as the program whose key it is, an owner, a party, a scope, or
the giver or taker of a hand-over, is read as the id that program runs under now, which the
programs role answers for one id at a time: an id a rename moved away from reaches what the program
keeps now, and an id listed again is itself. A rename is the same work whatever number of rows name
the program: a policy, a default, an offer and a watcher stay where they were kept and are read
through `NAMES` (`store::Renamed`), and a record through `FOLLOWS` and `MOVED`, moving at its next
write.

- **Group** (`Party::Group(id)`): a named set of accounts with a manager. Any account it lists
  acts for it: writes the rows it owns, edits, relinks and transfers them and its policies, and
  writes what a policy listing the group lets it write. `CreateGroup { name, manager, members }`
  makes one, for any account, under any manager that exists, as handing it over in the next op would
  (each member exists), and returns its id;
  `SetMembers` adds and removes accounts, `AmendGroup` renames it, hands it to another manager,
  or both, and `EditGroup` says its name and manager whole, each by the manager. What a group is
  already writes nothing. A manager is an account, another group (any of its accounts
  manages) or the vote. Queries: `Groups` (every group with its number, name and manager, a page at
  a time: where a team a person calls by its name is found), `Group`, `Members` (a page), `InGroup`.
- **Vote** (`Party::Vote`): the validators' vote, sent as a valset `Motion::Role` for the
  ownership role. It acts as every party in these ops: it manages any group, edits any policy
  and relinks or transfers any row. A frame that writes a guarded row is judged as before.

`CreateFor { owner, name, write }` makes a policy for an owner the sender acts as, so a group's
rows link to the group's own policies (`Relink` keeps an item on its owner's policies).

## The network's owners

`NameOwners { group }`, the validators' vote alone, names the group whose members own this
network, and `Owners` answers it (null until one is named). It is the one fact a program its
owners manage starts from: harness, model and profile ask it at each op
(`ownership_contract::network_owners_or`) and keep no group of their own, and speech asks it where its
params name no account, so a program added years after the founding has its owners with no op sent
to it. A founding names the founder's group. The vote alone changes which group it is; who is in it
is its manager's to change (`SetMembers`). On a network founded before
`NameOwners`, harness, model and profile each go on with the group the vote had named to it, until
the vote names one here. Where it had named none, their owners are refused until it does, each
refusal naming the vote.

## Revisions

One network-wide edit sequence stamps each policy write (`Create`, `CreateFor`, `Edit`, `Amend`,
`Regrant`, `AmendItem` where it makes one, `Retire`, `Switch`, a migration) and each group write
(`CreateGroup`, `EditGroup`, `AmendGroup`, `SetMembers`) with its next number. `Revision { policy }` answers the largest stamp on the policy, on each policy its
switches lead to, and on each group those name as owner or writer. A program that keeps the
revision it last acted at (files, for a folder's read policy) sees any change of who that policy
names by one query. Rows written before the sequence read stamp 0.

`SwitchedInto { policy, page }` answers the retired policies switched into one, so a reader
that lists what a policy covers asks it for the policy and for each one found, in turn.

Tiers are presets made of groups, not fixed kinds. A network that wants owners and members
makes `owners` managed by the vote and `members` managed by `owners`; a row owned by `owners`
and linked to a policy listing `members` is written by both, and managed only by owners.
