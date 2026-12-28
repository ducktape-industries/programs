# email

Email read and written inside the network. An address such as `support@example.org` is a mailbox: the
people an owner of the network named read what comes to it and answer from it together, in the app's
Email (`crates/app/email-view`). Every mail is sealed to the devices of those readers before it reaches
the network, with no setting to turn that off, and so is every letter they write.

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
5. `Open` with the address and its readers, each a person. One of them opens Email in their app, which
   makes the mailbox's key; until then mail waits at its sender.
6. At Cloudflare, turn Email Sending on for the domain. It adds records of its own at `cf-bounce`. Where the
   domain has no DMARC record it adds one of `p=reject` too, and then mail another service sends as the
   domain is refused everywhere: if one may, put `v=DMARC1; p=none;` at `_dmarc` first. Turn the domain's
   email preview off, or it keeps what is sent for some days. Then, under Email Routing, point a rule for the
   address at the Worker.
7. Write to the address from outside, answer it from Email, and see that the answer arrives as part of the
   same conversation.

A key changes with `Connect` again: letters that wait then come back as not sent, since they were sealed
to the old keys, and `Send again` in the app seals them to the new ones.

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
- What a mail says is a stranger's words. The app shows them as text, fetches nothing a mail names, and says
  where the domain of the address it shows as the sender's does not vouch for the mail. A link's address
  is written out after its words, and an `https` one opens where it is pressed. The marks that turn the direction
  of writing are left out, so what opens is what is read.
- The node with the door opens no mail. One that was changed to cheat could still give the carrier a key of
  its own, and open what comes from then on, or hand it as this mailbox's a letter nobody here wrote. So
  place the door on a computer you trust with the domain's name.

## A mailbox's key

A mailbox has an X-Wing key pair. `SetKey` puts the public half on the mailbox's row, and the secret half
travels in a message of the mailbox's own conversation (`mailbox/<n>` in conversations), sealed to its
readers like any sealed room's, with every earlier one beside it (`contract/src/sealed.rs`, `Keyring`). So
each device a reader has, one added years later too, opens every mail through what conversations keeps for
sealed rooms, and email has no group of its own.

- The app of a reader makes the key, posts the message, and once a block carries it sends `SetKey` naming
  it. `SetKey` is refused unless that message stands there, from the same account, at the group's current
  epoch, with no departure the group has yet to commit: so mail is never taken under a key nobody holds.
- `Taking` says whether a mailbox takes mail. Once an account or a device that was given the key has gone,
  it is `NewKeyOwed`: mail is refused until another key stands, and its sender's server keeps it and tries
  again, for days as a rule.
- Where devices or readers were only added, the same key is posted again for them and named again, and mail
  is taken all the while.
- A secret that was posted and never named is no key of the mailbox. Somebody who left between the two may hold
  it, so the next key is always drawn anew.

A view signs nothing while it is closed, so a new key waits for a reader to open Email.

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

A letter answers whoever wrote the mail, or whoever its `Reply-To` names. The app shows who else a mail went to,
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

## Seal a mail

Scheme `ducktape-email/1` (`contract/src/sealed.rs` holds the shapes, `crates/lib/mail` the code). Every value
is borsh.

- A mail has an id of 32 bytes and a random content key of 32.
- `Bound { scheme, network, program, address, mail, what }` is what each seal is bound to: `network` the
  network's name (`pond` of `duck://pond-1a2b3c4d`), `address` in lower case, `mail` the id, and `what` the piece.
- The content key is wrapped to the mailbox's key with HPKE base mode over X-Wing, HKDF-SHA256 and
  ChaCha20-Poly1305, its `info` the bytes of `Bound` with `ToMailbox { key }` (`crates/lib/seal/src/hybrid.rs`). A
  letter's is wrapped to the carrier's key too, with `ToCarrier`.
- Everything else is XChaCha20-Poly1305 under the content key, its associated data the bytes of `Bound`, its nonce
  the bytes of `what` followed by zeros: `Envelope` for what a list shows, at most `ENVELOPE` bytes sealed;
  `Body { part }` for each `PART` bytes of the body, each sealed part one blob of kind `mail`; `Why { attempt }`
  for why a letter was refused.
- The body of a mail that came is the mail byte for byte as it arrived. The body of a letter is a `Letter`.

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
