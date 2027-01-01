# ownership

Things people make here have an owner: a room, a message, a guarded folder, a repository. ownership keeps who
that is and whom else the owner lets change it, and refuses anybody else's change as it is made, whatever app or
command sent it. It says nothing about reading: everyone on the network reads what no program encrypts.

Three words carry all of it:

- An **item** is one such thing. Its one owner may always change it, hand it on, and say who else changes it.
- A **policy** is a rule its owner made: anyone may write, the owner alone, or the parties it lists. Each item
  follows one policy of its owner's, and one policy may stand over many items, so changing it changes them all.
  A new item follows its owner's `Only me` until they say otherwise.
- A **group** is a team: accounts under one name, and a manager who says who is in it. A policy can list it,
  and it can own things itself.

A listed party may change the item and no more: handing it on, and changing who writes it, stay with the owner.

Not everything is an item. A task or a shared page is anyone's to change. An agent is its manager's in
identity, a program's code goes with its name in programs, and a computer has its owner in halo.

## See who may change something

1. Find the item's key, the name ownership knows it by. The program that keeps the thing answers it:

   | item | where its key is |
   |---|---|
   | a folder or a file | files' `guard_key` with its path. `null` means that nothing guards it and anyone writes it: `guard` it first |
   | a repository and its settings | forge's `access` |
   | a room | chat's guide, `## Who reads a room, and who posts` |
   | an address of email | email's guide, `## Say who decides about an address` |
   | what you were just refused | the refusal |
   | anything else | its owner's `policies`, then `linked` for each: it lists all that follows that policy, by program and key |

   A key is bytes. Send the hex you were given, or `{"utf8": "guarded//shared/launch\u0000\u0000"}`. The bare name in
   its place is refused with the whole key.
2. `{"rule": {"of": {"item": {"program": "ducktape-industries/files", "key": "67756172…0000"}}, "lets": [30]}}` answers whose
   item it is and the policy that stands over it: its number, whose that is, its name and whom it lists.
3. Its `lets` answers for the accounts you name there: those of them that may write the item now, in person or as
   members of a team.

Tell a person the names and what each may do, never the numbers, with the policy's link beside it.

## Let somebody change one thing

Its owner sends `let_write`, which says only who comes and who goes, so what two people change at once both
stands:

```json
{"let_write": {
  "program": "ducktape-industries/files",
  "key": "67756172…0000",
  "name": "Launch folder",
  "to": {"amended": {"add": [{"account": 30}], "remove": []}},
  "like": null
}}
```

