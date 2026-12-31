# encryption

Some programs keep things that only a few may read: a mailbox, a shared folder, somebody's passwords. What is in such a
thing is encrypted on the devices of those who open it, and none of the network's computers can open it, whoever runs
them. encryption keeps the keys of all those things, each sealed to the accounts that open it. A person has nothing to do
for it: a new phone that is let into their account once opens everything the account opens.

The program that keeps the thing decides who opens it. encryption only does what follows: whoever is let in there gets
the thing's key from somebody who has it, and once somebody is let out, a new key is made that they never get. So nobody
is let into anything here, and there is no op for a person or an agent to send.

Whoever loses every device and their recovery words has lost their keys. What somebody else opens too comes back once
their account has a device again, since that person's device seals them the key. What they alone opened is gone, and
nobody can give it back: say so to somebody who is the only one to open something, and send them to
`duck://example-0a1b2c3d/programs/account`, where they get their recovery words.

## Somebody can't open something

First ask the program that keeps it whether they are to open it at all. A mailbox's readers are email's `Mailbox`, for
one. Where they are not among them, whoever may let them in does so there.

Then ask `{"openers": {"thing": {"program": "ducktape-industries/email", "kind": "mailbox", "id": "4"}, "page": {"after":
null, "limit": 50}}}`, which answers only one who opens the thing. Its `state` for them says what to do:

| what you see | what to do |
|---|---|
| `opens` | their account has the key. The device that shows nothing has not got the account's own key yet, or runs an old app: the guide of the program in the role `mls` says which (## When a new device opens nothing yet) |
| `no_key` | they open the app once, on any device of theirs |
| `no_copy` or `under_earlier_key` | somebody who has the key opens the app once. It goes by itself |
| `failed` | a device of theirs could not open the key it was sent. Their own device makes the next key as it runs. Where they stay so, an app here can't open what others make, or what it makes itself: report it as a fault |
| they are not listed | the program does not name them, so nothing is sent to them |

`{"key": {"thing": ...}}` answers anybody how the key itself stands. Where `version` is 0, or `is_current` is false, a key
is to be made: the next device of anyone who opens the thing makes it as it runs. Until then the program takes nothing new
to keep there, and says `no_key` or `key_behind`.

What was kept before somebody was let in opens for them too. Where only the older things stay shut, a device that had the
older key has not run since: somebody who was there before opens the app once.

## Keep something encrypted in a program of your own

Your program says who opens a thing and keeps bytes it cannot read. No line of encryption, of the app or of any other
program changes for it. All of it is the trait `Encryption` of the crate `encryption-role`, one half for the chain and one
for the screen.

1. **Name the thing** by a kind and an id of your own: `book` and `7`, with no slash in the id. It is as large as what one
   set of people opens. Not every entry is a thing: the entries of a book are texts in it, each named by what comes after
   the book's id and a slash (`in_thing(&book, "entry/12")`).
2. **Say who opens it, in the op that changes it.** The trait comes written, so one line implements it:

   ```rust
   impl encryption_role::chain::Encryption for Ledger {}

   // in the op that makes a book
   Ledger.create_key(ctx, &book, vec![me, partner])?;
   // in the op that lets Mina in and Joon out
   Ledger.change_openers(ctx, &book, vec![mina], vec![joon])?;
   ```

   Your op and this one are kept or refused together, so nobody is let out of a book whose key still counts. A book made
   again under an old name starts over: nothing of its old key goes to anybody. Where who opens a thing is changed in
   another program, as with a team, keep the version of the list that you told last, refuse to save while there is a newer
   one, and tell this program first, in an op of its own.
3. **Take a text only under the current key.** It comes as `encryption_role::Sealed { version, bytes }`. In the op that keeps
   it, before anything else: `encryption_role::chain::check(ctx, &in_thing(&book, "entry/12"), &text)?`. It refuses as `no_key`
   while no device made the first key, and as `key_behind` where somebody was let out while the text was on its way. Never
   take one under an older key: they could open it.
