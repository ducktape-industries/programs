# ducktape-sealed

A person's encrypted conversations, folders, mail and secrets from a terminal, on the wallet key that `ducktape` keeps for a
workspace.
It is one more device of the account: `ducktape device join` lets it in, or `ducktape-sealed recover` with the account's
recovery words, and taking its key off the account ends what it reads. The terminal can read and post without an app.
For an agent to answer an encrypted question, one of the person's apps must deliver it first.

`ducktape get FOLDER` puts it beside `ducktape`: core's release builds it from this repository's `main`, in the
`command` profile, and names it for `get`. `ducktape-sealed --help` lists the commands. This file says what is behind
them.

## Where each part is

- What a client owes the network, and every byte of it, is the programs' to say: conversations' guide (A sealed
  room's protocol), files' (A sealed folder, byte by byte), email's (A client of a mailbox), encryption's and secrets'
  (A client of your own in each), mls' (A device of your own) and identity's (Recovery keys).
- The steps themselves are libraries the views use too: `chat-sealed` and `conversations-sealed` for rooms,
  `files-sealed` for folders, `email-sealed` over `encryption-client` for mail, `secrets-sealed` for secrets,
  `devices-sealed` for the account's own devices under rooms and secrets, `mls-client` for the account's encryption key,
  and `mls-view` and `mls-keys` under all of them. Mail from before an address had its key at the role `encryption` is read
  over `conversations-sealed`, and on a network where nobody has that role that is all: an address opens there where
  this computer had its key already. A conversation with an agent, in a direct room or a quickchat, uses `conversations-sealed::talk` over
  `encryption-client` as mail is. Nothing of how a room, a folder, a mail or a secret is sealed is written here. A step
  that only one of the two clients has belongs in those libraries.
- `paper.rs` is the account's recovery words: making them, and coming back by them. It sends what identity's guide
  asks of a client there (Making the words, Coming back by the words), since the keys that sign and consent in it are
  the client's own.
- Here are the four things a client has of its own: what it asks, sends, puts and gets (`net.rs`, over the workspace's node), where
  it keeps its state (`shelf.rs`), how the libraries reach the two (`hand.rs`), and what a person types and
  reads (`cli.rs`, `cli/mail.rs`, `cli/secrets.rs`, `cli/key.rs`, `stop.rs`). `person.rs` is the device on its account;
  `rooms.rs`, `talks.rs`, `folders.rs`, `mail.rs`, `secrets.rs` and `key.rs` are what the commands do. `things.rs` is the
  keys at the role `encryption`, under the name of whichever program keeps the thing: an address in Email, a conversation
  with an agent in Chat or Quickchat.
- This command comes with a release of the node, and a network updates its programs when it wants to. So a question that
  came with a role is asked of whoever fills the role, and a program that can't read it is an identity or a valset from
  before the role, which is asked its own question instead (`names` in `rooms.rs`, `Hand::computers`). An identity from
  before `SharedSecrets` is likewise asked `SharedSecret` for each name (`archives_shared` in devices-sealed). The tests'
  network refuses those questions as such a program does, unless a test sets `is_updated` (`tests.rs`).
- `lent.rs` is for an agent with no signing key of its own, in a shell that the network lent it: it asks and sends by the
  `ducktape` found there. Such an agent opens nothing, so `secret put` with `--for` is all it can do here.

## What it keeps

The keys and MLS state of this device lie beside the wallet key's file, in a folder of the same name that ends in
`.sealed`. Every record is sealed under a key derived from the wallet's seed, so the wallet's password opens it, and
each file's name is a hash that tells neither the room nor the folder. Losing the folder loses this device's keys and
nothing of what the account's other devices read.

The wallet key is a device of its own in each program that seals for devices: in rooms, folders and secrets, and in the
one that keeps the account's encryption key, by which its mail and its conversations with agents open. Each has its own keys, device group and records
here (`Hand::for_secrets` and `Hand::for_key` name theirs apart), so a computer let into the rooms has still to be let into
the secrets, and to be handed the account's key. `Hand::for_mail` is what opened an address's keys before they were at the
role `encryption`, and is only read. No value of a secret is kept here: each command opens it
anew.

New recovery words lie there too, from before their key goes on the account until they were printed whole. A run that was
cut off, or could not print, leaves them, and the next `recovery-words` goes on with the same ones and prints them. Then
they are kept nowhere, and the run after that makes new ones. Words that `recover` reads are never kept.

A wallet key can be used on two networks, and can leave one account and join another. What is kept is apart for each of
them: an account's uploads and device groups are counted from their own start, so what was read of one says nothing of
the next.

One command at a time holds the folder; another waits. A record is written whole, and synced to the disk, before the op it
belongs to is sent, so a command cut off at any moment goes on where it was in the next one.

## Where it differs from the app

- **It ends.** A message that cannot be sealed yet, because the other person has no device that reads one, fails with
  the reason and is kept nowhere. The app keeps it and sends it later. One whose answer was lost on the way is looked for
  by its id, and where that shows nothing the command says that it may have gone, never that it did not.
- **Recovery words are printed last.** Nothing here goes on once the command ended, so it puts them on the account and has
  it answer first, where the app shows them at the press and adds them behind it. Neither asks for them back, and each
  shows them once. They go to stdout alone, so they can go to a printer, and what to do with them to stderr. This
  computer leaves them what opens the account's messages, mail and secrets where it is in each of them already; it takes
  no place in any for that, and says so where the words do not open all of it yet. The account's encryption key it goes
  in for, since nothing is lost by that unless another app has the place of this wallet's key, and with it the words open
  the account's mail.
- **Only some commands are the person's press.** `post`, `encrypt` and `recover` let this computer into the account's rooms
  by themselves, and `secret put`, `secret start-again` and `recover` into its secrets. `read` does not, nor do the other
  `secret` commands: started so, a computer's first look would begin a new generation of the
  account's device group, and what was said before would open only once each older device came by. They say instead what to
  run on another device, which then lets this one in with everything that came before. For the account's encryption key,
  and so for its mail, it is `key start-again`: `key list` and the `mail` commands start one only where no device is left
  that has one. On a network where nobody has the role `encryption`, `mail answer`, `mail write`, `mail again` and `mail
  keys` are a press for the mail.
- **It takes no other client's place.** One wallet key has one place in a room's group. Where another client has it, the
  command stops and says how this computer gets a key of its own; `--again` takes the place, for a computer whose data
  was erased. So it is with the account's encryption key, though the app itself takes that place where it is installed
  anew. An account's own folder opens on both once each holds its key, which any other device of the account
  hands over. Where only the other client on this wallet key was given it, the command asks that client for it and stops,
  and `start-again` asks for `--again` before it starts another folder.
- **It sends nothing in the clear.** `post` to a conversation that is not encrypted is refused, and so is `put` under a
  folder that is not. A change in a group's folder is public in its message, so one without `--message` says only that it
  is a sealed change, and one in the account's own folder takes no message.
- **The app delivers a question to an agent.** `post` and `ask` end once the network has the encrypted message. Keep the app
  open on one of your devices until it has delivered the question to the answering computer. That computer can finish
  the answer with the app closed. `read` shows it, or why the agent stopped if this device can open the reason. Use
  `ask-again` to ask again. `notes` says when a key is missing rather than claiming that the agent kept no notes.
- **A quickchat is opened as it is asked in** (`ask`). The app has one opened, and its key made, while its person still
  writes. `rooms` lists the quickchats in which something is encrypted, by the names this computer opens, and leaves out
  those from before, which everybody reads.
- **It looks after an address's key only as it runs.** An address takes no mail from the moment somebody who held its key
  left until a reader's device makes the next one. The app does so whenever it runs. Here every `mail` command that opens
  an address makes the keys that are owed first, for every address, and so does `mail keys`, which brings the older keys of
  an address over as well. A command that needs a key another device has to make ends and says so, where the app waits.
  `mail addresses` only asks, and says which address waits.
- **An answer names the mail it answers**, by the number `mail read` shows, since a thread takes in others between the
  reading and the answer. The app shows whom an answer goes to beside its box instead.
- **A letter is sent once.** One whose answer was lost on the way is looked for by its id, and where that shows nothing
  the command says that it may have gone. `mail again` sends one on its way once more that did not go, or that nobody can
  tell of, and refuses one that is still going. Nothing else sends anything twice.
- **What a stranger wrote is printed as text.** No control character of a mail reaches the terminal, a picture it would
  have fetched is counted and left out, and `mail file` never names a file here after what its sender called it.
- **It names no type for a file it sends** (`post --file`), and whoever shows the file tells it by its name.
  `read` lists a message's files under its words by number, and `fetch` writes one here or prints it. The files are
  put once the conversation is known to take the message, so one that cannot go leaves nothing on the network.
- **An agent's command shows no value.** An agent with a signing key opens what it may read, but everyone reads what its
  commands print. So `secret get` in its account names a file to write to or prints nothing, and `secret run` hands the
  value to one command.
- **`secret run` hands over the values named and nothing else.** The wallet's password is taken out of what the command
  inherits. A variable can be read by this computer user's other processes, and `--stdin` can't. What the command does with
  a value, printing it included, is not watched.
- It edits no message, which no client does in a sealed room.

What it puts on the network, a message's files, a folder's, a sealed letter or a secret's copies, is this account's own to
keep until the op that names it lands. The command then ends that custody itself (blobs' `Taken`), as the app does, so
the bytes go with the message, the file, the letter or the secret they are of. Where a secret's op is refused, its copies are
taken off the network again, since one of them may be sealed to a reader who was just taken off.

`encrypt-folder` makes the folder where nothing stands and guards it where it keeps no guard of its own. These and the seal are
one act, so a refused one leaves the folder and who writes there as they were. `start-again` on a group's folder starts a new
one in its place. Either folder is on its maker's default policy, so its maker alone writes there until they let others in
(ownership's `AmendItem`); a folder that kept a guard before keeps its policy.

## Tests

`src/tests` runs people at computers with no app, over the real identity, conversations, chat, files, email, encryption, mls,
secrets and ownership on one chain, where the test is the mail server outside. Every command opens its folder anew, as the
program does.
