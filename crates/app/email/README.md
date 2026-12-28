# email

Email read and written inside the network. An address such as `support@example.org` is a mailbox: the
people an owner of the network named read what comes to it and answer from it together. Every mail is
sealed to the devices of those readers before it reaches the network, with no setting to turn that off,
and so is every letter they write.

The app's Email (`crates/app/email-view`) and the command `ducktape-sealed mail`
(`crates/sdk/ducktape-sealed`) are two clients of it, and neither has a way in that the other lacks.
`## A client of a mailbox` is all that a third one needs.

A mail server outside, the domain's carrier, brings mail in and takes letters out. email names none:
whatever speaks what `## Build a carrier` says is one, and the one kept here, `cloudflare/`, is a
Worker for a domain whose mail Cloudflare takes.

## Connect a domain

What an agent or a person does once for a domain at Cloudflare. Receiving is free there. On its free plan a
letter goes only to an address its account has verified. Sending to anyone else needs its Workers Paid plan,
which costs money, so ask whoever pays before you turn it on. The free plan also promises a Worker 10 ms of
CPU a call, where a small mail takes 25 to 90, so it may end one, and that mail waits at its sender. Put the
Worker up again once the plan has changed: it keeps the limit it was put up with.

1. The network. Run email, and place it on a node whose halo a public HTTPS address reaches: halo's
   `PlaceOn` by the node's owner, or the network's vote. Anyone on the internet may ask this door, so take
   a node that is not the only validator. The lane's address is that of the node followed by
   `/v1/lane/ducktape-industries/email/mail/http`.
2. The Worker. In `cloudflare/`, write that address, the network's name (`pond` where its links begin with
   `duck://pond-1a2b3c4d`) and the program's id into `wrangler.toml`, then build and put it up:

   ```
   cargo build --release --locked --target wasm32-unknown-unknown -p email-cloudflare
   cp ../../../../target/wasm32-unknown-unknown/release/email_cloudflare.wasm carrier.wasm
   npx wrangler deploy
   openssl rand -hex 32 | npx wrangler secret put SEED
   ```

   `SEED` is the one secret: every key of the carrier is made from it, and whoever holds it opens each
   letter on its way out and speaks as the carrier. Keep no copy. One that is lost is replaced by
   another, and step 4 again. The Worker's own address now answers its two public keys, `signs` and
   `opens`.
3. The way to it. The account that is to own the name sends egress `Register`, `Endpoint` with the
   Worker's address as `base`, and `Servers` (egress's guide, § Give an outside system a name).
4. `Connect` with the domain, that service, and the two keys as the Worker's own address showed them.
5. `Open` with the address and its readers, each a person. A device of one of them makes the mailbox's
   key: the app does as they open Email in it, and `ducktape-sealed mail keys` does at a terminal. Until
   then mail waits at its sender.
6. At Cloudflare, turn Email Sending on for the domain. It adds records of its own at `cf-bounce`. Where the
   domain has no DMARC record it adds one of `p=reject` too, and then mail another service sends as the
   domain is refused everywhere: if one may, put `v=DMARC1; p=none;` at `_dmarc` first. Turn the domain's
   email preview off, or it keeps what is sent for some days. Then, under Email Routing, point a rule for the
   address at the Worker.
7. Write to the address from outside, answer it from Email, and see that the answer arrives as part of the
   same conversation.

A key changes with `Connect` again: letters that wait then come back as not sent, since they were sealed
to the old keys. A reader sends each on its way again, sealed to the new ones: `Send again` in the app,
`ducktape-sealed mail again` at a terminal.

## Who sees what

- The carrier and whatever mail system it stands in see every mail as it passes, both ways, as any mail
  server does. The Worker keeps nothing.
- A mail is opened by the devices of the mailbox's readers alone: no node, no agent and no owner of the
  network who is not a reader opens one. An agent helps with a mail only as far as a reader copies it
  into a conversation.
- Everyone on the network sees which addresses there are, who reads each, when a mail came or a letter
  went and how large it was, who wrote a letter, how far it got, and who archived, deleted or saw what.
- A reader who joins opens everything that came before. One who leaves keeps what their devices opened
  and opens nothing that comes after.
- What a mail says is a stranger's words. A client shows them as text, fetches nothing a mail names, and says
  where the domain of the address it shows as the sender's does not vouch for the mail. A link's address
  is written out after its words, and in the app an `https` one opens where it is pressed. The marks that turn
  the direction of writing are left out, so what opens is what is read.
