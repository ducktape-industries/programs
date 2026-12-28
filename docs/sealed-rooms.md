# Sealed rooms on MLS

A sealed room is a direct room between two people, or a members-only room of people, whose posts
are MLS (RFC 9420) application messages to the room's group, one leaf per reader's device.
conversations is the Delivery Service: it keeps the group's commits, Welcomes, KeyPackages and posts,
and checks their framing and the leaf table. chat, whose room it is, says who reads it and what its
group is called. identity is the Authentication Service: it holds each device's key-signed entry.
Every device does its own crypto with openmls (`crates/vendor/openmls`).
An address of email has a sealed conversation too, whose readers email names and whose posts carry the
address's keys alone (`crates/app/email/README.md` § A mailbox's key); what stands below of a room holds
for it.
Participation still shows: who posts, when, how much, reactions and thread shape.

## What it guarantees

- Only a device that is a leaf of the group at a post's epoch opens it. conversations, the validators
  and anyone holding a block see ciphertext.
- A device joins at the epoch whose commit added it and reads from there on. Posts from before it
  joined open on it only through its own account's archive (Your devices and history, below);
  no other account's device opens them.
- No date shuts a device out: an offer to join ends when its device's key changes or leaves, never
  because time passed.
- A conversation none of whose devices can go on is started again and written in at once (Starting
  again, below). What came before opens on a device that already had it, on the others of its account
  once that one lets them into its device group, and by the account's recovery words.
- Whoever holds an account's recovery words opens every post its devices could open while the words
  stood on the account (The recovery words, below), and nothing sealed after they were taken off.
- A device removed by a commit opens nothing posted after that commit. A device whose key
  identity no longer holds, or whose chat entry went, is removed before the room takes another
  post.
- A room with an agent among its readers is never sealed: an agent runs on the network.
- A sealed room stays its members': it is never opened to everyone, archived or not. conversations
  refuses the change and chat's own goes with it, so a room for everyone is a new one.
- A direct room of two people takes nothing in the clear, on one network or between two. What is
  written before it can be sealed waits on the writer's device.

## Devices: identity's device record

A person's signing key (a device: `identity::Get` holds it) carries a record with one entry per
program that keeps device keys on it: `PublishDeviceEntry { kind, program, agreement_key,
mls_signature_key, signature }`. The frame that carries it is signed by the device's key, and that
is the signature the entry needs: `signature` is empty, so a view publishes it as it opens, asking
its person nothing. Who may submit it for a program is the app's to say, as for any op a view
submits. A `signature` that is not empty, as older views send, must be the key's under
`ducktape/view-sign/v1` over `device_entry_statement(program, chain id, account, key,
agreement_key, mls_signature_key)`. Publishing again replaces the entry, under the program's current id
or one it was renamed from (identity's `Device::entry_for`); `DeviceEntry` and `DeviceEntries` read
the one entry that serves a program across renames. `RetireDeviceEntry` drops one; `remove_key` and
`revoke` drop the whole record. Each drop raises the account's `Departed` count in identity in the
same op, which conversations reads at every post (The group, below). `Devices { account, page }` lists an
account's records; `Device { key }` reads one.

A room's devices are entries for its program, chat. chat's entry holds the device's X25519 agreement
key (the key old wraps were sealed to, kept so pre-MLS history still opens) and its Ed25519 MLS signature key. conversations counts an entry only on a
person's device (`kind: Person`, held by a User account): KeyPackages, commits and every check
below read that one rule (mls-groups' `Admits::People`; files passes `PeopleAndNodes` for its
company folders, which also seats a `Node`-kind device).

## KeyPackages

`PublishKeyPackages { program, key_packages, last_resort }` publishes one-time KeyPackages, and a
last-resort one that replaces the device's last, for the device whose key signs the frame. Each
is of cipher suite 1, its leaf signs with the device's chat MLS key, and its basic credential is
`mls_groups::credential(chain id, account)`. An add takes a one-time one up; it takes the last-resort
one only once none is left. KeyPackages are kept under the MLS key they were made for, and
`KeyPackages { program, devices }` answers, for each device, one under its current key, so a device that
replaces its entry is never added with a stale one. chat-view (through mls-view) keeps 8 one-time ones and a last-resort one, and
publishes 8 more when conversations offers it only its last resort.

Suite 1 (X25519) stays for every sealed room and direct room until draft-ietf-mls-pq-ciphersuites is
final: a room keeps the suite it was opened with, so one opened on the draft would keep a number that
changes. The hybrid suite then comes under the number it gives, in `mls_member::SUITE` and the check of
`mls_groups` that refuses any other, and in the same release of the app, which holds the rooms' keys itself.

A package stands until its device's MLS key changes or its device leaves, and nobody refuses one for
its age: not the program, not the committer, not the device that joins by it. The program insists
that a commit add every reader who can be added, so were a device to refuse an old package the
program still counts, no commit could satisfy both and the room would take no post again.

## The group

Each op and query here takes the room's `resource` (chat, `room`, its id). `Group { resource }` answers
the room's group: its id, its epoch, its leaves (device key, account, MLS key, and `added`, the epoch
whose commit added the leaf, whose Welcome it joins by), whether it is Behind, and the accounts seated
since its last commit. The id is the one chat names as conversations asks it (`Discussable`):
`chat_contract::group_id(chain id, room)`, and in a direct room with a person of another network the
same over this network's id, since two networks may hold one chain name.

