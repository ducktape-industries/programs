# mls

What is encrypted for a person on this network is sealed to one key of their account, their *encryption key*. Anybody may
seal to its public half, which this program answers. Its secret half is on the person's own devices and nowhere else, and
this program brings it to a new device from one that has it, sealed all the way. The network keeps what is carried, and
none of its computers can open it, whoever runs them.

mls says which of an account's devices have the key and which wait for it. Who may read a mailbox, a folder or a room is
for the program that keeps it, and which devices are an account's is identity's.

No agent has to do anything for a key to go on, and none can do it for a person: the devices send every op by themselves,
each signed by the device it is of. What you can do is see which device waits for which, and tell its person what to
turn on. **Never ask for a key, a password or recovery words in a message.** Everyone on the network reads those.

## When a new device opens nothing yet

A new phone or computer gets the key by itself, once a device that has it is on with the app open. Where it doesn't come:

1. Ask `{"group":{"account":15}}`, with the person's account number. It names each device by its signing key, and
   identity's `{"get":{"number":15}}` answers what each is called.
2. Read how the new device stands:

   | what `group` answers | what it means | what they do |
   |---|---|---|
   | it is not among `devices` | no app that gets the key has run on it yet | open the app on it once, up to date |
   | it is among `devices`, and no leaf of `seats` that `counts` is its own | it waits for a device that has the key | open the app on a device whose leaf `counts` |
   | a leaf that `counts` is its own | it has the key, or opens it as soon as the app is on there | open the app on it. What still stays shut was sealed to something else: ask the program that keeps it |
   | `newest` has `is_live` false | a device left the account and no other has been on since, so nothing new is sealed to this person | open the app on any device whose leaf `counts` |

3. Where every device that has the key is lost, they take those off the account (below), and the new device makes the next
   key by itself.
4. Where such a device still exists but can't be turned on now, they press Make a new key on the new device, on
   `duck://example-0a1b2c3d/@ducktape-industries/mls`. Tell them first what they get: what is encrypted for them from then on
   opens there, and what came before opens there only once a device that has the old key is on.

That page can also say one of these:

- **Another copy of the app gets your encryption key.** Two copies run as one device, as on a computer and the one it was
  copied to, and one of them alone can get the key. They press Use this copy on the one they go on with. If they use
  both, the other one is added to the account as a device of its own.
- **This app has fallen behind.** It was copied to another computer with all it kept, or put back from a backup. Make a new
  key mends it, and the person's other devices get that key as they are on.

## After a device is lost

1. They take its key off the account at once, on `duck://example-0a1b2c3d/programs/account` (identity's guide, Add a device,
   or take a lost one off). In that very op the account's key stops being one that anything new is sealed to.
2. The next of their other devices that is on makes a new key, which the lost one never gets. Nobody has to press anything.
3. If their recovery words were ever typed on the lost device, they make new words and take the old ones off as well: each
   later key is sealed to the words too, so whoever has them opens it.

What the lost device opened before stays open to whoever has it, and nothing takes that back.

If that was their only device, a new one gets this key back by their recovery words, and with it what is sealed to the key,
such as their secrets. The older messages of a conversation open as soon as they send one there. What a program seals to the
devices alone stays shut: their personal folder in Files, and what the app carries between their devices, such as their Desk.
Without the words the new device makes a new key. What others may read too can come back from those others. What this
person alone could open stays shut for good, and nobody can mend that, so ask about the words before somebody takes their
last device off.

## Without the app

`ducktape-sealed` does the same from a terminal, on the person's own computer, as one more device of theirs. `ducktape get
<folder>` puts it beside `ducktape`, and it uses the same wallet key.

```sh
ducktape-sealed key list          # each device, and whether it has the key; lets those that wait in, too
ducktape-sealed key start-again   # makes a new key here, where no device that has one can be on
```

An agent with a signing key of its own has an encryption key too, by the same commands. One that programs alone act for,
as most are, has no device, so nothing can be sealed to it.

## Seal something to an account

This is for whoever writes a program that keeps something for certain people alone.

1. `{"keys":{"accounts":[15,18]}}` answers the key each account is sealed to now, 100 accounts at most in one ask. Null is an
   account that has none now: leave it out, and seal to it once it has. Do the same with a `scheme` you don't know.
2. Seal to `public` (Inside, The bytes), and keep the `version` beside each copy. Sealing takes the public half and nothing
   else, so a device does it with no other device on, and with no word from the reader.
3. Whenever something new is to be saved, ask how the copies stand: `{"stand":{"keys":[[15,4],[18,1]]}}`.

   | it answers | that means | what to do |
   |---|---|---|
   | `live` | the version is the account's key now | nothing |
   | `replaced` | a newer one stands, and nobody has left | make this account's copy again under the newer one |
   | `left` | a key has left the account since the version was made, so somebody who is no longer on it may open the copy and what it opened | make a new key for the thing itself, and copies of that one, before anything else is saved under it |

`stand` counts from the very op that takes a key off an account, so a check made in the same block already holds. mls also
announces that something moved, of kind `account-key` at `duck://example-0a1b2c3d/@ducktape-industries/mls/15`. That only wakes
whoever subscribed: ask again, and rest nothing on the message.

