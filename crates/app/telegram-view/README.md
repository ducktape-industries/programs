# Telegram view

A personal Telegram client running on the device, as a view on the view SDK.
It connects directly to Telegram's production WebSocket servers. It does not send
Telegram session keys, phone numbers, login codes or messages through ducktape's network.

The login page asks for a phone number, then its Telegram or email code, then a
two-step verification password if Telegram requires one. A request to set up a
new sign-in email is explained as unsupported. The chats page shows names and
last-message previews, newest first, with More chats and Refresh chats. Opening
a chat reads its history and shows its newest message; reaching the first loaded
message reads the page before it, which lands above without moving the message
being read. Text can be sent from the message field. Media appears as a short label.
A forum group opens to its topics instead of one history: pinned topics above
the rest, each with its icon, last message, time and unread count. On a desktop
the chat list folds to a rail of chat photos beside the topics. A topic reads
and sends in its own thread (`messages.getReplies`, `top_msg_id`) and marks
itself read with `messages.readDiscussion`. New topic sets a name, a colour and
an optional icon from Telegram's topic icon set, drawn by its emoji. A topic's
menu edits, pins, mutes, closes, reopens or deletes it, as the account's rights
allow, and a closed topic shows a closed bar with Reopen for whoever may change
it. Telegram's six topic colours draw in the kit's five tones: blue in the
neutral tone, rose and red in danger.
Live updates change the history and previews; missing updates are fetched after
a gap or reconnect, including a channel's separate update counter. On connect
the open chat's latest messages are read beside that catch-up, not after it.
Coming back to the view (the app brought to the front) reconnects at once
rather than waiting out a reconnect delay or a socket that died out of sight.
On a phone a chat or a forum's topics slide in over the list and a swipe right
from anywhere, a message or a chat's row included, drags them back, and the
composer is one row: attach, the field, stickers, Send.
A chat's row dragged left opens on Archive and Delete (Leave for a group or
channel, and Delete asks first); archived chats, which Telegram lists with the
rest, sit last under Archived, where the row offers Unarchive. A message dragged
left becomes the reply target of the next text, sticker or upload, shown over
the composer with a cancel. The sticker picker is one list: recent stickers,
then each installed set under its name, as many to a row as the sheet's width
holds; a set is read as its rows come into the list, the tab of the set at the
list's top is lit, and a tab jumps to its set.

`keys` in the OS key store holds every DC's auth key, salt and clock offset.
`account`, `updates` and `peers` in the plain device store hold the home DC,
Telegram user ID, update checkpoints and peer access hashes. Both stores are
scoped by the host to the network and seated ducktape key. Changing either
cancels the connection and reads the new stores. Each load removes the old
plaintext `session` without reading it; an old sign-in starts signed out.
With no key store, sign-in works in memory and the view explains that it will
be forgotten when ducktape closes. An older app must be updated; other key store
refusals show the host's sentence and Connect retries the load. Neither opens
a socket until the key store can be read. Passwords exist only while computing
the SRP proof; snapshots contain no session or message content. Log out calls
`auth.logOut` and removes the secret keys and all four plain store keys.
During reconnection it removes them locally; Connect can also retry immediately.

The app registration is read at compile time from `TELEGRAM_API_ID` and
`TELEGRAM_API_HASH`. Without those environment variables the values remain
0 and empty, so a public build needs no registration and cannot log in a real
account. Set both in the build environment for a deployable client; the values
become part of its WASM, not a private runtime setting. Keep actual values out
of source and shared build logs or caches.

Connections use `/apiws` and Telegram's production RSA key, matching the
[official desktop client's key](https://github.com/telegramdesktop/tdesktop/blob/dev/Telegram/SourceFiles/mtproto/mtproto_dc_options.cpp)
and grammers-mtproto 0.11.0. QR login, sign-up, secret chats, media downloads
and mirroring are outside this build. It connects from an app release
that carries the socket host (app #104).

Its notifier (`notifier.rs`, the crate built with `--features notifier`) runs
while the app is connected, whether or not a Telegram pane is open. It reads
the view's `account`, `peers` and `keys` and never writes them, opens a
session of its own on the home DC's auth key, and keeps its own checkpoint
under `worker/updates`, which it drops when no account is signed in. A new
message someone else sends in a chat that is not muted is one
notice tagged `<chat>`, so a chat's notices stack as one group on a phone
(iOS's thread, Android's group) and fold into one row of the notification
centre. Its link `duck://<network>/telegram/<chat>/<id>` keeps each message its
own notification in that group and opens the chat (`host.route`); a read
update that covers every notice of the chat takes them down together
(`notify.seen` of the tag).
A chat with no mute setting of its own follows its kind's (private chats,
groups, channels), each read with `account.getNotifySettings` and kept fresh
by `updateNotifySettings`. A gap is caught up with `updates.getDifference`, or
a channel's with `updates.getChannelDifference`, and what was read meanwhile
is left out.
It reaches only the hosts the person allowed in the view, and a sign-in kept
only in memory has no notices. The view writes `account` once the key store
answered its write of `keys`, and the notifier reads both again on that change.

Build the deployable module with `make wasm-telegram-view CARGO='cargo --locked'`.
The notifier is part of that one module: it exports `notify_init` and
`notify_tick` beside the view's entries and carries its manifest in the
`ducktape.notify.manifest` section.
It uses the same release profile, path remapping, optimization and ABI gate as
`wasm-views`. The crate stays outside `VIEWS` and genesis; it deploys by SetView.
`view-wasm-check` checks its normal dependency graph and builds the deployable
module through `make wasm-telegram-view`. The same backend flags work with
`make dev V=telegram-view` and `make wasm-why V=telegram-view`.

`host.random` seeds ChaCha20 once per mount/store load. On wasm32 that generator
also supplies getrandom 0.4's custom backend, selected by
`--cfg getrandom_backend="custom"`. The Makefile's Telegram builds pass it
(`TELEGRAM_CFG`), and no other module's build carries it, so a plain cargo build
of this crate for wasm32 sets it in `RUSTFLAGS`. The build removes
Rust's export of the backend symbol before applying the normal view gate.
No JavaScript randomness or runtime is linked. Time comes from chain status and
heads until Telegram sets its offset; after that only protocol ticks advance it.
Clock ticks serve only keep-alive, server flood waits, authentication timeout
and reconnect.

`cargo test --locked -p telegram-view` runs against the SDK fake host. Its
scripted server decrypts the obfuscated transport, performs RSA/DH, decrypts
client envelopes and emits encrypted TL replies and updates. The RSA private
key under `src/tests` is a public test fixture trusted only by test builds.