- `SealGroup { resource }` seals a room, for good, or gives a room sealed before MLS its group.
  The device that signs it, a reader's with a live chat entry, becomes leaf 0 at epoch 0. The
  other readers count as seated, so the room is Behind until a commit adds their devices.
- `Commit { resource, commit, welcome }` moves the group to its next epoch. `commit` is an RFC
  9420 PublicMessage at the current epoch from the signing device's own leaf, its path leaf (if
  any) under that device's current chat MLS key, its proposals by value, adds and removes only.
  A leaf belongs to its account's MLS key: a device that changed its signing key and publishes the
  same MLS key under the new one commits from the leaf it held and takes it over in that commit.
  Another device's commit takes such a leaf out and adds the device again.
  Each add is a KeyPackage a reader's device published here; a device whose old leaf the same
  commit removes may be added again in it. After it every leaf is a reader's live device that
  hasn't asked to rejoin (`Rejoin`, below), and every device of an account seated since the last commit that holds
  KeyPackages is a leaf. A commit that adds carries the Welcome. It clears Behind.
- A room goes Behind when its readers move (chat's `SetMembership`, joining or leaving a
  members-only room). A direct room's readers are its two peers, a members-only room's the
  accounts seated in it, so an owner who left reads it no more; chat says so to conversations by
  `Follow` for each seat, and again for all of them as an open room goes members-only. It also
  reads as Behind from the block a key or a device entry of an account holding a leaf stops acting
  for it. conversations keeps identity's `Departed` count of every such account at each commit and reads
  the counts again, in one `Departures` read, at each post and each `Group` answer: a count that
  moved holds the room until its next commit, which checks every staying leaf live against
  identity.
- `PostMls { at, message_id, message, in_timeline }` posts a
  PrivateMessage at the current epoch, from a device that holds a leaf of the group. It is
  refused "commit first" while the room is Behind, so nothing is sealed to a group that still
  holds a gone device.

## Starting again

A group whose every leaf's device is gone, or that a commit no device can follow has broken, is
started again: `RestartGroup { resource, generation }`, from a live device of a person who reads the
conversation. In one op the group ends and the next one is founded with that device as leaf 0, the
other readers counting as seated, so the next commit must add each of them who can be added and
nobody loses their reading. That device commits and posts by its own leaf and adds its account's
leaf beside it, so it needs no other device of its account, let in to their device group or not. `generation` names the one being started, so of two devices that start
it at once one does and the other is refused, reads the new group and is added to it. Whether a
generation began is the chain's to say: a device cut off before it heard reads the group again, and
if it has not begun sends the op again for the MLS group it had founded, which is the right one
whichever of the two ops lands.

