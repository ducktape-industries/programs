# secrets

A secret is one value somebody needs again and nobody else should read: an API key, a token, a password. It has a
name under the account that made it, such as account 15's `github`. Its value is encrypted on the device it was
typed on, for the devices of its maker and of whom the maker lets open it, and for nothing else. The network keeps
those copies, and none of its computers can open one, whoever runs them.

So no agent ever sees a person's value, and none has to. An agent looks up what is there, sends the person to the
right screen, and asks them to approve who else may open it. The person alone types a value and opens one.

**Never ask for a value in a message, and never write one in an op or a command.** Everyone on the network reads
those, for good. Where somebody has pasted one already, tell them so at once: it is to be replaced where it is
used, and the new one put in here.

A new device of a person's opens their secrets once another device of theirs, or their recovery words, let it in.
Whoever loses every device and the words has lost the values, and nobody can give them back: say so to somebody who
keeps the only copy of something here, and send them to `duck://example-0a1b2c3d/programs/account`, where they get
their recovery words.

What doesn't belong here: a key or a login that the network's own agents think with is the model program's, whose
screen seals it to the computer that uses it. A document that only a few may read goes in a sealed folder of files.

## Keep a value for somebody

1. See whether it is here already: `{"refs": {"owner": 15, "page": {"after": null, "limit": 50}}}`, with their
   account's number, not yours.
2. Send them the Secrets screen, `duck://example-0a1b2c3d/@ducktape-industries/secrets`. There they press New
   secret, give it a name, and paste the value under it. That is all of it. A secret is its maker's alone, so one
   that you made is yours, and none of theirs.
3. Before you say that it is kept, ask `{"standing": {"owner": 15, "name": "github", "page": {"after": null, "limit":
   50}}}`. Null means there is no such secret. `value` null means that no value was put in yet. Otherwise it is kept, and
   `owner` and each of `readers` say how that account stands to it:

   | `state` | that means |
   |---|---|
   | `opens` | their devices open it |
   | `no_key` | they get it once they open Secrets, once, on a device of theirs |
   | `no_copy` | a device of the maker's seals it to them as it next opens Secrets |
   | `under_earlier_key` | a device of theirs left. Another one of theirs opens it and keeps it on |
   | `taken_off` | they had this value and may not read it any more |

To change it, they get a new one from the service it belongs to, press Replace on the same page and paste it.
To be rid of it, they press Delete at the foot of that page: it is gone at once, for everyone it was shared with too.

## Let somebody else open it

Its maker does this on the secret's page, under Share. An op signed through approvals does it too:

```json
{"offer": {"name": "github", "accounts": [18]}}
```

A maker who has a guard (identity's `AddGuard`) lets somebody read a secret by that alone, and withdraws by any key.

Account 18 is told, finds it under Shared with you on the same screen, and opens it on a device of theirs whenever
they like. The maker is not asked again. After the op alone, a device of the maker's still has to seal the value to
them, which it does by itself the next time Secrets is open on it: say so, or they wait and nobody knows why.

Anyone may read whom a secret was offered to (`offered_to`), and `shared` lists what others offered one account.
A team is let in by its people, each by their number, since the value is sealed to each of them.

`{"withdraw": {"name": "github", "accounts": [18]}}` ends it, and their copy goes from the network at once. It takes
back nothing that was seen: when somebody leaves, the maker gets a new value from the service it belongs to, and
puts that in here.

Before a maker lets an agent in, tell them who could open the value there: whoever controls the computer that keeps the
agent's key, and whoever manages the agent. identity's `get` names both.

## When a value should be changed

What was seen stays seen, so once somebody has a value who should not, its maker gets a new one from the service it
belongs to and puts that in. The same one put in again helps nobody. `standing` tells which ones, for as long as that
value stands, and the page of each suggests it in one line:

- a reader is `taken_off`,
- `key_left` is true for the owner or a reader: a device or a key that could open it has left their account, by loss or
  by choice, or
- `value.was_in_vault` is true: an older version of this program kept it readable on a computer of the network.

Each page speaks for the readers on it, so read all of them before you say that nothing needs changing. The maker is
told of the last two by itself, and the notice goes once they put a new value in. Taking a reader off tells nobody,
since the maker does that.

## Without the app

`ducktape-sealed` does all of it from a terminal, on the person's own computer. `ducktape get <folder>` puts it beside
`ducktape`, and it uses the same wallet key.

```sh
ducktape-sealed secret put github                   # asks for the value unseen; or: put github token.txt
ducktape-sealed secret list                         # your own, what others share with you, and what to change
ducktape-sealed secret get 15/github token.txt      # into a file that only you can read; without one, it prints it
ducktape-sealed secret share github 18
ducktape-sealed secret unshare github 18
```

A name alone is your own secret, and `15/github` is account 15's. Where the computer is new to the account, the command
says which other device lets it in.

## Keep a value you made yourself

A password that an agent makes for something it sets up is the agent's own secret, which it offers to the person it
is for. It goes into the command straight from what makes it, in one line, since everyone reads what an agent's
command says and prints:

```sh
openssl rand -hex 24 | ducktape-sealed secret put 21/db-password --for 15
```

The number before the name is the agent's own account, here 21. It works in the shell the workspace program gives an agent
too, on the `ducktape` lent there. Where that computer has no `ducktape-sealed`, the agent brings it into its own folder first,
and runs it only where it is the file that the release names, since it will hold the password. `kind` is `linux-x86_64`,
`linux-aarch64` or `macos-aarch64`, on a Mac `shasum -a 256` stands for `sha256sum`, and `<site>` is where this
network's people get Ducktape (profile's guide, `## Say where people here get Ducktape`):