`name` is what a new policy is called, where none of the owner's says the same yet: the name people know the thing by.
Read whose number it is before you add it (identity's `find`), since a policy takes one that nobody has yet. Somebody
you take out who was not there comes back in `not_listed`, which is how a wrong number shows.

Later changes to the policy the item left no longer reach it. So where several things are to go to the same
people from then on, make one policy and put each thing under it, as below.

If the thing isn't yours, the op is its owner's to send: send it yourself first, and the refusal names whom
approvals has to ask.

## Make a team and give it something

1. Look first: `{"groups": {"page": {"after": null, "limit": 50}}}`. With two teams of one name, each is let into
   half of what the other is.
2. Make it, with whoever asked for it as its manager:

   ```json
   {"create_group": {"name": "Launch", "manager": {"account": 3}, "members": [3, 18, 30]}}
   ```

   It answers the team's number, here 4. Agents go in like people, by their account.
3. The owner of the things makes one policy for the team and puts each thing under it, by the number that
   answers. An item takes only a policy of its own owner's:

   ```json
   {"create": {"name": "Launch team", "write": {"listed": [{"group": 4}]}}}
   {"relink": {"program": "ducktape-industries/files", "key": "67756172…0000", "policy": 12}}
   ```
4. See that it holds, from their side: `{"rule": {"of": {"policy": 12}, "lets": [18]}}` with the number of somebody in
   the team.

From then on the team is the one list to keep. `{"set_members": {"group": 4, "add": [41], "remove": [30]}}`, which
its manager sends, counts at once for everything the team was let into. When somebody leaves for good, look too
for policies that list them by their own number: no change to a team takes them off those.

A team is no place to talk. chat's rooms are that.

What should outlive any one account is best **owned by the team**: hand it over with `transfer` and
`"to": {"group": 4}`. Every member then acts as its owner, and each alone may let others in or hand it on. Its
items follow policies of the team's own, which any member makes with `create_for`.

## Have others write all that somebody makes from now on

```json
{"set_default": {"scope": {"program": "ducktape-industries/files"}, "policy": 12}}
```

What the sender guards in files from then on follows policy 12. `scope` is one kind of thing, one program or
everything (`"global"`), and the narrowest wins. What is there already stays as it is: `relink` those. It speaks
of the sender's own things alone, so where a person asks for it, the person signs it, together with the `create`
before it, in one request in approvals.

## Hand something to a new owner

```json
{"transfer": {"program": "ducktape-industries/files", "key": "67756172…0000", "to": {"account": 30}}}
```

It counts at once. Nobody asks the new owner, and only they can hand it back, so have the owner's own word for
that very thing before you send it. Whoever was let in is out: the item now follows the new owner's policy for
new things, and it is they who let the others in again. An owner who has a guard (identity's `AddGuard`)
signs it with that, as they do `set_members` and handing on a team (`counts` of the contract). A repository goes
whole only with both its keys, its own and its settings'. `rule` shows that it went.

## Add an owner of the network

The people who own this network are a group: `{"group_with": {"of": "owners", "members": {"all": {"after": null,
"limit": 50}}}}` answers its number and who is in it. Its manager adds somebody with `set_members`. It gives them
what the network leaves to its owners, such as its model accounts, what every agent is told and its logo. It gives
them no vote: who casts one is valset's.

## When a write is refused

The refusal names the thing, whose it is, the policy that kept you out and the item's whole key, and then both
ways on: its owner signs this one op, or lets you in from then on. Ask for the second where you will write there
again, so that they are asked once. Where it says that nobody signs for the owner, a program or a computer owns
the thing, and that program's own ops are the way.

Ask rather than write a copy somewhere open: two versions of one thing cost its owner more than the wait.

## Links

- `duck://example-0a1b2c3d/identity/group/4` opens a team: its manager, who is in it and its policies. Send it
  when somebody asks who is in a team.
- `duck://example-0a1b2c3d/identity/policy/12` opens a policy: whom it lets write, and all that follows it. Send it
  with your answer to who may change something.
- `duck://example-0a1b2c3d/programs/policies` opens the reader's own policies in their Settings, where they make,
  change and retire them and choose what new things follow. Send it to somebody who would rather do it by hand.

A number that no team or policy has opens on words saying so.

# Inside ownership

The program fills the ownership role. What other programs ask of it, whichever program fills the role on their network,
is `crates/roles/ownership`; the rest of its ops and queries serve its own screens and the validators' vote. The kernel
asks it once per run that wrote owned keys (the kernel's `ownership::Ask::Guard`, which reaches `Program::kernel`,
never an `Op`): it records each new key's owner and the policy its owner's defaults choose, and admits a change or
delete only where the key's policy admits the actor. That comes after the run returns, so a program asks about a row it
has just made in a later run of its own.

Where the `access` program lists who reads a program, a policy says whom the list lets in, so what a computer is
answered there is read through this role too. A program that fills it implements the trait `followed`, or no computer
could keep such an answer.

A program sends `Record` for keys of its own. Each item that is `of` somebody names the owner of a row the program
writes with no claim (a plain `set`), since who writes those is not the owner's default to say, and says who else writes
it: with `Owner` their `Only me`, with `Listed` or `Anyone` a policy of theirs that says so. A row recorded already
stays as it is unless the program itself holds it. One `moved_from` another key takes that key's record with it.

## An item's key

Ownership knows an item by its program and the key its row was claimed at, and everyone who asks who
may write that item names the two. So the key is the program's contract, whatever table the row is
kept in: the program answers it from a function of its contract (chat `owned_key`, forge
`owned_repo_key`, files `guard_key`), a test of the program holds its bytes, and no reader builds one
from a table. A program that moves such a row keeps its records under the key they have.

## Changing a policy

`Amend`, `Regrant` and `LetWrite` say only what is to change, and ownership changes the policy as it stands, so what
two people change from what each read a moment before both stands.

`LetWrite` links the item to a policy of its owner's that lets just those parties write, and makes one
only where there is none: the one `like` names, for a sender that saw it say so and would have the item go with that
one's others, else the first that `SAYS` finds. `SAYS` keeps each policy that isn't retired under a hash of its owner
and of whom it lets write, whatever its name, so finding one reads no other. An upgrade fills it in for the policies
made before it (`src/upgrade.rs`); until that walk has passed one, an item gets a policy of its own beside it.

With `whole` it says who may write an item in place of whoever its policy lets write, and leaves
the policy and its other items alone. The item's owner sends that, and so does the program whose key the item is, for the
owner that program has heard: files sets a path's guard and its writers in one op of its own that way, all or none, and
the owner signs that one op. The program sends it in its own message, as its own account: an op it carries for somebody
else, as connect and crosspond carry other accounts' ops, is that account's, who must own the item. Ownership can't see
whom a program heard, so a program that sends it checks its sender against the item's owner first, as access has the
program of a key do for its list. With `amended` it is the owner's alone. `AmendItem` and `SetItem` are its two halves as
callers built before it send them, and run its function.

A change that is already so applies and writes nothing, no revision either. A retired policy still governs the items
on it and still takes a change. Whoever may not make a change is told so before they are sent to its owner, with whom
the list does name, and nobody is asked to sign a change that takes out nobody (the role's `takes_out_nobody`, whose
words `files_set_list` uses too).

## What a refusal says

`src/refusals.rs` words them all. A refused write names the item's key whole, which its owner needs for `LetWrite`,
`Relink` and `Transfer`, and whom to ask, through the program that fills the approvals role (`program`'s
`Env::ask_to_sign`). Where the policy is one the item's owner made, it says too that `Amend` of it lets the writer into
every item it governs. An op on a policy, an item or a group that is another's ends the same way. Whom to ask is
worded once, by the role's `asked_to_sign`, for this program and for any other that refuses an op as
someone else's to send: hand it the `Party` that may. Where identity says that the account is a program's own, a
resource's, a computer's or another network's, it says that nobody signs for it (identity-role's
`nobody_signs_for`).

`SetDefault` with a policy that is not the sender's sends nobody to that policy's owner, whose signature on it would
set the owner's own default. It sends whoever asked the sender to this op, or, where the number is a team's, to the
`Create` of a policy that lists the team. `Switch` to another owner's policy names nobody to ask either. The default is
its sender's own, so an agent that sends one for a person sets its own: the trait `deeds` says so of it
(`src/deeds.rs`), and harness tells the agent.

## What a policy reads as

An op names a policy or a group by its number, which tells whoever is asked to sign it nothing. So its description
carries each as a link (`policy/<id>`, `group/<id>`, `src/links.rs`), which `LinkPreviews` answers by the link_previews
contract (`store::labels`): a policy as who may write by it now, with its name after that (`only ada (account 9) may
write · Only me (#2)`), since a name says nothing of what it lets in. One whose items were switched reads as who may
write them since. An app that does not ask shows the number.

A name is for people and finds nothing. Three are given by the program itself: `Only me`, `Open`, and `Rule set by an app`
for a list that a program keeps for an owner (`Rule::List`), such as the one that lets conversations take out the files
of a message. The program's own key for the list (`at`) is kept in `converted/` beside the policy's number, which is how
the next item on that list comes to the same policy whatever its owner calls it or changes in it. Earlier builds made the
name of that key, account numbers and ids included, so an upgrade names those anew (`name_lists`) and leaves each that its
owner has named.

## Handing records over

A program that hands owned rows to another program moves their records with them, owner, policy
and kind kept. The giver, in its own message as its own account, sends `Offer { to }` (until
`Withdraw { to }`); the taker writes each row unclaimed and, likewise as itself, sends
`Take { from, keys }`, each pair the giver's key and a key of its own that has no record. A key
the giver keeps no record of is passed over, and once its record left, the giver deletes its
key with nothing guarding it. Chat hands its message ids and custom emoji to conversations so.

## Hearing of a hand-over

`Transfer` changes who owns a key without the key's program running. A program that keeps something by its keys'
owners implements the trait `resource` and is told by its op `ChangedHands { key }` (`Resources::changed_hands`):
each `Transfer` of a key of its sends it one. The op says which key; its owner now is the role's to say, by the
`Rule` of that item, so the program reads it there and needs no check of who sent the op. Its refusal never undoes the
hand-over, and nor does a program that doesn't implement the trait. A claim, `Record` and `Take` are the
program's own doing and tell it nothing. forge lists each repository under its owner this way.

A program built before the trait told it sends `Watch { deliver }` once, in its own message as its own account, and
hears `deliver ++ borsh(KeyEvent::Transferred { key })` for the same. `deliver` is the opening byte of the program's
own op that takes the event, and an empty one stops it. `Watching { program }` answers the bytes a program watches
with, and a renamed program goes on watching under its new id. A program that does both hears each hand-over twice.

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
  writes what a policy listing the group lets it write. Its manager is an account, another group
  (any of its accounts manages) or the vote. What a group is already writes nothing.
- **Vote** (`Party::Vote`): the validators' vote, sent as a valset `Motion::Role` for the
  ownership role. It acts as every party in these ops: it manages any group, edits any policy
  and relinks or transfers any row. A frame that writes a guarded row is judged as before.

## The network's owners

`NameOwners { group }`, the validators' vote alone, names the group whose members own this
network, and `Owners` answers it (null until one is named). It is the one fact a program its
owners manage starts from: harness, model and profile ask it at each op
(`ownership_role::network_owners_or`) and keep no group of their own, and speech asks it where its
params name no account, so a program added years after the founding has its owners with no op sent
to it. A founding names the founder's group. The vote alone changes which group it is; who is in it
is its manager's to change (`SetMembers`). On a network founded before
`NameOwners`, harness, model and profile each go on with the group the vote had named to it, until
the vote names one here. Where it had named none, their owners are refused until it does, each
refusal naming the vote.

## Revisions

One network-wide edit sequence stamps each policy write and each group write with its next number, and a change that
writes nothing takes none. files keeps the revision it last acted at for a folder's read policy, and so sees any change
of whom that policy names by one query (`Rule`'s `revision`, which goes along with every switch). Rows written before
the sequence read stamp 0.

Tiers are presets made of groups, not fixed kinds. A network that wants owners and members makes `owners` managed by
the vote and `members` managed by `owners`; a row owned by `owners` and linked to a policy listing `members` is written
by both, and managed only by owners.
