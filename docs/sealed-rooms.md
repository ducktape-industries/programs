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
- A reader's person device with a live chat entry enters the group by itself (`Enter`, below):
  no other device, of its account or another, has to act for it to read and post.
- A device joins at the epoch whose commit added it, or at the epoch its own entry moved the group
  to, and reads from there on. Posts from before it joined open on it only through its own
  account's archive (Your devices and history, below); no other account's device opens them.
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
chat's view publishes chat's entry. Publishing again replaces the entry, under chat's current
id or one it was renamed from (identity's `Device::entry_for`); `DeviceEntry` and
`DeviceEntries` read the one entry that serves chat across renames. `RetireDeviceEntry`
drops one; `remove_key` and `revoke` drop the whole record. Each drop raises the account's
`Departed` count in identity in the same op, which chat reads at every post (The group, below). `Devices { account, page }` lists an account's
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
- `Enter { channel_id, commit }` lets a reader's device enter the group by itself: `commit` is an
  RFC 9420 external commit (sender `new_member_commit`, an ExternalInit, a path) at the current
  epoch, built from the room's door. Its new leaf signs with that device's current chat MLS key and
  its basic credential names this network and the device's account (`chat::credential`), as a
  KeyPackage's must. It may remove only the entering device's own earlier leaf, whatever key that
  leaf holds (a device that lost its state, or whose entry has a new key, enters again so, naming
  that leaf), and a device that still holds a leaf is refused. Members still add each reader's
  device that has KeyPackages in their commits: an added device reads every post from that commit
  on, even those sent while it was offline, which an entry made later never opens. `Enter` is the
  device's own way in when no member has added it. Both move the same epoch; chat takes the first,
  and the other is refused at an epoch the group has left. The leaf is added
  at the current epoch and the group moves on, as a commit moves it; Behind stays as it was.
- `OpenDoor { channel_id, group_info }` keeps the room's door: a GroupInfo at the current epoch,
  carrying its external public key and ratchet tree, from a device holding a leaf. `Door {
  channel_id }` answers it only while the group is still at that epoch, so a door never lets a
  device in at an epoch the group has left.
- A room goes Behind when its readers move (`SetMembership`, joining or leaving a members-only
  room), and reads as Behind from the block a key or a device entry of an account holding a leaf
  stops acting for it. chat keeps identity's `Departed` count of every such account at each
  commit and reads the counts again, in one `Departures` read, at each post and each `Group`
  answer: a count that moved holds the room until its next commit, which checks every staying
  leaf live against identity. Nothing is swept: `Sweep` does nothing and `Swept` answers 0 of 0,
  both kept for earlier clients.
- `PostMls { channel_id, message_id, thread, message }` (and `PostMlsAlsoInChannel`) posts a
  PrivateMessage at the current epoch, from a device that holds a leaf of the group. It is
  refused "commit first" while the room is Behind, so nothing is sealed to a group that still
  holds a gone device.

`mls-check` (`crates/lib/mls-check`) is how chat reads the bytes: a KeyPackage's suite, leaf key
and credential; a commit's group, epoch, committer, path leaf, adds and removes; an external
commit's group, epoch, removes and new leaf; a GroupInfo's group and epoch; an application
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

An account's devices for a program form one more MLS group, its device group. identity owns it
(`crates/system/identity/README.md`, Device groups), with that account as its only reader:
`FoundDeviceGroup { program, generation, chain }` starts a generation from a device of the
account, which becomes leaf 0, and the next generation starts only once no leaf of the current
one is a live device of the account other than the founder itself. `CommitDeviceGroup { program, commit, welcome, chain }`
commits to it and carries `chain`, the archive key of the epoch it leaves sealed under the
archive key of the epoch it makes (`DeviceGroupChain`), so a device that joins at any epoch walks
the chain back to every earlier archive key. identity also keeps the account's MLS key for the
program (`SetAccountMlsKey`) and the secrets its devices share by name (`ShareSecret`), and a key
or a device entry that leaves marks the group behind and retires the account key in the removing
op. chat asks identity (`AccountLeaves`, `Departures`) and keeps none of it.

The device groups chat kept before identity owned them (`devices/<program>/<account>/<generation>`)
stay as frozen rows (`conversations/src/legacy.rs`). `DeviceGroup`, `DeviceCommits`,
`DeviceWelcome`, `ArchiveChain`, `AccountKey` and `AccountUploads` still answer them, for a device
that moves its account and for archive rows sealed under those generations; `SealDevices`,
`CommitDevices` and the op `AccountKey` are refused, naming identity's op. A device moves its
account by founding, in identity, the generation after the one kept here, with the kept
generation's last archive key sealed under the new first one as `chain`, and by setting the same
account key there, so the account's leaves in rooms stay valid and every archive row's
(generation, epoch) stays unambiguous. An account none of whose devices has done so keeps its
account leaf standing on the kept key while identity counts no departure for it; its first
departure ends that, and the next commit of each room removes the leaf until a device moves the
account.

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
the device `account/<program>/<account>`, and its Ed25519 signature key is the account's MLS key
for the program, which identity keeps with the device group.

- identity's `SetAccountMlsKey { program, generation, epoch, mls_signature_key, sealed }` sets
  that key, from a device holding a live leaf of the device group at its current epoch, while the
  group is not behind. `sealed` is the signing key sealed under the device group's archive key of
  that epoch, so every device of the group, and one that joins later through the archive chain,
  signs the account leaf. A new key replaces the old one.
- `PublishAccountKeyPackages` publishes a batch of the account leaf's KeyPackages from such a
  device, with its KeyPackageUpload sealed under the device group's archive key of the current
  epoch. The batch replaces every package the account leaf offered and is kept with the group's
  generation and epoch (`AccountPool`), so a device publishes again when its group has moved on
  and no package made for an earlier state of the group is handed out. `PoolUploads` answers the
  uploads in order with the generation and epoch that seal each, so every other device of the
  account retains each package's seed and opens a Welcome to it.
- A commit of the account leaf is framed by any device holding a leaf of the account's device
  group (`mls_groups::acts_for`); a commit must add a leafless reader's account leaf once it has
  KeyPackages.
- The devices share the account leaf's sender ratchet, so its posts go as `PostAccountMls` with
  the generation id openmls gives each one (`create_unconfirmed_message`). The first post at a
  generation id of an epoch stays; a device refused there hears the other's post, which moves its
  ratchet on, and posts again. It confirms its own post only once the chain took it.
- `Rejoin` is taken only from a device holding a leaf of its own. A leaf an account holds takes
  none: a device that cannot derive an epoch opens it from the archive row another device of the
  account wrote, so one device's trouble never unseats its account. Current apps send no
  `Rejoin`: a device whose own leaf no longer opens enters again (`Enter`), removing that leaf.
  chat still takes it from earlier apps.
- Removing a device of the account's device group retires its account key (identity, in the
  removing op). The account
  leaf is then no live device: a commit removes it, or adds it again by KeyPackages under a new
  key, and no post lands in a room that holds it. A device of the group sets the new key only once
  the group has committed the removed device out, and rotates the account leaf in place: a commit
  of the account leaf whose path carries the new key (openmls `build_with_new_signer`), under the
  device group's new emulation epoch, which the removed device never held.