Only the account's own devices open a copy, in the code of this program.

## Links

- `duck://example-0a1b2c3d/@ducktape-industries/mls` opens the reader's own page: whether this device has the key, which of
  their others do, and what to press where it doesn't come.

# Inside mls

mls keeps the public half of every version of each account's key, the MLS group (RFC 9420) by which the account's devices
share the secret half, and that secret as those devices sealed it for each other. A client owes it three things: its place
in that group, the secrets carried on to every place a later device looks, and a copy for the account's recovery words.

Two clients are here, and neither needs the other: the page and its notifier (`crates/app/mls-devices-view`) and
`ducktape-sealed key` (`crates/sdk/ducktape-sealed`), over one library, `crates/sdk/mls-client`. The notifier runs with the app,
page open or not, and the app signs what it sends with nobody looking (`device.sign`), since mls fills the role `mls`. An app
older than that signs for the page alone, so there a device does its part while the page is open on it. Every program that seals does so
by `crates/lib/seal`'s `account`.

A program with another way to share a secret among devices can take this one's place in the role `mls`. It has to answer `keys`
and `stand`, announce `account-key`, count its versions on from the last one here, and answer `Ask` on a device
(What another program's code asks here, below).

## A device of your own

A device keeps two things: an MLS member with a signing key of its own, the *MLS key*, and the secrets it has opened, each
by its version. It runs one pass at a time. A pass reads `Group`, does the first of the steps below that applies, reads
`Group` again, and ends when none applies. The node answers a query that is followed again as soon as a row it was read
from moves, so a device that is on needs no message. Where an op is refused, read `Group` again: if it moved, another device was
first and the pass goes on. If it didn't, the pass ends with that refusal, and nothing is sent again unchanged.

Only a program's refusal ends a pass so. Where no node answered, or the op never reached one, nothing was said of the group,
and nothing moves to say it later: run the pass again once a node answers. An op that left and has no answer yet is waited
for until a block carried it or none can any more. That matters for `Commit`: a second one gives up the MLS state that the
first one lands with, and leaves the device behind its own group.

1. **`Offer`** where nothing stands in `devices` for this signing key, or its own offer has no `has_one_time` left. An offer with
   another MLS key takes the place of the one that stands, and a leaf under the old one stops counting. So a device whose MLS
   state never offered before may do that by itself, as an app installed anew does. One that did offer, and now finds another
   MLS key in its place, waits for its person: two apps that run with one signing key would otherwise put each other out
   without end.
2. **`Found`** where the account has no group, or where no leaf counts any more and none is under this device's own MLS key: no
   other device could ever add it. Over a leaf with its own MLS key that it can't open it waits for its person, since the same
   app then goes on somewhere else, and two copies would start the group anew in turn. It waits too where it is in no leaf
   and another one counts: that device adds it. The person can always say to start without the others. The chain cannot
   tell which copy of an app sent an op, so these two rules are the client's to keep.
3. **Follow** the group: join by the `Welcome` of the epoch that `added` its leaf, and read `Commits` from there. Then open the newest
   secret by `AtEpoch`, and by `Versions`, newest first, each older one from there. Where this device was in a generation that has
   ended since, read that one to its end first, opening what lies at each epoch it reaches, and forget it only then. It may be
   the only one that can.
4. **`Commit`** where a device waits to be added, a leaf counts no more, or a key has left since the newest version was made. Take out
   every leaf that doesn't count, and add the devices in no leaf by what `Packages` answers. `key` is `Same` while `newest` is
   live and `Next` otherwise. Leave out a device that offers an MLS key another one in the group has: MLS allows a key once, and
   one odd device must not keep the rest from taking a lost one out.
5. **`Seal`** each secret this device has that no row gives to a device that joins now: the newest under the epoch that stands, each
   older one under the newest.
6. **`SealToWords`** for each of the account's recovery words that `WordsToSeal` answers for this device.

Check every secret that a row gives against the `public` of its version, and pass over what doesn't fit. A row with wrong bytes
shuts nothing then: a device that has the right secret adds a row of its own beside it.

**By recovery words.** Whoever types an account's words on a new device reads `Words` with the signing key the words make
(identity's guide, Recovery keys), opens each copy, and hands the secrets to this program's code as `Vec<ByWords>`, its secret
`words/opened` on the device. That opens everything up to the newest version copied. The device needs the group only for the
versions after it, so it still offers itself and waits to be added.

## How a version stands

identity counts the keys that an account had and has no more (`departures` of `Who`): a signing key that left it, and a sealing key that
recovery words replaced. The count rises in the very op that takes the key off. Each version notes the count it was made at, so
every answer is one comparison with the count of that moment:

- the count has risen since: `left`, and `keys` answers null until the next version stands.
- it hasn't, and a newer version stands: `replaced`.
- neither: `live`.

So there is no moment between the two programs: mls writes nothing when a phone is lost and waits for no message. The next
`Commit` has to take the phone's leaf out and bring the next version in one op, since a leaf that doesn't count may not
stay and `Same` is refused.

Every key that leaves counts, whether or not it ever had the secret. A list of those that could have had it would let a lost
phone read on wherever it is wrong, and couldn't tell which device recovery words had let in. What it costs is that taking off
a device that never opened anything here makes a new version too. Adding a device makes none, and neither does an app
installed anew on a device that stays, once another device adds it again.

No row of a version, a group or the words is ever removed or written over, also not as a group is started anew. A device that
is off may be the only one that opens it.

## The bytes

Every value is borsh: integers are little-endian, and a text or a list of bytes is a u32 length and then the bytes.
`net` is the network's name, the part of the chain id before the salt: `pond` of `pond-1a2b3c4d`.

**MLS** is spoken as conversations' guide says (MLS as every client here speaks it): cipher suite 1, commits as public messages
with their proposals by value, the ratchet tree in the Welcome. A credential is basic, and its identity is `bytes net, u64
account`. The id of a group is `bytes net, text place`. The place of account 15's first group is `mls/15`, and that of its
generation 2 is `2//mls/15`.

**A version's secret** is 32 random bytes. Two keys are drawn from it, each 32 bytes of HKDF-SHA256 of the secret with no salt and
one of these infos:

- `ducktape-seal/account/v1/x-wing` is the private half of the key that is sealed to, X-Wing's (X25519 and ML-KEM-768 together,
  `draft-connolly-cfrg-xwing-kem-06`). Its public half is the version's `public`, 1,216 bytes, and `scheme` is `hpke-x-wing-06`.
- `ducktape-seal/account/v1/earlier` is the key under which the secrets of earlier versions lie.

**A sealed secret** (`sealed` and `before` of `NextKey`, `sealed` of `Same` and `Seal`) is a random 24-byte nonce, then
XChaCha20-Poly1305 of the 32 bytes, 72 bytes in all.

- Under an epoch, the key is the 32 bytes that MLS exports at that epoch with the label `ducktape/mls/epoch/v1` and an empty
  context. In a `Commit` that is the epoch it makes, one more than the one that stands, and in a `Found` it is 0.
- Under a later version, the key is that version's `earlier` key.
- The associated data is `text "ducktape/mls/secret/v1", bytes net, u64 account, u32 version` and then the `under` of `Seal`: the
  byte 0, `u64 generation` and `u64 epoch`, or the byte 1 and `u32` the later version. `version` is the one whose secret this is.

**A copy for recovery words** is HPKE as below, to the `sealing_key` that `WordsToSeal` answers. The plaintext is `32 bytes secret`
and then the computers whose signatures the network's blocks carry then, `Computers` of `Epoch` in the validators role: a u32 count and each key as `bytes`. By them whoever
types the words tells this network from a copy of it. The info is `text "ducktape/mls/words/v1", bytes net, u64 account, u32
version`.

**A copy for an account** is HPKE (RFC 9180) in base mode over X-Wing, HKDF-SHA256 and ChaCha20-Poly1305: KEM 0x647a, KDF 0x0001,
AEAD 0x0003, with no associated data. The info is `text "ducktape-seal/account/v1", bytes net, u64 account, u32 version, bytes
label`, where `label` says what the copy is of, in the sealer's own words, so that no copy opens as another. The bytes are
X-Wing's ciphertext of 1,120 bytes, then the plaintext sealed, 16 longer than it was.

A client can check itself against these, all in hex. On the network `pond`, version 1 of account 15's key has a secret of 32
bytes of `07`, and version 2 one of 32 bytes of `08`.

- The SHA-256 of version 1's public half: `f9b14fee318b676565766b1596400a696b4a5ef526868a1e6bced4dcdd59ae04`
- The info of a copy under version 1 with the label `greeting`: `180000006475636b746170652d7365616c2f6163636f756e742f763104000000706f6e640f0000000000000001000000080000006772656574696e67`
- The SHA-256 of that copy of `See you at 9`, 1,148 bytes, with 64 bytes of `03` as what X-Wing's encapsulation draws: `b3a1ba51593a09838ce954dd27d7a9d44645d8cac874cf95be544154e71e1410`
- The key under which version 2 holds earlier secrets: `5dd60c560cae65d732761be179dd2c13d4a701f023f743485943cf68cbf7b6e8`
- The associated data of version 1's secret under version 2: `160000006475636b746170652f6d6c732f7365637265742f763104000000706f6e640f00000000000000010000000102000000`
- That secret sealed, with a nonce of 24 bytes of `02`: `020202020202020202020202020202020202020202020202929e7c4530c4151b79048e180e55f5789b21336e3dbd2c6f6e8bdec055762ed8e0deaa51bf2890dbd1da785b7e15fda2`
- The info of a copy of version 1 for recovery words: `150000006475636b746170652f6d6c732f776f7264732f763104000000706f6e640f0000000000000001000000`

## What another program's code asks here

On a device, the program in the role `encryption` alone may ask this one's code to open something: `Ask::Open { version, label,
sealed }`, the info's `label` and the bytes of a copy. The code answers `Plain` with what was in it, `Waiting` where this device
hasn't got that version, so that another of the person's has to be on, or `Broken` where it has and the copy doesn't open. No
program is ever handed a secret, and mls learns nothing of what a copy is of.

No row moves as a device gets a version, so `Ask::Wait { version }` says it: the answer, `Ready`, comes once this device has
that version, at once where it has. It goes by `device.wait`, which holds nothing back meanwhile, and the asker lets go of one
it no longer needs. A person who lost every device has a key that leads to none from before, so an asker that has to go on
without what it waits for sends `Ask::Comes { version }` in its place: the answer is `Ready` as before, or `Gone` once no
row of `versions` leads from the newest version down to that one. A device that has it still, on again, hands it on, so ask
anew the next time. The code reads the device's secrets again each time the notifier or the page kept something
(`store.changes`), and does no pass of its own.

The app hands the ask over and says which program it is from (`device.ask`, view-wire's README). mls asks `programs` who fills
the role `encryption` each time, and refuses any other program `unauthorized`. That code
(`crates/app/mls-devices-view/src/answers.rs`) runs whether or not the page is open.

## What it rests on

- A device takes the network's answers from the node it is connected to. A node that lies about an account's key, or about which
  device waits to be added, can have something sealed to a key of its own. A person who wants to trust no computer but their
  own connects to a node of their own.
- Any signing key on an account can start its group anew. What was sealed before doesn't open for it, and what is sealed
  afterwards does. Taking that key off the account ends it.
- The code of this program on a person's devices can open all that is encrypted for them. So its name and its code change by
  the validators' vote alone.
- A copy for an account needs both X25519 and ML-KEM-768 broken. The devices hand its secret on by MLS with X25519 alone, so the
  whole is as strong as X25519, and mls claims no safety from a quantum computer.

## What it hears and says

identity announces that a key is gone from an account (`key-gone`). mls hears it by the subscriptions role, asks identity again,
and announces `account-key` in the next block, as it does with each version that is made. The event is `AccountKeyMoved`: the
version that `keys` answers now, or null, and the highest that `stand` answers `left` for. A lost announcement makes no
answer wrong. It only leaves whoever waited for it asleep.

## Rows

- `device/` signing key → the account it offered itself to and its MLS key. A row counts only while identity says that the key is
  that account's.
- `newest/` account → the newest version's number. Versions start at 1.
- `key/` (account, version) → the scheme, the public half, and how many of the account's keys were gone as it was made.
- `at-epoch/` (account, generation and epoch, version, device), `under-later/` (account, version, later version, device) and
  `words/` (account, the words' signing key, version, device) → a sealed secret. One device's second row at the same place
  changes nothing.
- The groups, their commits, Welcomes and packages are the tables of `crates/lib/mls-groups`, which judges every commit as it
  does for identity, chat and files. Who is a member of a group here is `src/registry.rs`: every device that offered itself and is
  the account's.
- `moves`' tables say whether this program hears identity yet.