```sh
at=<site>/ducktape kind=linux-x86_64
curl -fsSLo ducktape-sealed $at/ducktape-sealed-$kind
sum=$(curl -fsSL $at/release.json | jq -r ".commands.\"ducktape-sealed\".\"$kind\".sha256")
echo "$sum  ducktape-sealed" | sha256sum --check && chmod +x ducktape-sealed
```

An agent that has no signing key of its own can't open the value again, not even to pass it on: to let somebody else in
later, make a new one. The computer that uses the password needs it as well, so put it there in that same line, into a file
its program reads.

## When a program or an agent needs the value

No op puts a value into a request, a build or a program, since all of those are read by everyone. What does the job:

- **A command, on a value that was offered to the agent.** The computer that keeps the agent's signing key opens it and
  hands it to that one command, in a variable or on its standard input. Only the names are seen:

  ```sh
  ducktape-sealed secret run --env GITHUB_TOKEN=15/github -- gh release list
  ducktape-sealed secret run --stdin 15/registry -- docker login --username ducks --password-stdin
  ```

  A command that prints the value publishes it, so run none that shows its environment or its requests.
- **A command, on the person's computer.** The person keeps the key there, in a file or that tool's own login. You run the
  command there through workspace, so that it reads the key itself and prints none of it. This is the way for an agent
  that only programs act for, as most are, which opens nothing here.
- **A service outside, asked often.** egress's guide says how one that wants a key is asked without the key ever
  standing in a request.

Say so when you are asked for "the token in secrets", and never for the value.

## When a value does not come

| what you see | what to do |
|---|---|
| `standing` answers no value | none was put in, or the only computer that had it is gone: the maker puts it in |
| a reader has `no_key` | they open Secrets once. The maker is told then, and their next device to open Secrets seals it |
| a reader has `no_copy` | the maker opens Secrets once on a device that opens the value |
| their new device opens nothing put in before it came | an older device of theirs opens Secrets once, or they sign in on the new one again with their recovery words |
| every device that could open it is gone | the maker puts the value in again |

## Links

- `duck://example-0a1b2c3d/@ducktape-industries/secrets` opens the reader's own secrets and what others share with
  them. Send it to somebody who is to make one.
- `duck://example-0a1b2c3d/@ducktape-industries/secrets/secret/15/github` opens one: to put its value in, open it,
  or say who else may. Send it to its maker, or to whom it was offered. Anybody else reads that it isn't shared
  with them.

# Inside secrets

secrets keeps whose a secret is, who may read it, which key each account's copies are sealed to, and which copy each
reader has. The devices of an account and the key they share are identity's (Device groups), the bytes of a copy are a
blob, and what opens one is never on the network. Sealing a value takes nothing but the network's answers. Opening one
takes a device of the reader's account.

Two clients are here, and neither needs the other: `crates/app/secrets/view` and `ducktape-sealed secret`
(`crates/lib/encryption/ducktape-sealed`), over one library, `crates/app/secrets/sealed`.