- The key signs only MLS content, never a chain frame: each device's own signing key frames.

## In the app

chat-view has one MLS member per device, which the app host holds in chat's own store and opens in a
turn chat asks for (`key.mls`, `key.mls_turn`; mls-keys' `Hosted`), and it
publishes its chat entry at a press (`key.sign` needs one). Before each post it commits when the
room is Behind (identity counted a departure of one of its readers since the room's last commit)
or owes its first commit, and only then posts: each post of
a sealed room is one conversations-view hands chat over its frame (`POST`), and chat opens the
sealed rows that view asks for (`SEALED_OPEN`). A direct
room with a peer who has no chat entry yet stays open and says so.

The account's device group is identity's (`conversations_sealed::devices`). A device follows the
group identity holds and adds the account's devices by the KeyPackages they offer there
(`PublishDeviceKeyPackages`); a device that does not follow the group, because no live device
has added it or because its member refuses a commit there (mls-keys `hear` answers `Unheard`)
and nothing recovers it, offers its own until a device of the group adds it, and when no other
device of the group is live it founds the next generation. The device group carries the
account's history and its account leaf only: no room waits on it, since a device outside it
enters each room by itself under its own leaf. A keeper call that fails is an error, never a reason to found. A founder carries
the archive key it still holds of the generation before, sealed under the new group's first key
as the chain link at epoch 0 (`carried`: generation, epoch, key), so a device that joins later
walks back through every generation (`key_at`). An account whose group conversations kept before
identity owned it moves once: its first device to run this founds the next generation in
identity at once, carrying the kept generation's key when it follows the kept group (a device
that does not founds it without, so the kept generation's history stays on the devices that
held it), and sets the same account MLS key there while identity counts no departure for the
account, so its account leaf in every room stays as it is.

Once a device follows its device group, it moves its account to the account leaf
(`conversations_sealed::account`). It registers the device group's emulation epoch, shares the
state of every emulation epoch it registered with the account's devices (identity `ShareSecret`,
named by the SHA-256 of the epoch's id, `mls_member::share_name`), so a device reading a room
epoch bound to a sibling's emulation opens its posts, sets
`SetAccountMlsKey` only while every leaf of the device group advertises the virtual-client component
(a device on an older app never does, so its account keeps one leaf per device), retains the
other devices' uploads and publishes account KeyPackages again whenever conversations'
`AccountPool` names another device group generation or epoch than the current one. A device whose own leaf doesn't
advertise it yet commits a self-update to the device group that does. A room's plan
(`conversations_sealed::room_plan`) takes an account whose leaf key conversations' `LeafKeys`
names as its account leaf once that leaf is in the group or has KeyPackages: `LeafKeys` answers
the key the room checks the leaf against, identity's or the one kept before it, from the one rule
that decides it. A commit never removes its committer's
own leaf (RFC 9420), so a device of a moved account adds the account leaf and removes the
account's other device leaves, joins the account leaf by that Welcome, and removes its old device
leaf in a commit of the account leaf. A Welcome binds no emulation epoch, so a device on the
account leaf commits for it once before it posts at an epoch it joined; that commit, framed under
the emulation epoch the device registered, binds the epoch for every device of the account.
Posts of the account leaf go as `PostAccountMls` and are confirmed once the chain applied them. A
post refused because another device of the account took its generation is not confirmed, so this
device still opens the other's post; it reads the room on and goes again.

A reader's device that holds no leaf of a room enters it by itself (`mls_view::Program::enter`):
it reads the room's `Door`, builds an external commit from it and sends `Enter`, and once chat
takes it the device reads and posts, with no other device acting. Every device that has read a
room to its current epoch opens the door when `Door` answers none (`mls_view::keep_door`,
`OpenDoor`), so after any commit the next member to read keeps it open. A room whose last commit
came before this release has no door until a member device on a current app reads it once; until
then the room says it opens as soon as someone in it does. A room's plan keeps every seated live
device leaf of an account beside its account leaf; only the device itself lets its own leaf go,
once it reads by the account leaf, so a device that entered by itself is never removed by another
and made to enter again.

A device that cannot open the Welcome of its leaf in a room, or cannot hear a commit there, asks
the room's program to recover it (`mls_view::Program::recover`). Under the account leaf the
device adopts the newest state of the room another device of the account archived, at or below
the room's epoch, and reads on from it; the shared leaf is never marked, so the account's other
devices keep reading. Under a device leaf of its own, or when nothing is archived, the device
enters the room again by its door, removing its own old leaf in that external commit. Only that
room changes; the device keeps its key and its place in every other room.
