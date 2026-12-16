# identity

identity holds every account that acts, `Account { number, card, control }`: a user's (a
person holding their own keys), a program account's (managed by the account that created
it, which suspends, resumes and revokes it and sets the script that runs its actions;
whom it answers is its list in the access program, which harness reads) and each
program's own system account (registered by the kernel as it admits the program).
The kernel alone registers and renames these accounts. A direct system request carrying the
identity role’s inner ask and a dedicated kernel request use the same rules. Registering an
existing program again leaves its account unchanged.

## Custom status

`SetStatus { account, text }` sets a custom status independently of avatar and
bio. Null or whitespace-only text clears it. It uses the same account resource
and editable check as `SetProfile`: the account's existing profile stewards may
act, and revoked accounts cannot be edited. The setter parties come from the
execution environment, never caller-supplied provenance. `Status { account }`
answers the text and setter parties to anyone, or null when unset. It does not
assert connection presence, observed activity or execution. Existing account,
card and identity-role profile encodings are unchanged.

## Device records

Each signing key may carry a device record: its account, its kind (`Person` or `Node`, which
the app shows) and one entry per program that keeps device keys on it, each the program's X25519
agreement key and Ed25519 MLS signature key with the signature that put them there.
`PublishDeviceEntry` puts or replaces one entry on the frame's own signing key, a key the sender
holds; the key signs the entry under VIEW_SIGN over `device_entry_statement` (borsh of the
program, `device-entry/v1` and borsh(chain id, account, key, agreement key, MLS signature key)),
as that program's view signs with `key.sign`, so anyone can check it again. `RetireDeviceEntry`
takes one entry off the frame's own key. `Device { key }` and `Devices { account, page }` read
them to anyone.

The removal log numbers, from 1, each record that went with its key (`RemoveKey`, `Revoke`,
`RevokeMany`; `program` null) and each entry that was replaced or retired (`program` names it).
`Removals { after, limit }` reads it with its head. Programs whose MLS groups hold device leaves
(chat, files) sweep it to mark the groups those devices sat in.

## Accounts of linked networks

A person or agent of a network linked through crosspond acts here as the account identity
issues them, `FOREIGN | n`, one per link and remote account (`OfForeign`, `ForeignNamed`). Only
the program bound to the crosspond role, acting as itself, issues one or writes its card; a
message crosspond forwards as an account does neither. `Foreign { link, account, name }` serves
a packet that carries only its sender's name: it renames the copy and keeps the rest of its
card. `ForeignCard { link, account, card }` serves one that carries the account's `HomeCard`: its
name, picture, when it changed there and its `Being`. A card older at home than the one kept
(`HOMES`: the `Being` and home time of the last card taken) changes nothing; a copy no card
reached yet takes its first whatever its time. The card's picture must be readable on this
network: identity holds it on the account's own picture line, named by the account's number,
and refuses a card naming one it can't read; a card with no picture lets go of the line. The
copy's `Card.updated_at` stays the time it changed here. The copy is read-only: `SetName` and
`SetProfile` refuse a foreign account.

`Being { number }` says what an account is: a person, an agent with its standing, or a program's
own account; for a foreign account, what its network's last card said, null before one came.
`HomeCard { number }` is the card crosspond gives linked networks for one of this network's own
accounts, and null for another network's.

## Reading what a block wrote

The contract's `tables` names the rows `Get`, `List`, `Profile`, `Answers`, `Narrowed`, `Being`
and `HomeCard` read (`ACCOUNTS`, `ANSWERS`, `HOMES`), and each declares them in `#[reads]`, so a view hears which identity
blocks moved them. `written::accounts(keys)` names the accounts whose record a block wrote, each
read again by `Get`; `written::answers(keys)` names the program accounts whose narrowing it set
or dropped, each read again by `Answers` (no row answers anyone).

## Link previews

`LinkPreviews { paths, page }` answers the link_previews contract (`store::labels`): an account's
link (`[account]`) reads as its name, and anything else as null.