4. **Encrypt and decrypt on the screen**, by the other half of the trait, in the part of your view that answers other code:

   ```rust
   impl encryption_role::device::Encryption for Books {
       const PROGRAM: &'static str = "acme/ledger";

       async fn encrypt(&self, thing: Resource, plain: Vec<u8>) -> Result<Sealed, Error> {
           self.keys.encrypt(&thing, plain).await
       }

       async fn decrypt(&self, thing: Resource, sealed: Sealed) -> Result<Vec<u8>, Error> {
           self.keys.decrypt(&thing, sealed).await
       }

       async fn comes(&self, thing: Resource, version: u32) -> Result<bool, Error> {
           self.keys.comes(&thing, version).await
       }
   }

   view::export_answers!(encryption_role::Answering<Books>);
   ```

   `keys` is `encryption_role::device::Keys(host)`, and your screen uses the same. It hands a text over and gets it back: no
   key comes to your code. The app says which program asks, and encryption answers about that program's things alone. Whoever
   writes a text draws its name first, since a text that somebody moves to another name doesn't open there.

   Two things may be missing, and each has a wait of its own. Where `encrypt` or your own op says `KeyBehind` or `NoKey`,
   the thing has no key to write under: `keys.wait_for_next(&book, version).await` ends once the openers' devices, this one
   among them, have made one after `version`, `None` where the text had none. Then encrypt again and send. Whoever wrote it
   notices nothing. Where `decrypt` says `NoKey`, that text's version is not on this device: show that the text is encrypted,
   hold `keys.wait_to_open(&book, text.version)`, one for each version that is missing, and read again as each ends, since a
   key can come with no row changing. An older one can be missing while the newest is here. A view has
   `encryption_role::Waits` hold them.

   Such a wait may never end: somebody who lost every device makes a new key, and nothing leads from that one to what was
   encrypted before. Whoever has to go on without a text then asks `keys.comes(&book, text.version)`: it is true as the text
   opens here, and false once this account's devices went on without the key. A device that has it still, turned on again,
   brings it back, so ask anew the next time.
5. **Say what others may have.** Another program's screen gets a text of yours by `encryption_role::decrypt(&host, thing,
   sealed)`, and only once its reader pressed Open on a card that says who asks and what for. Where that answers `NoKey`,
   `encryption_role::comes(&host, thing, version)` is `keys.comes`, asked of your code. `called` words what for: "an
   entry in Accounts 2027". A program that is to have it without a card, because it has no screen, you name in `lets`, which
   may ask the network which program that is. That gives it every text of the things you say yes to, so name it for as few
   as can be.
6. **Say it in a notice**, where people are to hear of a text while their app is closed. The device that writes the text
   encrypts the notice's words too, `thing_keys::Words { by, text }`, by the name `thing_keys::notice_of(item)`, and your program
   keeps them and hands them on: `encryption_role::chain::noted(ctx, &named, words)?` is what your `Notifier` answers as
   `sealed`. Their phone opens it, and one that can't shows what your program says to anybody.
7. **Name the role** `encryption` among those your program works with (`Requires`). What is encrypted is hidden, and that it is
   there, when it came and how long it is are not.

Somebody who doesn't open the thing can put a text in it for those who do, as a mail comes to a mailbox: they encrypt it by
the public half that `Key` answers anybody (`thing_keys::seal_to`; The bytes, A text). That is a plain function, so a computer
that must not read anything back can call it as well.

A program that kept its things under keys of its own before moves over a thing at a time, with nothing encrypted anew.
`encryption_role::chain::bring_over(&Ledger, ctx, &book, readers)?` makes the key or tells who changed, in an upgrade's walk
as in the op that changes readers. New texts go under the new key from the first version on. A device that has an old key
hands it over with `keys.bring(&book, "key/3", old)`, by a name you choose, and whoever opens the book finds it with
`keys.brought(&book, "key/3")`.

## Links

- `duck://example-0a1b2c3d/@ducktape-industries/encryption` opens Encryption: what its reader opens here, and who else
  opens each, with what the devices of one who can't yet wait for. There is nothing to press in it. Send it to somebody who
  asks who can read something, or whose friend can't. No link opens a single thing there: link the mailbox or the folder
  itself.