- The first group is generation 0, under the id its program gives. Generation n's place is
  `<n>//<place>` (`mls_groups::place_at`), so its group id, commits, Welcomes and archive rows never
  meet an earlier generation's, whose epochs also count from 0. A place never holds `//`.
- `Group` answers the current one, so a reader that knows no generations stays right. An ended one
  is kept as it ended: `GroupAt`, `CommitsAt`, `WelcomeAt` and `ArchivedAt` name the generation they
  read. A device reads the ended ones it was in first, then enters the current one.
- `ArchiveAt` keeps a row for the generation it names, since a device may still owe the last epochs
  of one that ended.
- `Restarts { resource, from, limit }` answers each generation begun with the seq of the newest
  message before it. conversations-view draws "Started again" above the first message past it.
- A device whose room has no live leaf left (`Standing::lost`: no device of any leaf's account
  publishes that leaf's MLS key, and no account holds it as its key) starts it by itself, once for a
  group while the view runs. An account key replaced by a device that entered with the others asleep
  counts as gone, though a sleeping one may still hold it: starting again takes nothing from that
  device, and what it held opens on the others once it wakes. Where some leaf is live the program
  cannot tell a broken group from a device that is asleep, so a room only being read waits. A
  person's message does not: a device that sends in a room it has not joined reads the group once
  more and, if it stands where it stood, starts it again and posts there (`room::post`).

identity's device groups had this shape first, with their own generation in the key, and pass
generation 0 here. files starts another folder beside a lost one instead, or deletes it at a press (`SealFolderBeside`,
`CloseSealed`, `crates/app/files/README.md`), since each of its files is sealed under its path and
the group's key, which another group does not have.

`mls-check` (`crates/lib/mls-check`) is how conversations reads the bytes: a KeyPackage's suite, leaf key
and credential; a commit's group, epoch, committer, path leaf, adds and removes; an application
message's group and epoch. It decrypts nothing.

## Reading

A sealed post is listed once a block carries it, in every read but `MessageById`, which answers it from
the node's prediction as it answers a plain one (`src/carried.rs` in conversations). Its readers keep
its words, the message key they used and how far they have read by its seq, and a predicted seq can
change when the block lands. Its sender asks for it by its id, so the post counts as sent without
waiting for the block. Every answer a reader keeps its place by moves with the block too: what is
unread, the newest message, and a root's newest reply and how many it has. Only the notice comes with
the prediction. A press on one may open the conversation a moment before the message is listed, and a
press on a sidebar row that holds one reads it once the conversation lists it.

`MlsSealed { resource, after, limit }` answers the room's MLS posts past seq `after`, in seq
order with thread replies among them, each with its author, message id and epoch. `Commits {
resource, from, limit }` answers the commits from an epoch on, and `Welcome { resource, epoch
}` the Welcome a commit carried. A device catches up by applying commits in epoch order,
interleaved with the posts by seq, so each post opens at its epoch. Every other read shows a
sealed post as `conversations::SEALED` ("🔒 Sealed message"); `TextSearch` and `TagSearch` leave sealed
rooms out, and a sealed post's notice says who wrote it and why it reached its reader, with no line
of it.

The plaintext of a post is `SealedPost { message_id, blocks }` (conversations' contract), so a post's
text is bound to its id: the one its author's network keeps it under. A post of another network is a copy
here, under chat's id for it (`chat_contract::copy_id`), and is opened as the id it was copied from
(`written_as`). A device keeps what it opened, sealed under its own store key, since
MLS lets each message key be used once. Each post opens by itself (`open_posts`): one that does not
open closes no other, and with the node out of reach what the device kept opens still.

In conversations-view `chat::SEALED` is never shown for a post the device may yet open: a sealed row
is listed once its embedder answered it, with its words, or with the view's own "🔒 This message
doesn't open on this device" where the answer is none; such a row is asked for again each time the
seal is read again. An own post shows its words from the press, and a lock where a post in an open room
shows dots: open while it is on its way, closed with "Sent · Encrypted" once the network holds it, which
`MessageById` answers before the post is listed.
What the network holds of any sealed post is shown from the lock and from the message's menu: the
first bytes of `MlsRow::message` and its length, its SHA-256, its block, and the MLS signature keys
of `Group`'s leaves by account.

## Rooms sealed before MLS

A room sealed with the earlier scheme (`Seal`, `Rekey`, `Wrap`, per-epoch keys wrapped to each
device's X25519 key) keeps its wraps and its ciphertext. `Sealed { resource, seqs }`, `Wraps {
resource, devices }` and `Sealing { resources }` still answer them, and a device holding its
X25519 key opens them as before. Those ops are gone: the room takes no new post until a device
gives it a group with `SealGroup`, and from then on it is an MLS room.

## Your devices and history

An account's devices for a program form one more MLS group, its device group. identity owns it
(`crates/system/identity/README.md`, Device groups), with that account as its only reader:
`FoundDeviceGroup { program, generation, chain }` starts a generation from a device of the
account, which becomes leaf 0; any live device of the account may start the next one, in the
current one or out of it. `CommitDeviceGroup { program, commit, welcome, chain }`
commits to it and carries `chain`, the archive key of the epoch it leaves sealed under the
archive key of the epoch it makes (`DeviceGroupChain`), so a device that joins at any epoch walks
the chain back to every earlier archive key. identity also keeps the account's MLS key for the
program (`SetAccountMlsKey`) and the secrets its devices share by name (`ShareSecret`), and a key
or a device entry that leaves marks the group behind if it held a leaf of the current generation,
and retires the account key in the removing op if it held one of any generation from the key's to
the current one. conversations asks identity (`AccountLeaves`, `Departures`) and keeps none of it.

The device groups conversations kept before identity owned them (`devices/<program>/<account>/<generation>`)
stay as frozen rows (`crates/app/conversations/src/legacy.rs`). `DeviceGroup`, `DeviceCommits`,
`DeviceWelcome`, `ArchiveChain`, `AccountKey` and `AccountUploads` still answer them, for a device
that moves its account and for archive rows sealed under those generations. A device moves its
account by founding, in identity, the generation after the one kept here, with the kept
generation's last archive key, if it holds it, sealed under the new first one as `chain`, so every
archive row's (generation, epoch) stays unambiguous, and by setting a new account key there. The
account's seats then move to that key (Moving an account's seats, below), and the commit that moves
the last one lets the account's kept key and uploads go. An account none of whose devices has done
so keeps its account leaf standing on the kept key while identity counts no departure for it; its
first departure ends that, and the next commit of each room removes the leaf until a device moves
the account.

When a device enters an epoch of a room, it keeps the room group's state from before it opens any
post of that epoch. The state is written to the view's own store, sealed under a key of this device,
inside the turn that enters the epoch and before that turn's end saves the member: a view closed at
any moment has either not entered the epoch or has the state to send. It is sent beside the reads,
never holding a read for it, as `ArchiveAt { resource, room, epoch, generation, devices_epoch,
sealed }`, `room` being the generation of the room's group the epoch is of, sealed under the current
device group's archive key of `devices_epoch`. The device lets the state go in two cases alone: the
chain took it, or the chain refuses it and the account holds no leaf in that group, which it then
never will take. The writer holds a leaf of the room and of its account's
current device group; the first row for (room, account, epoch) stays and a later one is taken
without writing, since every device of the account enters the same epochs. `Archived` answers an
account's rows of a room from an epoch to the room's readers. Another device of the account opens
that epoch's posts from the row, its own account's posts included (openmls's virtual-clients-draft
feature decrypts a post from the snapshot's own leaf), and processes the commit that leaves it.

The client side is one library, `crates/sdk/conversations-sealed`, over mls-view's `Device` and mls-keys' `Keys`, so any
client that signs keeps the same rows: chat-view and email-view do, each over the member its app holds
for it (`in_view` sends its ops as a view does). Its keys and seals:

- The archive key of device-group epoch d is the group's RFC 9420 exporter at d,
  `MLS-Exporter("conversations archive", "", 32)`; the device group's place is
  `devices/<program>/<account>/<generation>`.
- Every seal is XChaCha20-Poly1305 under that key, a random 24-byte nonce before the ciphertext, with
  a label as associated data: `archive chain <device group place> <d>` for the chain link made at d,
  and `archive <room key> <account> <epoch>` for an archive row. A room's key names its program by the
  id the program had when the row was sealed, so a reader tries every id it has had
  (`conversations_contract::view::Stored::every_program`): a rename closes no row.
- An archive row's plaintext is `mls_member::Member::snapshot` of the room: borsh of the group id and
  the openmls storage entries keyed by it plus its own leaf's encryption key pair, as openmls 0.9.2's
  memory storage writes them. `mls_member::Past::open` loads it into a fresh openmls provider.
- What the devices keep on chain for one another (an archive row, a shared secret, which is an emulation
  epoch's state or a reusable KeyPackage's keys, the account key)
  leads with `\xffmls` and a version byte (`mls_member::form`); bytes without them are version 0, the
  same content as version 1. A device refuses a version it does not know and says to update. Each
  version ever written keeps a saved example under `crates/lib/mls-member/src/kept`, opened by the
  tests, so an openmls that writes or reads these otherwise is caught before it ships.

## Notices

A notice of a sealed post says who wrote and why it came, for the program that words it cannot read the
post. Beside that it carries the post's MLS message and the name of the form it holds
(`notifications_contract::Sealed`; conversations' is `SealedPost::FORM`), which the network shows the
same readers in `MlsSealed`. The device opens it:

- A device lends a reader of a room (mls-keys' `Lend`, `Member::reader`) once it has read the room on to
  its group's current epoch, once an epoch in each run of the app. The reader opens every post that comes
  after in that epoch, one the app itself heard first included, for a push may be worded after the app
  read its post. A device that takes no reader still reads its rooms, and is asked again as it next reads
  one. It lends rooms alone, never a device group.
- `crates/sdk/sealed-notice` answers the words of a sealed notice from a lent reader. It takes them only
  if the message opens to a post by the notice's author with the notice's message id, as a row is opened.
- What cannot be opened reads in the network's words: a room not opened since the device kept readers, one
  whose group moved on while the app was closed, a form the build does not know, or a post of another
  network, whose notice gives its author and its id only as they are here.

Where a device keeps its readers, and when the system lets them be read, is the app's. One that words a
notice on a locked phone keeps them readable while it is locked, so whoever takes them from such a phone
reads what those rooms said since the readers were lent, in that epoch, and can write nothing.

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
  account wrote, so one device's trouble never unseats its account.
- Removing a device that could open the account key, one holding a leaf of the generation the key was
  set at or a later one, retires it (identity, in the removing op). The account
  leaf is then no live device: a commit removes it, or adds it again by KeyPackages under a new
  key, and no post lands in a room that holds it. A device of the group sets the new key only once
  the group has committed the removed device out, and rotates the account leaf in place: a commit
  of the account leaf whose path carries the new key (openmls `build_with_new_signer`), under the
  device group's new emulation epoch, which the removed device never held.
- The key signs only MLS content, never a chain frame: each device's own signing key frames.

## Handing the account to a new device

An approved device sends and reads what comes next by itself, with every other device of the account
asleep. Only what was sealed before it came can wait for a device that holds it, since a secret
reaches a device only from one that has it.

- Every device offers its KeyPackages in identity whenever its view runs, in the group or out of it,
  so whichever device commits next can add it.
- A device outside its account's group is added by a device of the group whose view runs. It does not
  wait for that: as its person opens a room that reads as sealed, by any way in, or sends in one, it
  starts the next generation itself (`conversations_sealed::keep_account`, pressed), sets
  the account's key there, and adds the devices that offered themselves. A send waits for that entry and then posts. It acts at a press
  alone, and only once it has read the group again and is still not in it, so two devices awake at
  once never start generations against each other.
- The rooms it holds the state of it goes on in at once, moving the account's seat (below). In a room
  it does not hold, any member's next commit seats the account's new key, and its own person's first
  message starts the room again.
- An app that lost or replaced its keys is such a device under a signing key the account already has:
  its entry names keys it no longer holds, so its first pass publishes the ones it does. A pass
  nobody pressed for does that once while the view runs, so two apps on one signing key never take
  the entry from each other by themselves.
- A device that held an earlier generation shares that generation's last archive key with the others
  once it is in the new group (`ShareSecret` under `share_name(<device group place>)`, the plaintext
  a founding carries: generation, epoch, key), so they open what was archived before they came.

## The recovery words

A person who has lost every device has no device to be handed the account by. Their recovery words
stand in for one: 12 words that hold 16 random bytes, from which a 32-byte secret is derived, or on
an older paper 24 words that are that secret's own bytes. The secret is a signing key of the account
and derives, under a label of its own, an X-Wing key (X25519 and ML-KEM-768 together, since what is
sealed to it stays on a public chain). The app publishes the public half as the words are made, or as
a person types words made earlier once more (identity's `PublishRecoveryKey`).

- In each pass of `keep_account`, once the device is in its account's group and before it archives
  anything, it leaves the group's archive key of that epoch to every recovery key that holds none
  (`RecoveryKeysToSeal`, `SealToRecoveryKey`; HPKE base mode, its info naming the network, the
  account, the program, the generation and the epoch). So nothing is archived under an epoch the
  words cannot reach, and a seal one pass missed the next one leaves.
- An app that does not know the op would ask its person to approve each seal, so Chat seals only
  where the app says it signs them (`Hosted::signs_recovery_seals`). A device on an older app leaves
  it to the account's others.
- Only an open Chat seals: a view's notifier submits nothing. Words made while Chat is closed are
  covered the next time it runs, and a device lost before then leaves nothing for them.
- As the words are typed on a new device, the app opens every program's row, adds the device's key by
  the words' consent, and leaves the opened archive keys to that program's view in its secret store
  (`mls_view::recovery`). It keeps neither the words nor their secret.
- The new device takes an opened archive key as one of a group it held (`held_archive`): its press
  starts the next generation, which carries the newest over, and it shares the others with the
  account's later devices as any device that held them does. The lost devices still count as live
  until the person removes them, which is why it takes the press.
- Taking the recovery key off the account counts as a device leaving: the next commit moves the group
  to an epoch the words never held, the account's key is replaced and every seat moves to it. So does
  a recovery key that publishes another sealing key.
- A device the words let in holds what they opened before it holds a leaf. So while words stand on
  the account, any key taken off it moves the group on, whether or not it held a leaf.
- A recovery key that takes no seal (its sealing key is not one of the scheme it names, or the scheme
  is unknown here) is logged and passed over, and the account's others are sealed to.

## Moving an account's seats

An account leaf in a room stands on one account key, and no post lands in a room whose leaf stands
on another key than the current one. So a device that sets a key also moves every seat.

- A device of the group sets a new key when identity holds none, when a departure retired the last
  one, and when the one there cannot be opened from this device's chain. Before it replaces a key it
  can open, it shares that key's secret with the account's devices (`ShareSecret` under
  `share_name(key)`), so any of them can finish the moves.
- conversations keeps which rooms each account sits in by its account leaf, and the key each leaf
  stands on (`crates/app/conversations/src/seats.rs`), in the op that changes the leaf. `OldSeats { program,
  after, limit }` answers the asking account's seats that stand on another key than its current one,
  a page at a time, and answers no one else.
- `move_seats`, in each pass of `keep_account`, walks `OldSeats` each time a device's view starts and each time
  the group moves. For each seat it takes the key it stands on from this device's store, the shared
  secrets or the row kept before identity, and commits the room, which rotates the leaf in place. A
  seat whose key it cannot open it leaves, for another device of the account or for the peer: every
  member's next commit in the room adds the account's current leaf and removes the old one.
- An upgrade fills that record for the groups committed before it was kept, a page a run.

## A person of another network

A direct room with a person of another network is sealed like one between two people here, and each
writes and reads from any device they approved, with all of the other's asleep. MLS needs one order of
commits, and two networks have none in common, so the room has two groups, each ordered by the
network whose person posts to it. Neither person waits for the other network to order anything.

- **Ours** is the room's group here, as above. **The copy** is theirs: its commits arrive in their
  order and conversations keeps them under the key `there/<root key>`, answered by `GroupThere`,
  `CommitsThere`, `WelcomeThere` and `ArchivedThere` (`conversations/src/across.rs`). A post is of its
  author's group. A device reads both, each on its own, and archives the epochs of both for its
  account (`ArchiveThere`).
- **The other person sits in our group by their account leaf alone**, whose key their account's card
  carries (identity's `Crossing.keys`, named by the protocol a program fills, since program ids
  differ between networks). A device removed there retires that key, and identity has the changed card
  brought to every linked network. Our group reads as Behind from the block the card lands, so the
  next post waits for a commit that takes the old leaf out.
- **The key to invite by** is asked of the other network's program, not of a device: `AskKeys` lends
  this person's reusable account KeyPackage and asks for the other's. A person who has none yet is
  answered for as a device of theirs publishes one (`AnswerAsks`). Only the reusable package
  crosses, so `account_packages` publishes one in each batch beside the one-time ones, and a device keeps
  its keys past the first Welcome (`join_added`), where openmls would let them go. The other network
  goes on inviting by the one it was lent after this account published others, so a device approved
  since must open it with every older one asleep: the device that makes a reusable package first leaves
  its keys for the account's devices (identity `ShareSecret`, named by the SHA-256 of the package), and a
  device whose Welcome does not open, and which no archive recovers, holds the keys left for the package
  the commit adds its account by (`hold_added`, mls-keys `hold_package`) and joins by the Welcome again.
- **What crosses** is news of a group (`News`: `Asked`, `Lent`, `Committed`, the commit at epoch 0
  starting the copy) and each post's MLS message. chat carries them as the `news` and `sealed`
  messages of `crosspond/messaging`, and takes them only from the program filling that role there,
  since a packet an account sends by itself is not in its network's order.
- **The copy's keeper judges order alone**: the group, its epoch and that the bytes read. Who may sit
  in it is judged by the network that orders it, and by the devices that open it. A post sealed just before its
  reader's device was removed is kept, since its ciphertext is public already and refusing it would only
  lose it.
- **A group whose news the other network refused** takes no more: `PostMls` and `Commit` are refused
  there naming `RestartGroup`, and the device that posts next starts the next generation, which the
  copy follows whatever state it is in.
- **While it cannot cross** a post waits on the writer's device and goes out by itself while chat is
  open in the app, whichever conversation is, and after a restart too, with the reason under it. Nobody
  asks first what the other network runs: the ask for a key goes, and a network that cannot take it
  refuses it, as it refuses any message it does not know. chat holds back one ask alone, from a network
  that takes no changed cards, since it would never hear of a removed device, and a network asked by such a
  one refuses it. An ask refused before the other network had told that it takes them stands as
  `KeysAsked::Untaken`, and is made again by itself once chat's `SealsAcross` says it has. One refused
  after that is `Refused`, with why, and the post is refused with it, since that may never end; sending
  it again asks once more. Over a closed link the post is refused too.
- **An account of another network is a person** unless its card says it is an agent or a program. A
  network too old to say so leaves it a person, and the post waits.
- A room of several people linked to another network is not sealed.

## In the app

chat-view has one MLS member per device, which the app host holds in chat's own store and opens in a
turn chat asks for (`key.mls`, `key.mls_turn`; mls-keys' `Hosted`), and it
publishes its chat entry as it opens, in the first step of `keep_account`. Before each post it
commits when the room is Behind (identity counted a departure of one of its readers since the room's
last commit) or owes its first commit, and only then posts. While a device has not joined a room,
the room's header says that a message joins it, or why this device could not enter its account. Each
post of a sealed room is one conversations-view hands chat over its frame (`POST`), and chat opens
the sealed rows that view asks for (`SEALED_OPEN`). A post no device can seal yet, in a direct room
whose peer has no key to add for one, stays with chat as one still to go and says under it what it
waits for (`frame::Waits`); the header says nothing of a peer on this network. chat follows that room,
open or not, and sends the post again as the room's seal is read anew. It keeps each such post sealed in
its store (`waiting.rs`), under its writer's account, until the post lands, is refused or is stopped,
and takes them up as this device enters that account, so one left when the app closed goes with no room
opened. It goes under one message id throughout, so it never lands twice. No post goes with chat open
nowhere: a notifier signs nothing.

The account's device group is identity's (`conversations_sealed::keep_account`, one pass at a time).
Every open chat view runs these passes over the one member its app holds, so a pass first only reads
what it owes the account; one that owes an op takes the store's turn `account/pass`, which every
window of the app shares, and passes again, so windows that see one change at once send each op once
(`Local::may_write` stands before every op by which a device keeps its account). The archives a
device kept are sent in a pass and beside each seal a view reads, so they have a turn of their own,
`mls/archives/sending`, and the list of them is read inside it. A turn is taken in one order: the
pass, the archives, the member. A device follows the
group identity holds and adds the account's devices by the KeyPackages they offer there
(`PublishDeviceKeyPackages`); a device that does not follow the group, because no live device
has added it or because its member refuses a commit there (mls-keys `hear` answers `Unheard`)
and nothing recovers it, founds the next generation: at once when no other device of the group is
live, else at its person's press. A keeper call that fails is an error, never a reason to found. A founder carries
the archive key of the newest earlier generation it holds, sealed under the new group's first key
as the chain link at epoch 0 (`carried`: generation, epoch, key), so a device that joins later
walks back through every generation, by those links and the archive keys the devices shared (`key_at`). An account whose group conversations kept before
identity owned it moves once: its first device to run this founds the next generation in
identity, carrying the kept generation's key if it holds it, sets a new account MLS key there and
moves the account's seats to it.

Once a device follows its device group, it moves its account to the account leaf
(`account`, in the same pass). It registers the device group's emulation epoch, shares the
state of every emulation epoch it registered with the account's devices (identity `ShareSecret`,
named by the SHA-256 of the epoch's id, `mls_member::share_name`), so a device reading a room
epoch bound to a sibling's emulation opens its posts, sets
`SetAccountMlsKey` only while every leaf of the device group advertises the virtual-client component
(a device on an older app never does, so its account keeps one leaf per device), retains the
other devices' uploads and publishes account KeyPackages again whenever conversations'
`AccountPool` names another device group generation or epoch than the current one, or `LastResort`
answers that the account offers no reusable one. A device whose own leaf doesn't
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

A device that cannot open the Welcome of its leaf in a room, or cannot hear a commit there, asks
the room's program to recover it (`mls_view::Program::recover`). Under the account leaf the
device adopts the newest state of the room another device of the account archived, at or below
the room's epoch, and reads on from it; the shared leaf is never marked, so the account's other
devices keep reading. A device whose own leaf fails it reads again once its account's leaf is
seated, by any member's next commit; a seated live device keeps its own leaf beside the account
leaf until it lets it go itself.
