# ducktape-sealed

A person's encrypted rooms and folders from a terminal, on the wallet key that `ducktape` keeps for a workspace.
It is one more device of the account: `ducktape device join` lets it in, and taking its key off the account ends
what it reads. It needs no app and looks for none.

`ducktape get FOLDER` puts it beside `ducktape`: core's release builds it from this repository's `main`, in the
`command` profile, and names it for `get`. `ducktape-sealed --help` lists the commands. This file says what is behind
them.

## Where each part is

- What a client owes the network, and every byte of it, is the programs' to say: conversations' guide (A sealed
  room's protocol), files' (A sealed folder, byte by byte) and identity's (Recovery keys).
- The steps themselves are libraries the views use too: `chat-sealed` and `conversations-sealed` for rooms,
  `files-sealed` for folders, `mls-view` and `mls-keys` under both. Nothing of the protocol is written here. A
  step that only one of the two clients has belongs in those libraries.
- Here are the four things a client has of its own: what it asks, sends, puts and gets (`net.rs`, over the workspace's node), where
  it keeps its state (`shelf.rs`), how the libraries reach the two (`hand.rs`), and what a person types and
  reads (`cli.rs`, `stop.rs`). `person.rs` is the device on its account; `rooms.rs` and `folders.rs` are what the
  commands do.

## What it keeps

The keys and MLS state of this device lie beside the wallet key's file, in a folder of the same name that ends in
`.sealed`. Every record is sealed under a key derived from the wallet's seed, so the wallet's password opens it, and
each file's name is a hash that tells neither the room nor the folder. Losing the folder loses this device's keys and
nothing of what the account's other devices read.

A wallet key can be used on two networks, and can leave one account and join another. What is kept is apart for each of
them: an account's uploads and device groups are counted from their own start, so what was read of one says nothing of
the next.

One command at a time holds the folder; another waits. A record is written whole, and synced to the disk, before the op it
belongs to is sent, so a command cut off at any moment goes on where it was in the next one.

## Where it differs from the app

- **It ends.** A message that cannot be sealed yet, because the other person has no device that reads one, fails with
  the reason and is kept nowhere. The app keeps it and sends it later. One whose answer was lost on the way is looked for
  by its id, and where that shows nothing the command says that it may have gone, never that it did not.
- **Only some commands are the person's press.** `post`, `encrypt` and `recover` let this computer into the account's rooms
  by themselves. `read` does not: started so, a computer's first look would begin a new generation of the account's
  device group, and what was said before would open only once each older device came by. It says instead what to run
  on another device, which then lets this one in with everything that came before.
- **It takes no other client's place.** One wallet key has one place in a room's group. Where another client has it, the
  command stops and says how this computer gets a key of its own; `--again` takes the place, for a computer whose data
  was erased. An account's own folder opens on both once each holds its key, which any other device of the account
  hands over. Where only the other client on this wallet key was given it, the command stops the same way, and
  `start-again` asks for `--again` before it starts another folder.
- **It sends nothing in the clear.** `post` to a conversation that is not encrypted is refused, and so is `put` under a
  folder that is not. A change in a group's folder is public in its message, so one without `--message` says only that it
  is a sealed change, and one in the account's own folder takes no message.
- **It names no type for a file it sends** (`post --file`), and whoever shows the file tells it by its name.
  `read` lists a message's files under its words by number, and `fetch` writes one here or prints it. The files are
  put once the conversation is known to take the message, so one that cannot go leaves nothing on the network.
- It edits no message, which no client does in a sealed room.

What it puts on the network, a message's files or a folder's, is this account's own to keep until the op that
names it lands. The command then ends that custody itself (blobs' `Taken`), as the app does, so the bytes go
with the message or the file they are of.

`encrypt-folder` makes the folder where nothing stands and guards it where it keeps no guard of its own. These and the seal are
one act, so a refused one leaves the folder and who writes there as they were. `start-again` on a group's folder starts a new
one in its place. Either folder is on its maker's default policy, so its maker alone writes there until they let others in
(ownership's `AmendItem`); a folder that kept a guard before keeps its policy.

## Tests

`src/tests` runs people at computers with no app, over the real identity, conversations, chat, files and ownership on one
chain. Every command opens its folder anew, as the program does.