# Inside encryption

encryption keeps who opens each thing, as its program said, the versions of its key, a copy of each for every opener, and
what is still to be done. The key that an account's copies are sealed to is the account's own, and so is the question which
devices have it: both are the affair of the program in the role `mls`. What opens a copy is never on the network.

A thing's key has *versions*, numbered from 1. Each is new random bytes, sealed to each opener's account, and it seals the
one before, so whoever opens the newest goes back to the first. A version is *current* while each copy of it belongs to
somebody who opens the thing, no key has left the account of one of them since the copy was made, and one copy at least
opens under a key its account has now. A new one is due as somebody is let out, as a device or recovery words leave an
opener's account, and where nobody is left who could open the newest.

encryption works that out as it is asked, from its own rows and from what `mls` says of the accounts (`Stand`), so there is
no moment in which a text goes under a key that somebody gone could have, and no message whose loss would hide it. What
`mls` announces only wakes the devices that have something to do.

Two clients are here, and neither needs the other: the screen's own parts (`crates/app/encryption-view`), which the app
runs whether or not that screen is open, and `ducktape-sealed` (`crates/sdk/ducktape-sealed`). Both go over one library,
`crates/sdk/encryption-client`. In the app one part does what is owed (`notifier.rs`), and one answers other programs' code
(`answers.rs`, the role's `Ask`).

## A client of your own

**Have the account's key.** A device gets it as the guide of the program in the role `mls` says (## A device of your own).
Everything here is sealed to it, and a client needs nothing else.

**To decrypt a text** that a program keeps as `{version, bytes}`:

1. `{"versions": {"thing": {"program": "acme/ledger", "kind": "book", "id": "7"}, "page": {"after": null, "limit": 20}}}`
   answers the versions, the newest first, each with your account's copy. `Key` answers `bound_to`, the program's name in all
   that is encrypted for the thing.
2. Open the copy of the version you need. Where you have none, open the nearest later one and go back from it: `backs` of
   version 4 holds the key of version 3. Several openers may have brought it, so take the one that opens to a key whose
   public half is version 3's `public`. Check a copy the same way.
3. A copy opens under the version of the account's key that its `under` names.
4. Open the text (The bytes, A text).

**To encrypt one**, take the newest version while `Key` answers `is_current`. A device that has no key of the thing yet does
it by the public half. Where the program refuses with `key_behind` or `no_key`, do what `Owed` asks, or wait until `Key` answers a
later version that is current, and encrypt it again.

**As it runs**, whenever it opens, so that a person has nothing to do for it:

1. `{"owed": {"page": {"after": null, "limit": 50}}}` lists what this account's devices are to do, a line a thing. Do each by
   itself, so one that fails keeps no other waiting, and begin at another one each time:
   - `new_key`: draw 32 random bytes, the key of the version after `newest`. Ask `Openers` who opens the thing and the `Keys` of
     `mls` what each one's copies are sealed to, and leave out an account that has none. Your own account's copy has to be
     among those you send, so without a key of its own do nothing yet. Send `NewKey` with `over` the `newest` it answered, the
     public half, up to 50 copies, and, where `takes_back` is true and you can open the version before, `back`. Bring the
     other copies with `Copies`. `wrong_state` says that another device was first.
   - `copies`: open the newest version, ask `Openers`, and seal its key to each whose state is `no_copy` or
     `under_earlier_key`: `Copies`. One refused as `stale` names an account whose key has moved since: read its `Keys` again.
   - `backs`: for each version named, open it and the one before it, and send `Copies` with `back` and no copies. Pass over one
     of which you can't open both: its earlier key may be lost for good, and the others still want theirs.
2. `{"things": {"page": {"after": null, "limit": 50}}}` answers every thing the account opens with its newest version's copy. Where
   a copy does not open though this device has the account's key its `under` names, or opens to a key with another public
   half, say so: `CopyFailed`. `Owed` then asks you for the next version. The keys that do open are what a phone needs to read
   notices while its app is closed (A notice).

A client that stays open reads `Owed` again as the rows it was answered from change. Where a call fails, nothing of it is
written down: what is owed stays owed. Every op a device sends is signed with its person's own key and sent in person.

## The bytes

Every value is borsh: integers are little-endian, and a text or a list of bytes is a u32 length and then the bytes. `net` is
the network's name, the part of the chain id before the salt: `pond` of `pond-1a2b3c4d`. `<at>` says which version of which
thing: `bytes net, text bound_to, text kind, text id, u32 version`, with `bound_to` as `Key` answers it, which is the name the
program had when encryption first heard of it. All of it is in `crates/lib/thing-keys`.

**A version's key** is 32 random bytes. Two things are drawn from it, each 32 bytes of HKDF-SHA256 of the key with no salt and
one of these infos:

- `encryption/key/1/x-wing` is the private half of what anybody encrypts by, X-Wing's (X25519 and ML-KEM-768 together,
  `draft-connolly-cfrg-xwing-kem-06`). Its public half, 1,216 bytes, is the version's `public`, whose `scheme` is
  `hpke-x-wing-06`. Do nothing with a scheme you don't know. A key that somebody hands you is the version's where its public
  half is that one.