- The node with the door opens no mail. One that was changed to cheat could still give the carrier a key of
  its own, and open what comes from then on, or hand it as this mailbox's a letter nobody here wrote. So
  place the door on a computer you trust with the domain's name.

## A mailbox's key

A mailbox has an X-Wing key pair. `SetKey` puts the public half on the mailbox's row, and the secret half
travels in a message of the mailbox's own conversation (`mailbox/<n>` in conversations), sealed to its
readers like any sealed room's, with every earlier one beside it (`contract/src/sealed.rs`, `Keyring`). So
each device a reader has, one added years later too, opens every mail through what conversations keeps for
sealed rooms, and email has no group of its own.

- A device of a reader makes the key, posts the message, and once a block carries it sends `SetKey` naming
  it. `SetKey` is refused unless that message stands there, from the same account, at the group's current
  epoch, with no departure the group has yet to commit: so mail is never taken under a key nobody holds.
- `Taking` says whether a mailbox takes mail. Once an account or a device that was given the key has gone,
  it is `NewKeyOwed`: mail is refused until another key stands, and its sender's server keeps it and tries
  again, for days as a rule.
- Where devices or readers were only added, the same key is posted again for them and named again, and mail
  is taken all the while.
- A secret that was posted and never named is no key of the mailbox. Somebody who left between the two may hold
  it, so the next key is always drawn anew.

Nothing but a device of a reader can make a key, so the next one waits until one of them looks: the app
does while Email is open in it, and every `ducktape-sealed mail` command that opens an address does first.
What such a device looks for is under `### What a mailbox is owed`.

## A mail that comes

1. The carrier asks the door which key the address has (`GET /mailbox/<address>`), seals the mail to it,
   signs a statement that it came, and posts both (`POST /said`).
2. The door asks email whether that statement would write anything (`Wanted`), puts the sealed body on the
   network and lands `Said`.
3. email checks the signature against the domain's carrier and keeps the mail once under its id, in its
   thread, and each reader who has not seen the thread is told, by the address alone.

Whatever goes wrong before the last step is a temporary error to the server that sends the mail, so the mail
is sent again later. An address nobody opened is refused for good.

A mail belongs to the thread its headers name. Every letter of a thread carries an identifier in its
`References` that only the carrier can make, and an answer brings it back; a mail with none of ours is placed
by tags of the Message-IDs it refers to, which the carrier keys, so none can be read or guessed off the
chain. Anything else begins a thread.

A letter answers whoever wrote the mail, or whoever its `Reply-To` names. A client shows who else a mail went to,
and leaves them out of the answer until its reader says that they get it too.

`Delete` takes a thread out at once, and `SetReaders` whoever leaves. The mails of a long thread, and the notices
that stood for somebody who left an address with much unread mail, are cleared a page a run by `CarryOn`, which the
program books in the network's line of work nobody waits for.

## A letter that goes

`Send` keeps the letter, answers its number at once and books `Wake`, the program's own run a block later,
which tells the carrier through egress that the letter waits (`POST /letter/<mail>/<attempt>`). The carrier
says `Took` at the door, is handed the letter, sends it, and says `Went` with what became of it. Only then
does it answer the first request.

| Standing | What is known |
|---|---|
| `Waiting` | no carrier has taken it |
| `Taken` | the carrier has it |
| `Sent` | the mail system accepted it |
| `Refused` | the mail system refused it, and why, sealed |
| `NotTaken` | it has not gone out: the carrier was not reached, or holds other keys |
| `Unknown` | the carrier took it and was lost before it said |

`Took` is accepted once an attempt, so no letter goes out twice however often the carrier is told of it.
What a request to the carrier answered counts for nothing but that it is over: a letter still `Waiting` then
is `NotTaken`, and one still `Taken` is `Unknown` until its carrier says. Nothing sends a letter again by
itself, since no mail system says whether it sent one already: a reader does, with `SendAgain`, which begins
the next attempt. A new code of the program cuts off the requests that were open, so it tells the carrier
again of each letter that waits and marks each taken one `Unknown`.

## A client of a mailbox

What a reader's device does to read an address and answer from it, with frames and queries alone. The two clients
here do it over one library, `crates/sdk/email-sealed`. One written without it keeps these steps and the forms
under `## Seal a mail`.

A client signs with a signing key of the reader's account. A mailbox's conversation is a sealed room, so the key is
also one of the account's devices there, and what conversations' guide says of a room holds (A sealed room's
protocol: What a client does, Every form), with these of the mailbox's own:

- The resource is the program `ducktape-industries/email`, the kind `mailbox` and the mailbox's number as its id, so
  the place of the first is `ducktape-industries/email mailbox 1`. Devices publish their entry and KeyPackages for
  `ducktape-industries/email`.
- Who reads it is the mailbox's `readers`.
- Each post carries one `Keyring` and nothing else: `u64 mailbox`, then a list of `u32 number, 32 bytes secret` in
  ascending order. It is one paragraph whose text is those bytes in hex. Any message id that no other post has will
  do. The clients here write `key-` and 16 random bytes in hex.

### The keys a device has

`Mailboxes` answers the addresses an account reads, each with its `key` and its `taking`. For one of them, ask
conversations for every post (`MlsSealed`), open each, and pass over one that does not open or is no `Keyring` of this
mailbox. Of all the secrets in the others, keep

- each of a number below `key.n`, and
- of the number `key.n` the one whose public half is `key.public`.

There may be two secrets of one earlier number, since two devices may have posted at once: try both. What is left
was posted and not named. Once the group has moved on from that post's epoch it is never named or handed on, since
somebody who left may hold it.

### What a mailbox is owed

A mailbox takes mail only while its key stands. So a client looks for what is owed before it reads or writes there,
does the first of these that holds, and looks again until none does:

1. `Group` answers none: seal the conversation (`SealGroup`).
2. The device can't read the group, and nobody is left who could let it in: start the group again (`RestartGroup`).
   So it is where no leaf's key stands any more, and where the leaf of the device's own account stands and that
   account has no other device here, since no reader adds an account that has its leaf.
3. The group is `Behind`, or a leaf is missing or stands for someone who is gone: `Commit`.
4. `taking` is `Mail`, the device has the secret of `key`, and another device still lacks something: a leaf's `added`
   is `key.epoch` or above (the commit that brings a leaf in is made at that epoch, and its device reads from the next
   one on), the group's generation is not `key.generation`, or the post `key.post` lacks a number this device has. Post
   all the secrets it has, and send `SetKey` with the same `public` and the new post.
5. `taking` is `NotYet` or `NewKeyOwed`: draw 32 random bytes, post them beside all the secrets it has as the number
   `key.n + 1`, or 1 for the first, and send `SetKey` with their public half and that post.

`SetKey` names a post by its seq, which only a block fixes, and is refused once the group has moved on from the epoch
the post was sealed at. Where this account has already posted what 4 or 5 asks for at the group's current generation and
epoch, name that post and make no other: so a client that was cut off between the two goes on where it was.

Every device of every reader goes by this one list, so the first to come does it for all of them. One that was as
quick is refused, looks again and finds nothing owed. A device that is not in its account's device group yet does none
of it. One that is not in the mailbox's group yet does none from 3 on: it waits for a device that is, and until 4 is done
for it, mail sealed to a key it lacks stays shut.

### Read

1. `Threads` lists an inbox or an archive, each thread with its newest mail, and `Mails` answers a thread's, oldest first.
2. Unwrap a mail's content key from `sealed.content` with the secret of number `sealed.key`. It opens
   `sealed.envelope`, which is all that a list shows, so a list fetches no body.
3. For the body, read each blob of `sealed.body` from a node, open them in that order and join them. In a mail whose
   `way` is `In` that is the mail as it arrived, and in one that went `Out` a `Letter`. The same key opens why a
   letter was `Refused`.
4. Once the newest mail that came was shown, send `Seen` with its number (`newest_in`), so the notice goes. Do not where it
   did not open.

### Write

1. Write the `Letter`, `from` the mailbox's address, or no carrier sends it. An answer goes `to` whom the mail's
   `Reply-To` names, else to whoever wrote it. Its `answers` is the mail's Message-ID, and its `refers` the ones that mail
   refers to with that Message-ID after them. In a thread where no mail came yet it goes to whom the newest letter went,
   and its `answers` is none. The mail it answers is the one its writer read: another that came to the thread meanwhile
   changes nobody it goes to.
