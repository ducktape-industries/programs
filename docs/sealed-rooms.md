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
  joined open on it only through its own account's archive (Your devices and history, below);
  no other account's device opens them.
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
company folders, which also seats a `Node`-kind device).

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

## Your devices and history

An account's devices for a program form one more MLS group, its device group, kept beside the
rooms at `devices/<program>/<account>/<generation>` and checked as a room's group is, with that
account as its only reader. `SealDevices { program, generation }` starts generation 0 from a device
of the account, which becomes leaf 0. The next generation starts only once no leaf of the current
one is a live device of the account (its key and MLS key are the account's entry in identity):
when the last device is gone or lost its MLS state, a new device starts the group again, and the
old generation's archive stays with the devices that held it. `CommitDevices { program, commit,
welcome, chain }` commits to the current generation as `Commit` does to a room, and carries
`chain`, the archive key of the epoch it leaves sealed under the archive key of the epoch it
makes, kept at that epoch (`ArchiveChain`). A device that joins the device group at any epoch
walks the chain back to every earlier archive key of that generation. `DeviceGroup` answers the
current generation and its group.

When a device enters an epoch of a room, it keeps the room group's state from before it opens any
post of that epoch, and sends it beside its reads, never holding a read for it: `Archive {
resource, epoch, generation, devices_epoch, sealed }`, the state sealed under the current device
group's archive key of `devices_epoch`. The writer holds a leaf of the room and of its account's
current device group; the first row for (room, account, epoch) stays and a later one is taken
without writing, since every device of the account enters the same epochs. `Archived` answers an
account's rows of a room from an epoch to the room's readers. Another device of the account opens
that epoch's posts from the row, its own account's posts included (openmls's virtual-clients-draft
feature decrypts a post from the snapshot's own leaf), and processes the commit that leaves it.

The client side is one library, `crates/sdk/conversations-sealed`, over mls-view's `Device` and mls-keys' `Keys`, so any
client that signs keeps the same rows (chat-view is one). Its keys and seals:

- The archive key of device-group epoch d is the group's RFC 9420 exporter at d,
  `MLS-Exporter("conversations archive", "", 32)`; the device group's place is
  `devices/<program>/<account>/<generation>`.
- Every seal is XChaCha20-Poly1305 under that key, a random 24-byte nonce before the ciphertext, with
  a label as associated data: `archive chain <device group place> <d>` for the chain link made at d,
  and `archive <room key> <account> <epoch>` for an archive row.
- An archive row's plaintext is `mls_member::Member::snapshot` of the room: borsh of the group id and
  the openmls storage entries keyed by it plus its own leaf's encryption key pair, as openmls 0.9.2's
  memory storage writes them. `mls_member::Past::open` loads it into a fresh openmls provider.

## Account leaves

An account may hold one leaf in a room for all its devices instead of one per device. The leaf is
the device `account/<program>/<account>`, and its Ed25519 signature key is a fact of the account's
device group, kept beside it in mls-groups rather than in identity.

- `AccountKey { program, generation, epoch, mls_signature_key, sealed }` sets that key, from a
  device holding a leaf of the current device group at its current epoch. `sealed` is the signing
  key sealed under the device group's archive key of that epoch, so every device of the group, and
  one that joins later through the archive chain, signs the account leaf. A new key replaces the
  old one and drops the KeyPackages held under it.
- `PublishAccountKeyPackages` publishes a batch of the account leaf's KeyPackages from such a
  device, with its KeyPackageUpload sealed under the device group's archive key of the current
  epoch. `AccountUploads` answers the uploads in order, so every other device of the account
  retains each package's seed and opens a Welcome to it.
- A commit of the account leaf is framed by any device holding a leaf of the account's device
  group (`mls_groups::acts_for`); a commit must add a leafless reader's account leaf once it has
  KeyPackages.
- The devices share the account leaf's sender ratchet, so its posts go as `PostAccountMls` with
  the generation id openmls gives each one (`create_unconfirmed_message`). The first post at a
  generation id of an epoch stays; a device refused there hears the other's post, which moves its
  ratchet on, and posts again. It confirms its own post only once the chain took it.
- `Rejoin` from a device of the account's device group marks the account leaf rejoining, so the
  next commit adds the account leaf again by one of its KeyPackages.
- Removing a device of the account's device group retires its account key (`Sweep`). The account
  leaf is then no live device: a commit removes it, or adds it again by KeyPackages under a new
  key, and no post lands in a room that holds it. A device of the group sets the new key only once
  the group has committed the removed device out, and rotates the account leaf in place: a commit
  of the account leaf whose path carries the new key (openmls `build_with_new_signer`), under the
  device group's new emulation epoch, which the removed device never held.
- The key signs only MLS content, never a chain frame: each device's own signing key frames.

## In the app

chat-view has one MLS member per device, which the app host holds in chat's own store and opens in a
turn chat asks for (`key.mls`, `key.mls_turn`; mls-keys' `Hosted`), and it
publishes its chat entry at a press (`key.sign` needs one). Before each post it sweeps if chat is
behind, commits when the room is Behind or owes its first commit, and only then posts: each post of
a sealed room is one conversations-view hands chat over its frame (`POST`), and chat opens the
sealed rows that view asks for (`SEALED_OPEN`). A direct
room with a peer who has no chat entry yet stays open and says so.

Once a device follows its device group, it moves its account to the account leaf
(`conversations_sealed::account`). It registers the device group's emulation epoch, sets
`AccountKey` only while every leaf of the device group advertises the virtual-client component
(a device on an older app never does, so its account keeps one leaf per device), retains the
other devices' uploads and publishes account KeyPackages. A device whose own leaf doesn't
advertise it yet commits a self-update to the device group that does. A room's plan
(`conversations_sealed::room_plan`) takes an account with an `AccountKey` row as its account
leaf once that leaf is in the group or has KeyPackages. A commit never removes its committer's
own leaf (RFC 9420), so a device of a moved account adds the account leaf and removes the
account's other device leaves, joins the account leaf by that Welcome, and removes its old device
leaf in a commit of the account leaf. A Welcome binds no emulation epoch, so a device on the
account leaf commits for it once before it posts at an epoch it joined; that commit, framed under
the emulation epoch the device registered, binds the epoch for every device of the account.
Posts of the account leaf go as `PostAccountMls` and are confirmed once the chain applied them. A
post refused because another device of the account took its generation is not confirmed, so this
device still opens the other's post; it reads the room on and goes again.

A Welcome the chain can't check may not open on the device it adds. That device sends `Rejoin {
channel_id }`: chat marks its leaf rejoining and the room Behind, so the next commit removes that
leaf and adds the same device again by a KeyPackage it holds. Only that room changes; the device
keeps its key and its place in every other room, and reads that room from the new Welcome on.