- `encryption/key/1/secret` is the version's *secret*, under which the openers themselves encrypt.

**A copy**, 1,168 bytes, is the key sealed to an account as mls' guide says (The bytes, A copy for an account), with the
`label` `text "encryption/copy/1", <at>`.

**The key of the version before**, 72 bytes, is a random nonce of 24 bytes and then that key, sealed by XChaCha20-Poly1305
under this version's secret. The associated data is `text "encryption/back/1", <at>`, with this version in it.

**A key that was brought**, 72 bytes, is made the same way under the version it was brought at, with the associated data
`text "encryption/brought/1", <at>, text name`.

**A text** has a name in its thing: what stands after the thing's id and a slash, or nothing for a text of the whole thing. Its
first byte says who encrypted it.

- `00`, an opener: then a random nonce of 24 bytes, and the text sealed by XChaCha20-Poly1305 under the version's secret, 41
  bytes longer than it was in all. The associated data is `text "encryption/text/1", <at>, text name`.
- `01`, anybody: then HPKE (RFC 9180) in base mode over X-Wing, HKDF-SHA256 and ChaCha20-Poly1305 (KEM 0x647a, KDF 0x0001, AEAD
  0x0003) to the version's public half, with no associated data and that same text as the `info`: X-Wing's ciphertext of
  1,120 bytes and then the text sealed, 1,137 bytes longer than it was in all.

**A notice** of a text is of the form `ducktape-encryption/1/noted`: `text by, text kind, text id, text item, u32 version,
bytes words`. `by` is the program that filled the role `encryption` then, whose keys open it. `words` is a text of the thing by
the name `<item>/notice`, and holds `option<text> by, text text`: who said it, where that is nobody on the network, as whoever
wrote a mail, and what the notice says.

A client can check itself against these, all in hex. On the network `pond` it is version 4 of the key of mailbox `4` of
`ducktape-industries/email`. The key is 32 bytes of `01`, the one before 32 of `02`. The copy is for account 18, under version 2
of its key, whose secret half is 32 bytes of `07`. The brought key is 32 bytes of `09` by the name `key/2`, and the text is `The
invoice for November` by the name `9f3c`. Each nonce is 24 bytes of `02`, and what X-Wing's encapsulation draws is 64 bytes
of `03`.

