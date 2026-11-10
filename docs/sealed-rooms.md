# Sealed rooms on MLS: the protocol

Status: specified, not built. eddy took "fix the protocol now, build it later" and the standard
MLS PrivateMessage for bodies ([draft-company-permissions/175](duck://duckpond-725bcad1/chat/draft-company-permissions/175)).
Sections 5, 10 and 11 (M10, M11, M12) are written at the defaults proposed in
[draft-company-permissions/174](duck://duckpond-725bcad1/chat/draft-company-permissions/174) and
are **pending eddy's answer**. What runs today is the seal scheme in chat's README, "Sealed rooms";
this document is what replaces it. The design and PoC behind it, with its measurements, are in
`/shared/jobs/draft-company-permissions/mls-design.md` and `result.md`.

## 1. What this is

One protocol for every sealed room: a direct room, or a members-only room of people, whose messages
only the readers' devices can open. It is MLS as RFC 9420 publishes it, with the room's chat
program as its Delivery Service and identity plus chat's device rows as its Authentication Service.
Ducktape adds three named things, each through a mechanism RFC 9420 already provides:

- the `ducktape_room` GroupContext extension, which binds a group to its room and carries this
  protocol's version (section 4);
- the history share, `ducktape_history`, an application message that gives current readers the
  room's past epochs (section 7);
- the seal migration, which moves a room sealed under the seal scheme onto MLS (section 9).

Everything else is RFC 9420. Where this document and RFC 9420 disagree, this document is wrong.

Terms:
- **reader**: a person who reads a sealed room. A direct room's two members, or a members-only room's
  owner and every seated account, as today.
- **device**: one MLS client, holding one leaf in each group it belongs to.
- **generation**: one MLS group of a room. A room has one current generation and may have had
  earlier ones; generation 0 is a room's seal history, if it has one, and MLS generations count from 1.
- **epoch**: an MLS epoch of a generation.
- **home network**: the network whose chat holds the room.

Encoding: MLS structures are `MLSMessage` bytes in RFC 9420's TLS presentation language. chat's ops
and ducktape's own structures are borsh, as every chat op is.

## 2. What a sealed room guarantees

1. **Who reads.** Only the readers' devices that are members of the room's group read its messages.
   Nodes, validators, operators, program code and anyone holding the chain's bytes do not.
2. **Removal.** A device removed by the commit that starts epoch e reads nothing posted at e or
   later. chat refuses every sealed post while the group holds a device that is no longer live or no
   longer a reader's (section 6.3), and MLS keeps the removed device out of e.
3. **History.** Every current reader reads the room's whole sealed history, as today's `Wrap` lets
   it. MLS alone would not let a device read anything before it joined; the history share
   (section 7) is how it does.
4. **Healing.** A leaked device state stops opening new epochs after that device's next commit
   (MLS post-compromise security). Today's seal heals only at a rekey.
5. **Readers are people.** As today, every reader is an identity `User`. Agents in sealed rooms are
   a separate topic (eddy, draft-company-permissions/154).

What a leaked device state does expose: the epoch secrets that device kept to reread history
(section 7.3), so every epoch it could read. That is what today's device secret exposes too. MLS's
forward secrecy inside an epoch is given up for history the chain keeps.

What is in the clear, and was before: that the room exists; a members-only room's name and meta;
the readers and their devices' public keys; who posted when, each message's size and thread
position; reactions; read state. New with MLS, also in the clear: each generation's leaf table (which
device sits at which leaf), every device's KeyPackages, and each commit's public part (which device
committed, and whom it added and removed).

## 3. Roles

### Delivery Service: the home network's chat (M3)

- **Order.** The chain's order is the group's order. chat takes a commit only for the current epoch
  of the current generation, so the first commit to land at an epoch wins. A device whose commit lost
  throws it away and builds again on the winner; MLS itself refuses a second commit at an epoch
  already taken (PoC `WrongEpoch`).
- **Handshake in the clear.** Commits are `mls_public_message`, signed but not encrypted, so chat
  reads every membership change. Application messages are `mls_private_message`.
- **What chat keeps.** Each device's KeyPackages until used, its last one beyond (section 5); every commit of each generation, in order;
  each Welcome, indexed by the devices it adds; the ratchet tree blob each adding commit names; each
  generation's leaf table at every epoch; every sealed post and history share.
- **What chat checks** is bookkeeping (section 6): epochs, who sent a frame, which devices a commit
  adds and removes, and that the group's devices are the readers' live devices. chat does no MLS
  cryptography and no tree math. What it can't check (an update path that doesn't decrypt, a
  signature inside a commit, a leaf the Authentication Service would refuse) is every member's to
  check, and section 8 says what a member does when one fails.

### Authentication Service: identity and chat's device rows

identity says which signing keys act as which account. chat's device rows bind a device's MLS
signature key to an account under a signature of the account's own key, and `DeviceKeys` answers
them so a member, on this network or another, verifies the binding itself (section 5).

### Clients

Every device runs an MLS client: chat-view, and later the CLI and bridges. A client keeps its MLS
state on its device (M6, an app matter outside this protocol).

## 4. The group

- **Protocol version**: MLS `mls10`.
- **Ciphersuite (M4)**: RFC 9420's 16-bit `CipherSuite`, fixed for a group's life. Version 1 of this
  protocol lists `0x0001`, `MLS_128_DHKEMX25519_AES128GCM_SHA256_Ed25519`. The hybrid X25519 +
  ML-KEM-768 suite (draft-ietf-mls-pq-ciphersuites) joins the list under its IANA id once it has one,
  in a later version of this document; a room moves to it by starting a new generation (section 6.1).
  chat refuses a generation whose suite the protocol version does not list, since a reader's client
  could not be expected to join it.
- **Group id**: `sha256(borsh(("ducktape/sealed-room/group/v1", chain_id, channel_id, generation)))`,
  `chain_id` being the home network's `env.chain_id`. chat checks it.
- **`ducktape_room`** (extension type `0xF0D7`, from RFC 9420's private-use range `0xF000`–`0xFFFF`),
  a GroupContext extension whose data is `borsh(RoomBinding { chain_id: String, channel_id: String,
  generation: u64, version: u16 })`. The group lists it in its `required_capabilities` extension, so
  a client that doesn't know it can't join. A device joining checks that it names the room and
  generation it fetched the Welcome from; a Welcome that doesn't is refused.
- **Proposals**: by value only, and only `add` and `remove`. A device updates its own leaf with a
  commit that holds no proposals and carries an update path. No `update`, `psk`, `reinit`,
  `external_init` or `group_context_extensions` proposals, no external commits and no external
  senders: chat has to read every membership change from the commit itself, and a group's parameters
  change only by a new generation.
- **Ratchet tree**: not carried in the Welcome (its GroupInfo has no `ratchet_tree` extension). The
  committer puts the ratchet tree after its commit as a blob and the commit names it (section 6.2); a
  device joining fetches it and checks it against the GroupContext's `tree_hash`, getting the tree
  out of band as RFC 9420 allows. A Welcome stays the size of its secrets, not of the group (the PoC's
  Welcome with the tree inside was 89,341 bytes at 256 members).
- **Leaves**: a leaf's credential and signature key never change for its life; an update path's
  leaf node keeps both. A device's signature key is the device (section 5), so a leaf's sender at any
  epoch is the device chat's leaf table names there.

## 5. Devices and identity (M10, pending eddy, written at its default)

- A **device** is an MLS signature key pair of the suite's signature scheme (Ed25519 for `0x0001`),
  made and kept by the device. Its public key is its device id.
- **`PublishDevice { key, sig }`**, from any account. It is checked as today's `PublishDeviceKey`:
  the frame's signing key must act as the sender's account in identity, the account must be a
  person, and `sig` is that signing key's view-sign signature over
  `view_sign::statement(program, "sealed-room-device/v1", borsh(chain_id, account, key))`. A key
  names one device: a key any row holds is refused `already_exists`, except the same account and
  signer publishing it again. A device is live while its row stands and identity still maps its
  signer to its account; `RetireDeviceKey` retires it, and `DeviceKeys` answers it with its signer,
  scheme, sig and `framed_under`, as today.
- **Credential**: `basic` (`0x0001`), whose identity is
  `borsh(("ducktape/sealed-room/credential/v1", chain_id, account))`, and whose leaf `signature_key`
  is the device key.
- **`PublishKeyPackages { device, key_packages }`**, from the account that published `device`,
  in a frame signed by the device's signer. Each is an `MLSMessage` `key_package` whose leaf node's
  `signature_key` is `device`, whose credential names this network and the device's account, and
  whose suite the protocol version lists. chat keeps each until an add uses it, then deletes it,
  except a device's last one, which stays after use: what MLS calls a last-resort KeyPackage. So
  a device stays addable however many commits and generations take its KeyPackages while it is
  away, at the cost of its init key being reused across those adds; the device publishes fresh ones
  when it is back, and the first of them retires the reused one.
- **What a member checks of every leaf it meets** (in a Welcome's tree, in an add): the credential's
  identity decodes to a network and an account; `DeviceKeys` for that account on that network lists
  the leaf's `signature_key` as live; and its `sig` verifies, by the member itself, over the
  statement framed under its `framed_under` id. A leaf that fails makes its commit unprocessable
  (section 8).

## 6. chat's ops

Each op below but `StartGroup` is refused `wrong_state` in a room with no MLS generation, and every
one that carries an MLS message checks that the message's `group_id` is the room's current
generation's. Epochs are ordered by generation, then by epoch within it.

### 6.1 `StartGroup { channel_id, generation, commit, welcome, tree }`

Starts the room's next generation: sealing a room, moving a seal room onto MLS (section 9), moving
to another suite or protocol version, or recovering from a commit the members can't process
(section 8). The sender makes the group alone at epoch 0, off chain, with `ducktape_room` and
`required_capabilities` set, and `commit` adds the readers' devices, taking it to epoch 1.

Who may send it: a reader, from a live device that `commit` names at leaf 0, in a frame signed by
that device's signer, at any time. chat makes a new generation hold every reader's device it can
add (below), so starting one admits no one the room doesn't and leaves out no reader.

chat checks:
- the room is a direct room, or a members-only room whose readers are all people (an open room is
  refused `invalid_input`, since anyone reads it);
- `generation` is the room's current one plus one (1 for a room with no MLS generation);
- `commit` is a `mls_public_message` commit at epoch 0 from leaf 0, with the group id of section 4,
  in a listed suite, and its adds as `Commit`'s below;
- its adds are exactly one KeyPackage for each live device of every reader that has a KeyPackage
  in chat, leaf 0's device aside. A device with none joins the generation later, by a `Commit`;
- in a direct room, both members have a device in it.

It sets the current generation and epoch 1, the leaf table, the Welcome and the tree. From then on,
chat takes no post, commit or history share at an earlier generation.

### 6.2 `Commit { channel_id, commit, welcome, tree }`

Who may send it: a reader, from the live device at the commit's sender leaf, in a frame signed by
that device's signer.

chat checks:
1. `commit` is a `mls_public_message` commit at the current epoch, from a member leaf.
2. Its proposals are by value, and each is an `add` or a `remove`.
3. Each `remove` names an occupied leaf other than the sender's own, no leaf twice, whose device is
   no longer live, or no longer a reader's, or is a device of the sender's own account. One reader
   doesn't remove another reader's live device; unseating the reader is how a reader goes. RFC 9420
   forbids a committer removing itself; a device leaves by another device's commit.
4. Each `add` carries a KeyPackage chat holds, of the generation's suite, of a live device of a
   reader that no leaf of the generation holds, and no device is added twice: RFC 9420 holds a
   group's signature keys unique, and the device is its signature key.
5. `welcome` (an `MLSMessage` `welcome`) and `tree` (a blob id, the ratchet tree after the commit)
   are given exactly when the commit adds.

It applies the leaf table as RFC 9420 applies the proposals: each `remove` blanks its leaf, then each
`add`, in order, takes the leftmost blank leaf, or the next leaf past the last. It advances the epoch,
takes the KeyPackages the adds used (section 5), keeps the commit, indexes the Welcome under each added device,
and records `tree` for that epoch.

A commit and its Welcome are one frame, so their size is bounded by `abi::BLOCK_BYTES` alone; adds
beyond one frame go in the next commit. Today's `KEYS_PER_ACCOUNT` and `DEVICES_PER_ROOM`, which
exist only so one rekey's wraps fit a frame, have no counterpart.

A device that has not committed in a generation sends an empty commit with a path before its first
post there. The tree fills sooner that way, and a filled tree makes a removal cost about log₂ of the
group (PoC r7: 1,331 bytes at 257 members filled, against 21,589 sparse).

### 6.3 `PostSealed { channel_id, message_id, thread, message }`

`message` is an `MLSMessage` `mls_private_message` of content type `application`, whose application
data is the borsh of the message's `Vec<chat::Block>` and whose `authenticated_data` is
`borsh(("ducktape/sealed-room/post/v1", channel_id, message_id))`.

Who may send it: a reader, in a frame signed by the signer of a device of theirs that holds a leaf
of the current generation.

chat checks the message's epoch is the current one, its `authenticated_data` exactly, and that no
leaf of the generation holds a device that is no longer live or no longer a reader's: while one
does, the post is refused `wrong_state` "commit first", until a commit removes it. A reader opening
the post checks that the sender its credential names is the account chat records as the author; a
post whose sender is someone else doesn't open.

What else a sealed room takes is unchanged: reactions (a fully-qualified emoji only), deletes (which
drop the ciphertext), membership, archiving, holds, listening and notices, and in a members-only room
its public name and meta. Every other op that carries text is refused, as today.

### 6.4 `ShareHistory { channel_id, from, to, message }`

A history share (section 7). Who may send it, and what chat checks, are as for `PostSealed`, with
`authenticated_data` = `borsh(("ducktape/sealed-room/history/v1", channel_id, from, to))`. `from`
and `to` are the first and last epoch it carries, each a `(generation, epoch)`; chat checks that
`from` is at or before `to`, and `to` before the share's own epoch.

### 6.5 Queries

Each answers anyone, and each that can grow takes a page.
- `Group { channel_ids }`: each room's current generation, suite, version, epoch and leaf count.
- `Commits { channel_id, generation, from_epoch, page }`: the commits in order, for a device to catch up.
- `Leaves { channel_id, generation, epoch, page }`: the leaf table at that epoch, leaf to device.
- `KeyPackages { devices, page }`: the KeyPackages chat holds for each device.
- `Welcome { channel_id, device }`: the newest Welcome that added the device, with its epoch and tree blob.
- `Shares { channel_id, page }`: the room's history shares, each with its seq, its own epoch, `from` and `to`.
- `Sealed { channel_id, seqs }`: as today; a post's message bytes in place of seal's nonce and ciphertext.

## 7. The history share (M5): `ducktape_history`

A history share gives every current reader the secrets of the room's earlier epochs. It is an MLS
application message, so it needs no new MLS wire format or proposal; its `authenticated_data` label
(section 6.4) tells it from a post. Everyone who can open it is a member at its epoch, and every
current reader may read the room's history (section 2), so sharing with the whole group is what the
guarantee asks for.

Its application data is `borsh(HistoryShare)`:

```
enum EpochSecrets {
    Seal { epoch: u64, key: [u8; 32] },
    Mls {
        generation: u64,
        epoch: u64,
        group_context: Vec<u8>,
        sender_data_secret: Vec<u8>,
        encryption_secret: Vec<u8>,
    },
}
struct HistoryShare { secrets: Vec<EpochSecrets> }
```

- `Seal` is a seal epoch's 32-byte room key (section 9).
- `Mls` is an MLS epoch's `sender_data_secret` and `encryption_secret` from RFC 9420's key schedule,
  from which every sender's ratchet and the sender data key derive, and its serialized
  `GroupContext`, which a message's signature covers. The sender's signature key is the device
  `Leaves` names at that leaf and epoch.

### 7.1 The chain of shares

A share carries the secrets of the epochs `from` through `to`, every one of them, and fits one
frame. The shares posted at one epoch P together carry every epoch from Q through the epoch before
P, where Q is the epoch an earlier share was posted at, or the room's first epoch, seal epochs
included. A history that outgrows a frame is split across several shares at P, each naming its
range.

A device that joined at epoch e opens the shares posted at the first epoch at or after e that has
any. They hold Q, so it opens the shares posted at Q, and so on back to the room's first epoch. Each
epoch's shares hold only what came since an earlier one, so what the chain carries grows with the
room's epochs, not with its joins.

### 7.2 Who shares

The sender of a commit that adds devices posts the shares at the new epoch, right after it. If it
doesn't, any member device may. A share that doesn't open, or a gap in the ranges, is mended by any
member device posting, at the current epoch, shares that carry every epoch from the room's first.

### 7.3 What a device keeps

A device keeps the `EpochSecrets` of every epoch it could read, its own and those shares gave it, so
it can reread history from the chain and share it on. This departs on purpose from RFC 9420's
deletion schedule for those two secrets; section 2 names what it costs.

## 8. When something goes wrong

- **A lost race**: a device whose commit lost its epoch discards it and builds again on the winner.
- **A post at an old epoch**: refused; the device encrypts it again at the current epoch.
- **A commit chat took that a member can't process** (an update path that doesn't decrypt, a bad
  signature, a leaf that fails section 5): that member can't follow the generation. It, or any reader,
  starts the next generation (section 6.1). The commit's sender is on chain by its leaf, and the
  room's owner can unseat them.
- **A device that lost its state**: its account retires it (`RetireDeviceKey`), from another of its
  devices or by removing its signing key in identity, so any member's commit may remove it as no
  longer live. It comes back as a new device.
- **Order of persistence**: a device writes its new state before it sends anything at a new epoch,
  so it never reuses a ratchet generation, which would reuse a nonce.

## 9. One protocol, and moving seal rooms onto it (M9)

Every sealed room runs this protocol. The seal scheme stays only to read what it sealed.

- A room sealed after this ships starts at generation 1 with `StartGroup`. `Seal` is refused from
  then on.
- A room already sealed by seal keeps its seal epochs as generation 0. The first reader's device
  whose client speaks this protocol to open it sends `StartGroup` for generation 1, then shares
  carrying every seal epoch key the device holds, as `Seal` entries, from the room's first epoch,
  split across frames as section 7.1 says. From
  `StartGroup` on, chat refuses `Rekey`, `Wrap`, `Unopenable` and seal-form posts in that room; its
  seal posts and wraps stay readable through `Sealed` and `Wraps`. A reader whose clients don't speak
  this protocol yet sees "🔒 Sealed message" for new posts until they update, the line every reader
  already sees for a post it can't open.
- Seal device keys (`PublishDeviceKey`'s X25519 rows) stay, to open old wraps. MLS devices are new
  rows (section 5). Once no room on a network is left on seal, its seal ops, `PublishDeviceKey`
  included, are retired there.

## 10. Rooms across networks (M11, pending eddy, written at its default)

Today a sealed room's readers are its home network's accounts: chat refuses a user of another
network (an account identity issued for a link, `Kind::Foreign`) as a reader. The default for when that changes: the home network's
chain is the room's Delivery Service for every reader, wherever their account lives. A reader of a
linked network sends its device, KeyPackages, commits and posts to the home chat through crosspond,
and the members check its device against its own network's `DeviceKeys`, as section 5 already allows
(`framed_under`, the credential's `chain_id`). Version 1 takes the home network's readers only, and
this section is specified further once eddy answers.

## 11. Versions (M12, pending eddy, written at its default)

Each generation carries its protocol version in `ducktape_room`; this document is version 1. A
version changes only by a new generation, never inside one, and chat refuses a generation of a
version it doesn't know. A version fixes the suite list, the labels, the proposal profile and the
ops and queries above.

## 12. What changes when it is built

- **chat program**: `PublishDevice`, `PublishKeyPackages`, `StartGroup`, `Commit` and `ShareHistory`;
  `PostSealed` takes an MLS message; the queries of section 6.5; the seal ops refused as section 9
  says; `KEYS_PER_ACCOUNT` and `DEVICES_PER_ROOM` go. These op and query shapes and the device rows
  are the protocol: a breaking change, rehearsed on a freshly founded network before it reaches any
  network (rules.md 21).
- **chat-view**: an MLS client (openmls, patched in our own tree to build without JS; mls-design.md
  section 5), keeping its state as M6 decides.
- **seal crate**: kept, to open seal rooms' old bodies and for browser-view's device sync.
- **blobs**: each adding commit's ratchet tree is a blob.
- **Clients elsewhere**: a client of another network implements RFC 9420 and this document.

## 13. Labels and numbers

| What | Value |
|---|---|
| MLS version | `mls10` |
| Suites, version 1 | `0x0001` MLS_128_DHKEMX25519_AES128GCM_SHA256_Ed25519 |
| Credential type | `basic`, `0x0001` |
| `ducktape_room` extension type | `0xF0D7` (GroupContext) |
| Group id label | `ducktape/sealed-room/group/v1` |
| Credential identity label | `ducktape/sealed-room/credential/v1` |
| Device statement purpose | `sealed-room-device/v1` |
| Post `authenticated_data` label | `ducktape/sealed-room/post/v1` |
| History share `authenticated_data` label | `ducktape/sealed-room/history/v1` |