2. Seal it to the mailbox's `key` as it stands, and its content key to `opens` of the address's domain too (`Carriers`).
3. Put each part of the body on the network as a blob of kind `mail` (the blobs program's `Put`), then send `Send` with
   the thread it belongs to, or none for a new one. It answers the letter's number.
4. Where no answer came, the letter may have been kept: look for its `sealed.id` among the newest mails before you tell
   anyone that it did not go. The same `Send` again is safe too, since a letter is kept once under its id.
5. A letter that is `Refused`, `NotTaken` or `Unknown` goes once more only where its reader asks: `SendAgain`, with the
   content key wrapped to `opens` as it is now. One that is `Waiting` or `Taken` is still going, and would arrive twice.

## Seal a mail

Scheme `ducktape-email/1` (`contract/src/sealed.rs` holds the shapes, `crates/lib/mail` the code). What a carrier seals
and what a client seals have these same forms.

Every value is borsh: integers are little-endian, `text` and `bytes` are a u32 length and then the bytes, a list is a u32
count and then its items, and an `option` is the byte 0, or 1 and then the value. `net` is the network's name, the part of
its chain id before the salt: `pond` of `pond-1a2b3c4d`.

- A mail has an `id` of 32 bytes and a content key of 32 random ones. A letter's id is random too.
- *What* a seal holds is one of these:

  | What | Its bytes |
  |---|---|
  | `ToMailbox { key }`, the content key wrapped to the mailbox | the byte 0, `u32 key` |
  | `ToCarrier`, the content key wrapped to the carrier | the byte 1 |
  | `Envelope` | the byte 2 |
  | `Body { part }`, a part of the body, counted from 0 | the byte 3, `u32 part` |
  | `Why { attempt }`, why a letter was refused | the byte 4, `u32 attempt` |

- *Bound* is what each seal is bound to: `text "ducktape-email/1", bytes net, text "ducktape-industries/email", text
  address, 32 bytes id`, and the bytes of *what*. The address is in lower case.
- *Wrapped to a key* is HPKE (RFC 9180) in base mode over X-Wing (X25519 and ML-KEM-768 together, IETF's
  draft-connolly-cfrg-xwing-kem), HKDF-SHA256 and ChaCha20-Poly1305: KEM 0x647a, KDF 0x0001, AEAD 0x0003. Its `info` is the
  *bound*, and it has no associated data. What comes out is X-Wing's ciphertext of 1,120 bytes, then the 48 of the content
  key sealed. A secret half is X-Wing's 32-byte seed, and a public half 1,216 bytes (`crates/lib/seal/src/hybrid.rs`).
- *Sealed under the content key* is XChaCha20-Poly1305, its associated data the *bound* and its nonce the bytes of
  *what* and then zeros up to 24. The nonce is not written, since a content key seals each piece once.
- `sealed.envelope` is an `Envelope` so sealed, at most 16,384 bytes: `person from`, the byte 0 where the domain of
  `from` vouches for it, 1 where nothing does and 2 for a letter written here, `list of person to`, `text subject`,
  `text first_words`, at most 200 characters, and `u32 files`, how many come with it. A `person` is `text name, text
  address`. Each text in it is cut to 1,024 bytes, and people are left off the end of `to` until it fits.
- The body is cut in parts of 1,048,560 bytes, each sealed into a blob of kind `mail`. Whole it is at most 26,214,400 bytes.
  The body of a mail that came is the mail byte for byte as it arrived.
- The body of a letter is a `Letter`: `person from, list of person to, list of person cc, text subject, text text, option
  text answers, list of text refers`, then a list of files, each `text name, text content_type, bytes`. Message-IDs stand
  without their angle brackets.

### A worked example

A client can check itself against these bytes, all in hex. On the network `pond`, mailbox 1 is `support@example.org`. The
secret half of its key 1 is 32 bytes of `02`.

- Its conversation's group id: `04000000706f6e64230000006475636b746170652d696e64757374726965732f656d61696c206d61696c626f782031`
- The text of the post that carries the key: `010000000000000001000000010000000202020202020202020202020202020202020202020202020202020202020202`
- The SHA-256 of the key's public half: `01eba7f63ebe3bde984385c499280859aac9a8c403804fe47ebbf31982d74353`

A letter from there to Mina Park at `mina@example.com` says "It is in your account." under the subject "Re: Invoice", and
answers the mail `a1@example.com`. Its id is 32 bytes of `01` and its content key 32 bytes of `03`.

- The *bound* of its content key as it is wrapped to the mailbox: `100000006475636b746170652d656d61696c2f3104000000706f6e64190000006475636b746170652d696e64757374726965732f656d61696c13000000737570706f7274406578616d706c652e6f726701010101010101010101010101010101010101010101010101010101010101010001000000`
- The SHA-256 of the wrapped key, with 64 bytes of `04` as what X-Wing's encapsulation draws:
  `ec0b505ef8268a34dcc43a949d2f8e71d3cc9b585ebddb891dcdf5bec832576c`
- `sealed.envelope`: `416649ec8eab425db0ce5e95d137921b50fa2f3b89198c597117463bab4f40bb6e7af000004c23ae06f469af1fa96f413ecba78b03fa0afc0511edf601dcde6c6405431d1763f90c977fbbdd3184b8edaf53cf092c37ac356a206373f7e8a0299a618852be7444c4133ec37b29ba3638f707b2b3afd7dc0faf7f62f868ce`
- The one part of its body: `20279cf4b1233b5c050b1ea667f71811dc1cf08205f6b090f94e1e681879d197e46c282a898610fd8c5d143ae075462d7e5ceb307a32cbf92c2ea2fb64960b8360c2d61e5d6cf176cacc30c72650cae562e3176eba379b5e61a09a6c6f613b2d1c92cb2f4b33c175701458e5b4f6ac828cc733f4ae176407b685f0cd0ce1cbb609e563b1de5676047fa77eaa54af4726ccd5c25151b5f8ff1941cfe40c5d2951514cf5262be8f4cfb623`

## Build a carrier

A carrier is a program with an Ed25519 key that signs, an X-Wing key that opens letters, a secret for its tags,
and two duties. `cloudflare/src/carrier.rs` does all of it but the mail system's own part.

At the door, under `<node>/v1/lane/ducktape-industries/email/mail/http`:

- `GET /mailbox/<address>` answers a borsh `Option<OpenMailbox>`: null where nobody opened the address, which is
  the one answer that may refuse a mail for good, and an error while the mailbox takes no mail.
- `POST /said` takes a `Signed` and the sealed parts of its mail, if any, in one body as `framed` lays them out.
  It answers a `Took` with `Handed` and the letter's sealed parts, laid out the same. An error says why in
  text: 400 for what no other try mends, 403 for another signer, 404 for a letter deleted since, 409 for a
  mailbox whose key moved on or a letter that waits for no carrier at that attempt, 503 for the rest.

A `Signed` holds the borsh bytes of a `Statement` and the Ed25519 signature over the length of the namespace
`ducktape-email/said/1` as one byte, that namespace, and those bytes. A statement names the network and the
program, so it counts nowhere else.

- `Came`: the id must be the same each time one mail is sent again and another for any other mail, and no one but
  the carrier may foretell it. The one here is a keyed hash of the address, the Message-ID, From, Date and Subject
  the writer wrote, and the body, and leaves out what servers on the way add.
- `Came` names a sender as confirmed only where the domain that was found to have sent the mail is the one of the
  address in `from`, since a mail may name several writers.
- `Took`, when `POST /letter/<mail>/<attempt>` comes to the carrier's own address, from anyone. Send a letter
  only after the door answered it with the letter, and only one that is written as the address it was handed
  over for. From then on the letter is the carrier's to finish, whether or not whoever asked still waits.
- `Went`, before the answer to that request. Say `Refused` or `NotOpened` only where it is sure that nothing
  went out, and say nothing where it is not.

## Who may call each op

| Op | Who may call it | What it checks |
|---|---|---|
| `Connect` | a member of the network's owners group | the domain is one, `signs` and `opens` are keys of their sizes |
| `Open` | a member of the network's owners group | the domain is connected, nobody opened the address, each reader is a person of this network |
| `SetReaders` | a member of the network's owners group | at least one reader, each a person of this network |
| `SetKey` | a reader | the message named holds a sealed post by the same reader, at the group's current epoch, with no departure left to commit; another key only once the one that stands is over |
| `Said` | any account, or a node an account claimed | the signature of the carrier of the mailbox's domain, over a statement to this program here |
| `Send` | a reader | the mailbox takes mail and the letter is sealed to its newest key; the thread is the mailbox's |
| `SendAgain` | a reader | the letter is not `Sent` |
| `Archive`, `Delete`, `Seen` | a reader | |
| `Wake` | the program itself | its own scheduled run |
| `OpenLanes` | any account, or a node an account claimed | halo lists the lane or it is opened |
| `CarryOn` | any account, or a node an account claimed | clears the next page where one is owed |

A reader is a person because conversations seals no conversation an agent reads.

## What it does not do

It drops no spam, keeps no copy outside the network, and puts no end to how much mail a network keeps: a domain
that draws a great deal of mail fills the network's blobs with it. Mail of more than `LARGEST` bytes goes
neither way.