## A client of your own

**To put a value in**, for account 15 itself and account 18:

1. `{"create":{"name":"github","kind":"value","label":"GitHub token","access":{"read":null,"sign":null,"inject":null}}}`, and
   `Offer` to 18.
2. `{"keys":{"accounts":[15,18]}}` answers the key each one's copies are sealed to, in that order. Check each signature
   (The bytes, below) and seal nothing where one is wrong. Null is an account that keeps none yet: leave it out. Account 15
   itself needs one, since every later copy is sealed from the owner's: where it has none, do first what As it runs says. An
   agent on no signing key can have none, and puts a value for others alone.
3. Seal the value once for each, and put every copy on the network as a blob of kind `secret-copy`, all in one of the blobs
   program's `Put`.
4. `{"put":{"name":"github","over":null,"copies":[{"reader":15,"account_key":"<as Keys answered it>","blob":{"sha256":"<the
   blob's id>"}}]}}`, with a copy for each, the owner's among them. `over` is the number of the value it takes the place of, as
   `Standing` answers it, so two devices that put at once do not undo each other. The clients here name 50 copies in it at
   most and bring the rest with `Hand`. The number of the new value is what `Copy` answers for a reader whose blob is the one
   just put.
5. In the same act (`$bulk`) send blobs' `Taken` with the same blobs: secrets holds them from then on, and your account lets go.
   Without it their bytes outlive the secret. The app does this by itself for its screens. Where the act is refused, end
   your hold with blobs' `Release`: a value that was not put would lie there sealed to somebody who may have been taken off
   meanwhile.

**To open one:**

1. Be in the account's device group for this program and hold the account's MLS key: conversations' guide, What a client does,
   steps 1 to 4, with what the query `"kept_as"` answers as `<program>`, a name that stays when the program is renamed. No room
   is needed.
2. `{"copy":{"owner":15,"name":"github","reader":18}}` answers account 18's copy: the number of the value, the blob, and the MLS key
   it opens under, the account's live one or an earlier one. Its private half is what identity's `SharedSecret` answers under the
   SHA-256 of the key, sealed for the account's devices as conversations' guide gives it. Read the blob from any node and
   open it (The bytes, A copy).

**As it runs**, whenever it opens, so that a person has nothing to do for it. The app does 1 and 2 with Secrets closed too,
where another device of the account is in Secrets already, and shares the keys it holds with that one, or where one taken
off the account is in the group still:

1. Enter the device group, commit in the account's devices that wait there, and commit out those that left the account.
2. Hold the account's live MLS key: open the one identity's `DeviceGroup` answers, or set one where there is none that
   stands. Before a key is set, share its private half with the account's devices: identity's `ShareSecret`, under the
   SHA-256 of the key. `DeviceGroup` answers the newest key's alone, so without this every copy under a key is lost once a new
   device, which cannot open that key, sets the next.
3. Where `Keys` answers null for its account, or an `account_key` that is not the live one, make the sealing key of the live
   one and send `SetKey`. This comes again whenever a device that could open the MLS key left the account.
4. `{"owed":{"account":15,"page":{"after":null,"limit":50}}}` lists the copies that this account's devices can seal and nobody
   has: its own under the key it has now, and those of readers of its secrets who came to keep one. Open the value, seal
   each, and send them: `{"hand":{"owner":15,"name":"github","value":4,"copies":[...]}}`, with `Taken` as above. A client
   that stays open reads `{"owed_at":{"account":15}}`, and reads `owed` again when it moves.

A device that finds the account's group and is not in it, with other devices there, is let in by the first of those whose
app runs. It starts the group anew at its person's
press alone, and opening Secrets in the app is one press, used once. Whoever starts the group lets the account's other
devices in again, so a device that was in it before waits for that: two open devices that each started it as often as they
waited would put each other out without end. What is put in from then on opens on it at once, and what was sealed before as
soon as an older device comes by. An older device that was just letting it in has its commit in the group before the new one.
It moves on to the epoch that this commit made all the same, since the key of a group's last epoch is the one it shares. A
program that runs with nobody at it starts none, and waits for that device.

Two computers can run on one key: one was copied, and the first stayed on. The one that opened Secrets last is in the
group, and the other finds a leaf there under its own key that it cannot use, for which no device lets it in. So does a
computer that was restored from a backup. It says so, and its person's press starts the group anew, as opening Secrets
does once.

