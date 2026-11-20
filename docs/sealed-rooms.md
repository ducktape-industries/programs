# Sealed rooms on MLS

A sealed room is a direct room between two people, or a members-only room of people, whose posts
are MLS (RFC 9420) application messages to the room's group, one leaf per reader's device. chat is
the Delivery Service: it keeps the group's commits, Welcomes, KeyPackages and posts, and checks
their framing and the leaf table. identity is the Authentication Service: it holds each device's
key-signed entry. Every device does its own crypto with openmls (`crates/vendor/openmls`).
Participation still shows: who posts, when, how much, reactions and thread shape.

## What it guarantees

- Only a device that is a leaf of the group at a post's epoch opens it. chat, the validators and
  anyone holding a block see ciphertext.
- A device joins at the epoch whose commit added it and reads from there on. Posts from before it
  joined don't open on it (MLS's own rule; a history sync for new devices is left to a later
  job and needs no breaking change: it would be one more application message kind).
- A device removed by a commit opens nothing posted after that commit. A device whose key
  identity no longer holds, or whose chat entry went, is removed before the room takes another
  post.
- A room with an agent among its readers is never sealed: an agent runs on the network.

## Devices: identity's device record

A person's signing key (a device: `identity::Get` holds it) carries a record with one entry per
program that keeps device keys on it: `PublishDeviceEntry { kind, program, agreement_key,
mls_signature_key, signature }`. `signature` is the device key's own signature, under
`ducktape/view-sign/v1`, over `device_entry_statement(program, chain id, account, key,
agreement_key, mls_signature_key)`: what a view's `key.sign` signs for its own program, so only
chat's view publishes chat's entry. Publishing again replaces the entry. `RetireDeviceEntry`
drops one; `remove_key` and `revoke` drop the whole record. Each drop is logged in identity's
removal log (`Removals`), which chat sweeps. `Devices { account, page }` lists an account's
records; `Device { key }` reads one.

chat's entry holds the device's X25519 agreement key (the key old wraps were sealed to, kept so
pre-MLS history still opens) and its Ed25519 MLS signature key. chat counts an entry only on a
person's device (`kind: Person`, held by a User account): KeyPackages, commits and every check
below read that one rule (mls-groups' `Admits::People`; files passes `PeopleAndNodes` for its
company folders, which also seats a `Node`-kind device). browser-view keeps its own entry
for its sync between devices (`crates/app/browser-view/src/sync.rs`).

## KeyPackages

`PublishKeyPackages { key_packages, last_resort }` publishes one-time KeyPackages, and a
last-resort one that replaces the device's last, for the device whose key signs the frame. Each
is of cipher suite 1, its leaf signs with the device's chat MLS key, and its basic credential is
`chat::credential(chain id, account)`. An add takes a one-time one up; it takes the last-resort
one only once none is left. KeyPackages are kept under the MLS key they were made for, and
`KeyPackages { devices }` answers, for each device, one under its current key, so a device that
replaces its entry is never added with a stale one. chat-view (through mls-view) keeps 8 one-time ones and a last-resort one, and
publishes 8 more when chat offers it only its last resort.

## The group

`Group { channel_id }` answers the room's group: `group_id = chat::group_id(chain id, channel)`,
its epoch, its leaves (device key, account, MLS key, and `added`, the epoch whose commit added
the leaf, whose Welcome it joins by), whether it is Behind, and the accounts seated since its last
commit.

- `SealGroup { channel_id }` seals a room for good, or gives a room sealed before MLS its group.
  The device that signs it, a reader's with a live chat entry, becomes leaf 0 at epoch 0. The
  other readers count as seated, so the room is Behind until a commit adds their devices.
- `Commit { channel_id, commit, welcome }` moves the group to its next epoch. `commit` is an RFC
  9420 PublicMessage at the current epoch from the signing device's own leaf, its path leaf (if
  any) under that device's current chat MLS key, its proposals by value, adds and removes only.
  Each add is a KeyPackage a reader's device published here; a device whose old leaf the same
  commit removes may be added again in it. After it every leaf is a reader's live device that
  hasn't asked to rejoin (`Rejoin`, below), and every device of an account seated since the last commit that holds
  KeyPackages is a leaf. A commit that adds carries the Welcome. It clears Behind.
- A room goes Behind when its readers move (`SetMembership`, joining or leaving a members-only
  room) or when `Sweep { limit }` reads an identity removal of a device one of its leaves holds.
  Anyone may sweep; it reads at most `limit` log entries a run and says whether the log goes on.
  `Swept` answers how far chat has swept and where the log ends, so a device sweeps only when
  chat is behind.
- `PostMls { channel_id, message_id, thread, message }` (and `PostMlsAlsoInChannel`) posts a
  PrivateMessage at the current epoch, from a device that holds a leaf of the group. It is
  refused "commit first" while the room is Behind and "sweep first" while chat has not swept the
  removal log to its head, so nothing is sealed to a group that still holds a gone device.

`mls-check` (`crates/lib/mls-check`) is how chat reads the bytes: a KeyPackage's suite, leaf key
and credential; a commit's group, epoch, committer, path leaf, adds and removes; an application
message's group and epoch. It decrypts nothing.

## Reading

`MlsSealed { channel_id, after, limit }` answers the room's MLS posts past seq `after`, in seq
order with thread replies among them, each with its author, message id and epoch. `Commits {
channel_id, from, limit }` answers the commits from an epoch on, and `Welcome { channel_id, epoch
}` the Welcome a commit carried. A device catches up by applying commits in epoch order,
interleaved with the posts by seq, so each post opens at its epoch. Every other read shows a
sealed post as `chat::SEALED` ("🔒 Sealed message"); `TextSearch` and `TagSearch` leave sealed
rooms out.

The plaintext of a post is `Said { message_id, blocks }` (chat-view `sealing.rs`), so a post's
text is bound to its id. A device keeps what it opened, sealed under its own store key, since
MLS lets each message key be used once.

## Rooms sealed before MLS

A room sealed with the earlier scheme (`Seal`, `Rekey`, `Wrap`, per-epoch keys wrapped to each
device's X25519 key) keeps its wraps and its ciphertext. `Sealed { channel_id, seqs }`, `Wraps {
channel_id, devices }` and `Sealing { channel_ids }` still answer them, and a device holding its
X25519 key opens them as before. Those ops are gone: the room takes no new post until a device
gives it a group with `SealGroup`, and from then on it is an MLS room.

## In the app

chat-view keeps one MLS store per device (mls-view), sealed under a secret only that view holds, and
publishes its chat entry at a press (`key.sign` needs one). Before each post it sweeps if chat is
behind, commits when the room is Behind or owes its first commit, and only then posts. A direct
room with a peer who has no chat entry yet stays open and says so.

A Welcome the chain can't check may not open on the device it adds. That device sends `Rejoin {
channel_id }`: chat marks its leaf rejoining and the room Behind, so the next commit removes that
leaf and adds the same device again by a KeyPackage it holds. Only that room changes; the device
keeps its key and its place in every other room, and reads that room from the new Welcome on.