- The copy's label: `11000000656e6372797074696f6e2f636f70792f3104000000706f6e64190000006475636b746170652d696e64757374726965732f656d61696c070000006d61696c626f78010000003404000000`
- The SHA-256 of the key's public half: `685a0496fbbe3689661dd25566c7239d66d18c751852b63260666f9646f41c62`
- The SHA-256 of the copy: `bfefffb9c7d1b3d1bfea13736fedfadf3fe3adafda6c66c11f1c5df88c2fc1eb`
- The key of the version before: `020202020202020202020202020202020202020202020202969976057b226cf47bee0d3a9d08e940ef006462f2f917aadaa822d060f0f5bb43d4816d93ff32449498f858c50375db`
- The brought key: `0202020202020202020202020202020202020202020202029d927d0e702967ff70e506319603e24be40b6f69f9f21ca1d1a329db6bfbfeb0169f0fa7e9802b6130979ea9e39dfb09`
- The text as an opener encrypts it: `00020202020202020202020202020202020202020202020202c0f31127104e1899108f6a18f9659962a36d10059d9970da0ac8f5d8334324b4b527e8a2b42555ed`
- The SHA-256 of it as anybody encrypts it: `8696d5a5301d8fc87f8f1ca7f3401bece3c2796c2b84b868116886c762703b09`

## What it rests on

- A client takes the network's answers from the node it is connected to, and the app the code of its screens too: which key
  is an account's is that node's word. A person who wants to trust no computer but their own connects to a node of their own.
- The program in this role is trusted with all of it. Its own code runs on each device and has the keys, so whoever changes
  that code can have every device hand them to anybody. That is why the validators' vote holds its name, as it does that of
  the program in the role `mls`.
- The program that keeps a thing says who opens it. Whoever changes that program's code can let anybody in from then on, and
  devices will hand them the key.
- What a device sends is taken from the person's own key alone. Whoever makes a version knows its key, so one that somebody
  else has sent as them, by leave or by what they agreed to ahead (identity's `Entrust` and `AgreeAhead`), is refused.
- Whoever opens a thing could hand its key to anybody, as they could what is in it. A new version ends what somebody who was
  let out can fetch, not what they fetched before.
- X-Wing holds as long as either X25519 or ML-KEM-768 does. An account's own key reaches its devices by MLS, which rests on
  X25519 alone here, so all of it does.

## What it hears and says

encryption hears from the program in the role `mls` that an account's key moved (`account-key`), by the subscriptions role, and
looks again at what that account opens, 25 things a run, in runs it books by itself (`CarryOn`). It announces nothing. A device
follows `Owed`, whose rows change exactly as what is asked of the account does.

## Rows

A thing is (program, kind, id), under the name its program had as encryption first heard of it (`program-name/`).

- `thing/` thing → `ThingRow { newest, over }`: the number of its newest version, and which one was the newest as the thing was
  last created anew. None up to that one is ever current again, and the next holds nothing of it.
- `opener/` (thing, account) and `opens/` (account, thing): who opens it, both ways, as its program said.
- `version/` (thing, version) → `VersionRow { public, by }`.
- `copy/` (thing, version, account) → `CopyRow { under, is_failed }`, and its bytes in `sealed/`. `is_failed` is whether a device of the
  account said that it does not open.
- `back/` (thing, version, account): the key of the version before, as that account brought it. `gap/` (thing, version): nobody
  has.
- `brought/` (thing, name, account): a key from before the thing had one here.
- `owed/` (account, thing) → what the account's devices are to do, written only where that changes, since it wakes them.
- `looked/` account: which of its things are still to be looked at again.
- `moves`' tables say whether this program hears `mls` yet.

No row of a version, a copy, a back or a brought key is ever removed or written over but by a copy under a newer key, and none
as somebody leaves. It may be the only one that opens what is kept.