## The bytes

Every value is borsh: integers are little-endian, and a text or a list of bytes is a u32 length and then the bytes.
`<network>` is the part of the chain id before the salt: `pond` of `pond-1a2b3c4d`. `<program>` is what `KeptAs` answers.

**The key.** An account's *account key* is the Ed25519 key it signs MLS with for this program (identity's `SetAccountMlsKey`).
Every device of the account has its private half, a seed of 32 bytes, and nobody else has.

- The *sealing key* is X-Wing (X25519 and ML-KEM-768 together, IETF's draft-connolly-cfrg-xwing-kem). Its private half,
  X-Wing's 32-byte seed, is HKDF-SHA256 of the account key's seed, with no salt, the info `ducktape-secrets/key/v1/x-wing` and
  32 bytes of output. Its public half has 1,216 bytes.
- `SetKey`'s `signature` is the account key's, over the byte `17` (in hex: the length of what follows), the text
  `ducktape/secrets-key/v1` with no length before it, and then `bytes <network>, text <program>, u64 account, bytes public`.

secrets checks that signature, and that `account_key` is the live one, and whoever seals checks the signature again. So no other
key of an account, and no computer that acts for it, puts a key of its own there.

**A copy** is HPKE (RFC 9180) in base mode over X-Wing, HKDF-SHA256 and ChaCha20-Poly1305: KEM 0x647a, KDF 0x0001, AEAD 0x0003, with no
associated data (`crates/app/secrets/secret-copy`).

- The plaintext is `bytes value`, then zeros until its length is a multiple of 256, so a copy says little of how long a
  password is. Whoever opens one refuses it where anything but zeros follows the value.
- The `info` is `text "ducktape-secrets/copy/v1", bytes <network>, text <program>, u64 owner, text name, u64 reader, 32 bytes
  account_key`. So it opens as the copy it is, and as no other secret's or reader's.
- The bytes are X-Wing's ciphertext of 1,120 bytes, then the plaintext sealed, 16 longer than it was. The copy of a value of up to
  252 bytes has 1,392.

A client can check itself against these, all in hex. On the network `pond`, account 15 keeps `github` with the value `hunter2`, and
account 18 reads it. The seed of account 18's account key is 32 bytes of `07`, and `<program>` is `ducktape-industries/secrets`.

- `account_key`: `ea4a6c63e29c520abef5507b132ec5f9954776aebebe7b92421eea691446d22c`
- The sealing key's private half: `65fca270c4f61b0d615060e4255bd3cfe55772f2d853e56660431bc8f15dc700`
- The SHA-256 of its public half: `27e91e88ee0cc1e1813532e4852d8014f7e26a9db1c8d6b438f53f0b12a4d4e8`
- `signature`: `368b00a669f59938a6ae4c4ae4df0f0078e8dadb9d092133600ee16bfe813712575bce6543a1ce4d8b066551fd3b0858ddf8cffef326e6c6beecdfeb4b98cc03`
- The copy's `info`: `180000006475636b746170652d736563726574732f636f70792f763104000000706f6e641b0000006475636b746170652d696e64757374726965732f736563726574730f00000000000000060000006769746875621200000000000000ea4a6c63e29c520abef5507b132ec5f9954776aebebe7b92421eea691446d22c`
- The SHA-256 of the copy, with 64 bytes of `03` as what X-Wing's encapsulation draws: `69495bcd1f35b7589cc1e600b4dedb09808a573a52c4f38acf3962919292d3df`

## What it rests on

- A client takes the network's answers from the node it is connected to, and the app the code of its screens too: which MLS key
  is an account's is that node's word. A person who wants to trust no computer but their own connects to a node of their
  own, as for encrypted conversations.
- A signing key of an account can start its device group anew, as for encrypted conversations. What was sealed before does
  not open for it, and what is sealed after does. Taking the key off the account ends that.

## Which value to change

`Standing` works this out as it is asked, so no announcement that was missed can hide it. secrets keeps, for each copy, when this
value was first sealed for that reader and the generation of the device group its key was made in, and asks identity
whether a key that could open that generation has left since (`LastLeft`). It errs to the safe side: identity's guide says when
a key that could not open a copy is answered as if it could. A copy whose reader lost a device is sealed anew under that
account's next key by one that stayed. That ends what the lost device can fetch, not what it fetched before.

## Rows

- `s/` (owner, name) → `SecretRow { kind, label, access, created }`, an owned row of kind `secrets.secret`, claimed by the owner at
  `Create`. A policy in `access` is an earlier version's and lets nobody read.
- `r/` (owner, name, account) and `reads/` (account, owner, name): each account a secret's owner let read it, kept both ways so
  `OfferedTo`, and `Offered` and `Shared`, page in key order.
- `key/` account → `KeyRow { key, generation }`: what the account's copies are sealed to, and the generation of its device group its
  MLS key was made in. It counts only while identity says that this MLS key is the live one.
- `value/` (owner, name) → `CurrentValue { number, put, was_in_vault }`. `m` numbers the values, one count for all secrets.
- `copy/` (owner, name, reader) → `CopyRow { value, sealed, since }`. `sealed` names the blob and the MLS key it opens under, and is null
  once the reader was taken off. `since` is the generation and the height this value was first sealed for the reader at, and
  stays as the copy is sealed anew. A copy counts only while its `value` is the one `value/` names. Its blob is held on the row's
  own line, with the value's number and the MLS key after the row's key.
- `behind/` (owner, name): a newer value was put, or the secret was removed, and copies or readers of it are left. The op takes the
  first page of 50 along and secrets books `Follow` for each next one, so no op grows with readers.
- `program-name/`: the name `KeptAs` answers.

An upgrade clears the tables of asks (`a/`, `k/`, `e/`, `open/`, `open-noted`, `c/`, `n`, `u/`), those of a vault (`h/`, `b/`, `v/`, `l/`,
`p/`, `q/`, `w/`, `x/`: What a vault left, below), and `o/` and `t/`, the offers of an earlier version that let nobody read. A retired
tag, op 6 (`SetInject`) and queries 4 (`Inject`) and 12 (`Judge`), does not decode. An op or query that an older client may still send
is refused in the words that say what does it now.

## Who is told

`src/noticed.rs` is the one place secrets reports to the notifications role, and words what it reported (`Notifier::words`). No notice
holds a value.

- An account that is let read a secret (object `reader`, reason `let in`), until it no longer is.
- An owner whose value should be changed, since a key that could open it left an account (object `value`, reason `a key left`), once.
  A new value or a removal ends it. An earlier version told of a value that a computer had, under the same object (`in a vault`, `was in
  a vault`): what still stands of those suggests a new value too, until a key leaves.
- An owner whose reader came to keep a key and has no copy (object `copy`, reason `waits`), until one comes.

secrets hears from identity that a key left an account (`openers-left`, by the subscriptions role) and tells the owners of what that
account reads, a page a block (`TellOwners`). A missed announcement leaves a notice out, and never a wrong `Standing`.

## What a vault left

In earlier versions one computer, the vault, kept every value in a file. The one of 29 December 2026 took each value there over to its
readers' devices and deleted the file. This one has no code on a computer and can do neither. `src/vault.rs` is what it still knows
of vaults:

- **An update to it is refused while a computer still has a value or a file**, and the network stays as it was. It looks at `b/`
  (values in a file), `q/` (values sealed to a computer that had not taken them) and `x/` (files to delete), each by the
  computer it is on. Only a computer where halo still has a slot of secrets counts, running or idle: one without a slot was
  taken out with what it had. The refusal names the computer and says what to do. Where the version of 29 December runs, everyone
  with a secret opens Secrets once with that computer on. Where an older one runs, whoever made a secret keeps its value
  elsewhere, removes the secret, and makes it again after the update. Where the computer is gone for good, halo's `Unplace`
  takes its slot off.
- Once it lands, whoever awaits that a computer takes a value hears that it did not, every row of a vault is cleared, and a slot that
  still stands is given up (halo's `Unplace`). A halo that lets no program do so refuses, and the slot stands idle.
- `was_in_vault` stays with a value that a computer had, until a new one is put. `plain_on` in `Standing` is always null here, and names
  the computer on a network that runs the version before.
- halo says that a computer runs secrets no more, by the `placed` trait and, where an earlier version asked for it, by `Lost`:
  secrets accepts both, and they change nothing.

What an earlier version put on chain stays in old blocks, sealed to that computer's key, so whoever has that key opens it for as long
as those blocks are kept.
