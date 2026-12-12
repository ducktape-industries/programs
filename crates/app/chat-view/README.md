# chat-view

The Chat view: channels, direct messages, threads, search and widgets over the
`chat` program, on the desktop (`ui/`) and the phone (`ui/phone/`, the Expo
app's screens). `lib.rs` picks the design once per frame by `window.touch()`;
`render` only takes the viewport into `layout`, settling it when it moved,
and what an event changes lands in `room`, `actions`,
`search`, `compose` and `policies`. What chat derives from its state (drafts
seated, quotes, previews, reads, policies, typing and the rest) is settled by
`Chat::settle` (`settle.rs`) when an event moves one of its inputs (the place,
the rows, the channels, the names, the session, a draft, the viewport, who
holds the room, what the host offers), never
because a frame is drawn. Chat's NOTIFIER (`notifier.rs`) is
exported from the same module.

## Panes and screens
- A room window shows the room alone: the app's global sidebar (`crates/app/sidebar`) holds the
  rows the reader opened. Asked by the host (`host.items`), chat names a route's item as its room
  (`watch.rs`, `item_of`), so a room, its messages and its threads are one sidebar row.
- Rooms: the desktop's home body, the window with no room open (`ui/sidebar.rs`), and the phone's
  rooms page (`ui/phone/rooms.rs`) list the same rooms (`Chat::room_list`) as one tree:
  every channel the reader joined (chat's `Seated`, one read for every room),
  a channel they have not joined while the host holds an unread notice for
  them in it (`host.notice_counts`: a mention, a reply in a thread they are in) or
  while it is open, then their direct rooms. Whether the reader opened, listens to or wrote in a
  room decides nothing there, and no "N more" row
  holds the rest: a folder (`jobs/`, `pr/`, …) is drawn once, with every
  listed room its name files there. Archived rooms leave both lists. While
  `Seated` is refused nothing is hidden. Browse channels (the compass on the
  room list and on the phone's Channels heading; `ui/browse.rs`, `joining.rs`) lists every channel open
  to every poster that is not archived, found by name, with how many joined it
  (`MemberCounts`) and Join or Joined; its name opens it to read before joining.
  An open room the reader reads without having joined shows Join in its header
  and a strip over its composer (`ui/join.rs`), which also draws the muted line
  chat writes where someone joined (`chat::joined_by`); posting there joins too, and
  details offer Leave channel. The create form invites people
  (`CreateChannelInviting`). A send that mentions an account the open room has
  not seated waits on an ask over the composer: Invite and send (`SetMembership`
  for each, then the send) or Send without inviting. Search
  finds any room too: it lists the rooms whose names hold the words above the message hits
  (`Chat::found_rooms`; archived and direct rooms never). In both lists, a `/`
  in a channel's name files it under
  folders (`Chat::lines`): `jobs/j-097` is listed as `j-097` under **jobs**,
  each folder where its first channel would be, a channel named as a folder
  is that folder's row, and a closed folder counts the unread rooms inside.
  Only the first `/` makes a folder (`a/b/c` is `b/c` under **a/**). Each
  level (the top, and inside a folder) lists what the reader's own order
  (kept on this device under `reads/<signer>/order`, never on chain) leaves
  out first, as chat lists it, then what it names, in its order. A row moves only within its level: Alt+↑/↓ on the active row,
  Move up/down in a room's menu, a drag on the desktop, a long press then the
  finger on the phone (the host relays the held finger's moves and lift), or a
  phone row's Move up/down actions for a screen reader; each move writes the
  whole order there, the level as drawn set among the places the order gives
  rooms not listed yet, so a move made before every room landed drops none.
  Rows move once the kept order has been read. In the
  new-channel form, the text before the first `/` typed becomes one chip at
  the field's start (a token whose id starts `wire::CHIP`); Backspace right
  after it makes it text again, and the whole text is the channel's name.
- Find (`find.rs`, `ui/find.rs`), on the view SDK's `view::find`: Cmd+F (Ctrl+F
  off macOS, as the host tells) in an open room opens the SDK's bar over its
  timeline. Each message is a place, newest first, laid again whenever the
  panes' row stamps move. The loaded rows of the room and its open thread
  holding every word, and every match found in this search, are
  marked where the words stand (paragraphs, quotes, list items and notices;
  the current match's card is raised and its marks underlined). It opens on
  the newest match; Enter steps to the next older, Shift+Enter to the next
  newer, Escape closes it. Past the oldest loaded match, Enter reads
  `text_search` for this room a screenful at a time, following its cursor,
  and lands on the hit as a link does (`open_at`). Another room opens
  without it.
- Back (`trail.rs`): a route that opens another place in chat (a followed
  chat link, a notice, another view's link) puts the place it left on the
  trail: its room, the row atop its timeline and its open threads; the same
  route again adds nothing. An open room's header always starts with the
  SDK's Back naming where it goes (`design::back_button`, the phone's
  `Nav::back_to`): the room the trail's last place is in, or "Where you were"
  when that is this room. Once the trail is empty it is the arrow alone, with
  no label (`design::back_arrow`, the phone's `Nav::back`), and Back leaves
  the room for the list, on the desktop as on the phone, in a channel and a
  direct room alike. Another room
  comes back as it stood (`open`); the same room lands on that row again and
  reopens its threads. A room picked from the list, a search hit or the
  inbox, or the room closed, starts the trail over; it lasts the session.
- Another resource's conversation (`place.rs`, `titles.rs`), such as a page
  block's comments. Its chat link (`chat/at/<program>/<kind>/<id>/<parts>/<seq>`,
  `chat::conversation_path`) opens it in chat's own pane under a header with
  Back and the title its program gives the resource (conversations `Label`,
  read when it first opens there and again on each block of that program
  that touches it; "Comments" until it lands or where the
  program names none); Back elsewhere names it by that title. A view that
  frames it in its own context embeds `chat/embed/...` (`chat::embedded_path`,
  pages' comment bubble): no header, as tall as its notes. Copy link on one of
  its notes copies its `chat/at` link. Both forms are conversations' links
  under a form segment, read with `conversations::link::of_chat`.
- Custom emoji (`custom.rs`, `ui/emoji_add.rs`): conversations' `Emojis`, read on
  attach and again for any block that writes them. A `:name:` with a picture
  draws as it at the height of the text around it: in a reaction, in the
  picker, in the mention menu, and in a message's paragraphs, quotes, list
  items, notices and sources, where a line holding one flows its words and
  pictures in a wrapping row (code keeps its text); a name with none stays
  text. The picker's Custom section, under Recent, lists them with Add emoji,
  and a search nothing matches offers Add :name: as custom emoji when it
  spells a name: the picked picture is decoded, turned upright and shrunk to
  fit a 128 px square as a PNG (`image`), named after the search or else its
  file, and Add puts it (`op.put`, kind
  `emoji`) and sends conversations' `AddEmoji`, whose refusal shows under the name.
  The picker's search finds custom names first, and `:` at a word's start in
  the composer offers them in the mention menu, a pick writing `:name:`.
- Room mentions (`compose.rs`): after `@` the mention menu offers `@channel`,
  `@all`, `@here` and `@agents` ahead of the people, each with whom it calls,
  and a pick writes the word, which chat stores as a room mention (chat
  README, Room mentions). A message draws one as a mention pill with no
  account behind it.
- The @ picker (`crates/sdk/mention-view`): who a mention may name, the
  words typed after `@`, the anchored menu with its rows and keys, the
  `<@N>` token a pick inserts and how a mention is drawn. The composer and
  the pages view (page editor and comment box) use it alike.
- The author card (`ui/menu/card.rs`, `ui/phone/card.rs`): pressing a message
  author’s face or name, a person’s or an agent’s, in the room and its thread,
  opens their card, a popover on the desktop and a sheet on the phone. It shows
  the face, name, badge and, for an agent, whom it answers; Send message opens
  the direct room with them as the new-DM picker does, offered to a reader with
  an account for anyone but themselves, and Open profile opens their identity
  profile. Message-body taps stay in the room; long presses keep their message
  actions. The author name keeps its compact text-line height; the avatar
  retains the larger touch target.
- The room: its timeline (`ui/timeline.rs`, `ui/phone/timeline.rs`) and
  composer; a message's menu (desktop `ui/menu.rs` at the pointer, phone
  `ui/phone/actions.rs` as a sheet), the reaction picker and the delete
  confirm. The picker (`ui/menu/picker.rs`, the phone's sheet
  `ui/phone/picker.rs`) is a section rail (a row on the phone), a search
  with the skin tone the reader keeps on this device, and one list of
  Recent, Custom and every emoji Unicode lists up to the version the bundled
  face draws (`emoji.rs`, the `emojis` crate): the list lowers only the lines
  it shows, a rail press scrolls it to the section, the arrows walk its cells
  past the heads, and the desktop names the emoji under the pointer or the
  arrows. A message's blocks draw as chat keeps them, and a run of `| … |`
  lines under a `|---|` row as a table, a `# ` line as a heading (`markup.rs`),
  and every `duck://` link on the reader's chain as itself and, under its
  block, a card that unfolds in place into an embed of the view that opens it
  (`ui/embedded.rs`; the SDK's `embed`, once each per
  block, its id the message key, the block and the link's place there): the
  host runs that view in the embed's box, as wide as the message and as tall as
  what it draws, up to a third of the pane chat is drawn in; a host before embeds draws the links
  as their text. A file a message carries whose name ends `.html`, `.htm` or
  the canvas extension keeps its card with its files link embedded under it
  (the files view draws the page); one whose name ends `.zip` keeps its card,
  and when the zip holds an `index.html` at its root (read from its central
  directory: the end record, then the directory, at the snapshot the message
  names; a zip64 archive reads as no site) that page is embedded under the
  card (`duck://<chain>/files/<path>/index.html`), so a site exported as a
  zip runs as posted. A message from another network (a linked room's foreign
  author) embeds none of these: its link stays a link and its file its card;
  code blocks, tables and headings draw through the SDK's `markdown` crate,
  coloured by a block's language, with no parser linked. A code block whose
  language is `spec` or `json-render` holds a json-render spec (a JSON spec or
  SpecStream JSONL patches) and draws as live UI through the SDK's
  `json-render` crate (`specs.rs`), filling in while the message streams; an
  `op` action it asks for waits on an approval card in the message, and an
  approved op is written by the program's schema and sent as the reader. Its
  button sits at the right with a Reject beside it. Once sent, cancelled or
  rejected, the button that asked for it reads Approved or Cancelled,
  kept per reader on the device (`kept.rs`), so the card asks only once.
- Multiple image attachments in one message form one compact, two-column gallery
  in their original order, at the first image's position. Thumbnails preserve
  full image proportions. Mobile selection opens an ordered native fullscreen
  viewer through `file.preview`, at the selected image, with native zoom/pan and
  message-local navigation. Metadata is published before thumbnail downloads;
  native opening becomes available once each item's metadata or absence is known.
  Desktop retains its app-drawn viewer, Previous/Next and arrow keys. Closing
  keeps the message in place. Single-image previews retain
  their normal opening behavior. Text and other attachments stay in the message;
  loading or unavailable images retain their named gallery tile.
- Consecutive program messages (`bursts.rs`) fold into an expandable group on
  desktop and phone. The group keeps the first message's identity and expands
  the original message rows in order, including their links and actions. A
  different author, thread context, unread boundary, day, deleted or pending
  row breaks a group. Tag-filtered results are not treated as adjacent output.
  A group holding a failed typed notice starts open; any other starts closed,
  and the reader's own toggle is kept.
  A closed group shows only its program, message count and explicit count of
  failed typed notices, including notices accompanied by a body. It does not
  copy message bodies or infer status from legacy text. Expanding restores all
  original content and formatting. The disclosure is local to the open pane and resets
  when its list resets. Enter on a closed desktop group expands it; its
  disclosure also works by pointer, keyboard button activation and touch.
  Message links and Find reveal the original target inside its group. Folding
  changes neither the stored messages nor read acknowledgments.
- Answering (`ui/answering.rs`): human typing follows authorized live tracks,
  deduplicated by author and thread; agents' marks follow harness Working (Agent marks).
  Explicit Busy holds show their starting block and Break for room writers,
  independently of typing. Input from empty to words starts one publication;
  emptying, sending or leaving drops it. Cached words never start publication,
  and no onchain draft or cleanup debt is kept.
- Concurrent thread catch-up and reply paging merge by message sequence: overlapping
  query pages retain one row per reply in sequence order.
- The desktop composer is one box (`field_box`, `composer/binding.rs`), padded SM on every
  side: it carries the only border, and the quote, the field's row and its notices sit inside
  it. The field's row is the editor with the draft's file chips along its bottom, then Attach,
  Cancel when editing, and Send on its right, square like the rest, none with an edge of its
  own. The row aligns its ends and the controls are one field-line tall, so they sit at the
  box's bottom edge as it grows. The box takes dropped files, tracks a focus handle the draft
  keeps (`Draft::box_focus`, seated with the draft by `Chat::seat_drafts`) and wears the
  accent focus ring (`design::focus_within`, wire `focus_within`) while focus is anywhere
  inside it; a host below wire level 60 draws the box without it. The editor is `caret_only`,
  so the host draws no ring of its own around the text, and a press on the box's padding gives
  the keyboard back to the editor. The phone's field and its thread card take the same box,
  chips under the text. In a thread, Share to channel sits on a small row of its
  own under the field's row, so the box keeps the pane's width. The quote and mention menu sit
  above.
- Share to channel: a thread's reply box offers **Share to channel**
  (`design::checkbox`, desktop and phone), off by default and the draft's own
  (`Draft::to_channel`). A send carries it (`Send::to_channel`), so the reply posts as
  conversations' `Post` with `in_timeline` (`PostMls` in a sealed room): one message
  in the thread and the timeline. A send that lands clears it; a refused one keeps it,
  and Restore brings it back with the text. The timeline shows a reply once conversations'
  `InTimelineAt` says it is there (`Room::in_channel`, asked once for each reply the rows
  hold, `Room::read_placement`), with **Replied in a thread** opening its thread.
- Beside the room (desktop) or as a page (phone): the channel's details
  (`ui/side.rs::details`, `ui/phone/details.rs`), a widget, and the thread when the
  reader keeps threads beside the room (Threads).
- Rules: a channel's `rules` meta (`rules.rs`, `ui/rules.rs`), the text or the
  content of the file a files path names, read while the details are open and
  again when a files block moves it. Both details surfaces show, set and clear them through the existing
  channel policy. "Agent instructions" over the composer opens the details.
- Filters: a channel's `filters` meta (`filters.rs`, `ui/filters.rs`), tags
  separated by commas (a leading `#` and repeats dropped). The room draws "All"
  and a chip per tag over its timeline (the SDK's `segmented`), `#tag` under a
  pointer and the bare tag on a phone, whose chips share the row. A chip shows
  only the room's posts carrying its tag, newest at the foot, read through
  conversations' `TagSearch` a screenful a page (the SDK's `Paged`); the first row in
  view reads the page after, and a block that writes the room's messages or
  reactions reads it again. All is the room's live timeline. A room without
  the meta draws no chips. The pick is the session's: another room, or a swap,
  opens on All, and so does a meta that no longer names the picked tag.
- Dialogs: new channel, new direct message (`ui/dialogs.rs`, phone pages).
- Who can edit (`policies.rs`, through `policy-view`'s `item`): a row in the
  channel's details, and "Who can edit" in a message's menu, each opening a
  sheet with its policy's page for anyone, and Change policy… and Transfer…
  for the item's owner.

## Channel description and agent instructions
Channel details show Description separately from Agent instructions on desktop and phone,
even when empty. Readers see both values; whoever the existing channel policy admits may
edit, save or clear them. Both editors accept multiple lines. Description writes the
`description` metadata key; Agent instructions uses the canonical `rules` key and preserves
its inline text or files path. File-backed instructions display their resolved content.
Changes reach harness agents before the next eligible input from that room, not as an
immediate broadcast to idle or off agents. Guidance is delivered, not enforced.

## Citation sources

Answers show numbered references with a separate Sources block of clickable source titles.
The block uses recorded title/URL data; missing references say Source unavailable and are
not clickable. Old stored provider markers receive the same read-time projection without
rewriting history. Copy/search text contains source URLs, while editing retains stable
`[^reference]` identities so unchanged citations keep their sources. Code stays literal.

## Threads

A thread opens below its message unless the reader turns off **Open threads below their
message** in the Chat settings popover (a sheet on the phone); the choice is kept on the device
(`kept.rs`, `threads-below`, on when nothing is kept). Below, the message's Replies control
unfolds and folds its thread in a box under it (`ui/below.rs`); while the thread is open the
control reads Hide thread, on a root with no replies too: its replies (the root is the row
above) and its composer, indented, with no head row, as tall as its replies up to 70% of the
room's pane and scrolled inside that height. Root and box share one grey, the same for every
thread, with a lighter grey under the pointer (`threads_open::shade`); a selected root shows its
actions only under the pointer;
its edge (`design::edge`, holding no pane: the height is its replies', not a box beside the
edge, so each move ticks the view) is dragged, or moved by the arrow keys, between nothing and the whole
pane, and the height it was left at lasts while the app runs (`threads_open.rs`). Several
threads stay open at once: `Room::threads` holds one entry per open root, each with its own
replies, cursor, drawn list and scroll (`Pane::Thread(root)`). Beside the room, the side pane
(`ui/side.rs`) or the phone's thread page shows one thread, and opening another replaces it.
Switching the setting closes the open threads. A message's action strip offers Open thread
wherever its place takes threads, whether or not the message has replies; the Replies control
under it is another way in, not a replacement.

## Message menus and thread width

Desktop message-menu actions use the existing Lucide icon catalog in the current
theme, with the destructive action in the danger tone. Reaction emoji remain
message content, not menu action icons. Labels, order and action routes are unchanged.
The desktop thread can be widened beyond a fixed maximum; its displayed width
still fits the available viewport without overwriting the saved width preference.
A drag of the thread or details divider starts from the width the pane is drawn at, and the
divider hands the host that width and its bounds (`Layout::held_thread`, `held_details`), so
the host moves the pane while it is held and the view ticks once, as it is let go.
Desktop and phone threads offer Latest when scrolled away from the last reply.
It returns only that thread to its newest reply, following remaining reply pages;
the room's position and navigation stay unchanged.

## Long messages

Folding is the reader's setting, **Fold long messages**, off until they turn it on: the Chat
settings gear (beside the search field on the desktop, in the rooms page's title row on the
phone) opens a small Chat settings popover under it (a sheet on the phone) holding the switch,
with nothing around it moving, and the choice is kept on the device (`kept.rs`,
`fold`). Off, every message draws whole with no toggle. On, a message's body (`folds.rs`) draws
shut to ten lines of its text in both shells, the rest clipped, until its Show more opens it whole; Show less shuts it again. Only text counts and
only text is cut: paragraphs, lists, headings, tables, code blocks, plain quotes, notices and
sources. Pictures, galleries, files, quoted messages, embeds and specs
(`Piece::folds`) always draw whole, and count no line. Each run of text between them is its own
clip with a sensor under it measuring its natural height; the ten lines are shared down the runs
in order, so a run past them shuts to nothing while the whole pieces around it still draw. A
message whose text is measured taller than ten lines gets the toggle, one that fits has none, and
a message drawn before layout is already shut so nothing jumps when the toggle comes. Open and measured are per pane and per message,
kept for the session. The current Find match draws whole while it is current. Program posts
never fold.

## Folded detail and snippets

A `Details` block (conversations' README, Folded detail) draws its summary, or Details when it has none,
as a button with a chevron (`ui/folded.rs`); pressing it shows the blocks it folds under it, inset,
and pressing it again shuts them. Shut is how every one starts, and which ones a reader opened is
kept per element for the session (`folds.rs`). A Details block, like a file, counts no line of a
long message's fold. A file a message carries whose type is `text/*` (but not `text/html`, which
draws as a page) or `application/json` draws as a snippet (`snippets.rs`, `ui/snippet.rs`): its
name, its line count and size, Copy and Save over its first six lines in the code panel, coloured
by the name's extension, and Show all for the rest of its first files chunk read as UTF-8 (a file
longer than that says to Save it whole); one whose chunk isn't text keeps the file row. The
composer names common code files by a `text/*` type, so they attach as snippets.

## Message quotes

Both message menus offer **Quote message**, separately from **Reply in thread**. The quote
stays in that pane's composer, with its source author/excerpt and a Remove quote button. A
quote alone can be sent. Sending or copying it retains only its original-message link, not
its preview. **Copy quote** followed by Paste in another room attaches that reference to the
new composer without exposing a private excerpt in the clipboard or destination message.
Failure/Restore retains the reference. Sent quotes use the existing exact-message navigation,
including a reply's original thread and the unavailable/refused outcomes.

A quote's canonical wire form is one Markdown quote span labelled `Quoted message` with the
original `duck://` message link. The view resolves visible references and composer selections
through chat's paginated `Quotes` batch query. Author/excerpt data is reader-scoped memory,
never draft persistence or destination storage. Missing, deleted and unreadable sources say
unavailable; they never substitute nearby text. A resolved quote draws as a card
(`quoting::card`): its author, the link to the source, over the source's own blocks drawn as
any message's are, whole: the message's own fold is the only one it has. Source changes reread previews without hiding the previous result while the query is pending,
and draw again only when a source reads back changed;
account, signer, endpoint or chain changes discard them and stale in-flight answers. No timer
or per-reference network request drives previews.

## Embeds

Chat draws no link's content itself: a forge link to lines of a file, a canvas, a page or any
other link on this chain draws under the link's block as a card (`ui/embedded.rs`). Its chevron
unfolds it in place into the view that opens it, embedded (`markup.rs`, `Piece::Embed`) as tall
as that view draws, a third of the pane at most, and folds it again; its open button opens the
link in a pane. The card is the view SDK's (`design::link_card`), which hands the embed `Given`'s
`inline`: the view drawn there shows what the link names rather than the place around it. What
is unfolded is the reader's, kept with the opened snippets (`folds.rs`) and not saved. The host
seats that view in the embed's box, sizes it and routes its input; the link's text above still
opens it. The peeked page (`peek.rs`) is the same embed at the same height.

Chat drawn inline (`Given::inline`, heard through `host.framed`, `watch.rs`) on a route naming a
message shows that message alone, or the root of the reply it names, with its thread open below
it: no header, no composer and no paging, as tall as it draws (`Chat::inline_post`, `room.rs`).
A room link drawn inline, and any link opened in a pane, open the room as before.

## Which conversation wrote an agent's post
An agent answers from several conversations at once, so each agent post on desktop and phone
wears a muted label after its author's name (`origins.rs`): `inbox` for the agent's current
conversation, the one that hears what no bound conversation does; else the room its
conversation is bound to, by the part of the room's name before ` · ` (`j-763`), with `thread`
for a conversation bound to a thread, or `DM <peer>`; else `conversation <n>`. Its tooltip
is the conversation's topic and number. The labels come from harness `PostFacts`: each agent
post is read as the panes show it, and again only when a harness block names it
(`harness::post_facts_written`). A post
harness has no origin for (a script's, or one older than its records) has no label, and
people's posts are unchanged. A run of one agent's posts breaks where the conversation
changes, so every label shows.

## Debug message diagnostics
Debug mode adds a muted line inside each agent message on desktop and phone:
`C<conversation> · <actual model> · In <tokens> / Out <tokens> · Cached <tokens> · Context <percent>%`.
The message ID selects harness's recorded successful-post origin, never the agent's current
configuration or the place's newest conversation. In/Out are the answering model turn's
reported usage (In includes cache reads and writes), not a lifetime total. Cached is the
recorded cache-read subset already included in In, not an additional token amount. Cache
writes remain part of In but are not cache hits. Context is that
turn's measured context divided by its learned model window. Unknown posts have no line;
a streamed post awaiting its recorded turn shows its conversation alone. Unknown windows
or unmeasured context leave the percentage out. Turning Debug off hides the line. The line
reads the same `PostFacts` answer the conversation labels do; no further question is asked.

## Sealed rooms (J-389, J-900, J-997)
A direct room between two people, or a members-only channel of people, can be sealed: conversations keeps only MLS (RFC 9420) messages, and plaintext exists only on its readers' devices (`sealing.rs`, on the device side in `crates/sdk/mls-view` and its member in `crates/lib/mls-member` over the vendored openmls). A room's readers are a DM's two people, or a channel's owner and seated accounts (`Channel`, `Members`), read fresh each time the room is read, sealed or committed. The protocol: [docs/sealed-rooms.md](../../../docs/sealed-rooms.md).
- **This device.** One MLS member per device (`mls::Member`): its signature key, its groups and its KeyPackages, kept in the view store at `mls/state`, sealed (XChaCha20-Poly1305) under a secret only this view holds (`mls/key`). It is mls-keys' `Kept`: each change to it is made in a turn on `mls/state`, which first reloads what another instance kept, and the state is sealed back once as the turn ends. Its randomness is a ChaCha20 pool seeded from `host.random`, and openmls reads the chain's time (`ChainStatus`) as its clock, so the wasm build needs no OS. The X25519 secret of rooms sealed before MLS stays under `seal/device` and is the agreement key of this device's chat entry, so their history still opens.
- **Device entry.** As the session opens the view only reads whether this device's chat entry is in identity (`Device`). It publishes the entry (identity `PublishDeviceEntry`, signed with `key.sign` over `identity::device_entry_message` for the network's name, the label of the session's `<label>#<salt>`, which is the chain id every frame carries) when the person opens a room or sends to a DM, since `key.sign` signs only at a click or a key (a mouse down grants none) and those presses ask the host for nothing else that needs one. Then it publishes 8 one-time KeyPackages and a last-resort one (`PublishKeyPackages`), and 8 more whenever conversations offers it only its last resort. The signature is the first thing asked, one at a time, and while the entry isn't there the next such press asks again. An app that does not host `key.sign` is refused there, and nothing seals.
- **One leaf per account.** Once this device keeps its device group, it moves the account to one leaf in every room (`conversations_sealed::account`): every device of the account opens the account leaf's Welcome, reads and posts at once, with no other device of the account running. A room's commit and its owed state read the room's plan from `conversations_sealed::room_plan`, so a moved account counts as its account leaf: a device holding its own device leaf there adds the account leaf, joins it and then removes its old leaf, and a device that joined the account leaf by a Welcome commits once for it before it posts. A post from the account leaf goes as `PostAccountMls` and is confirmed once the chain applied it; refused because another device of the account took its generation, it stays unconfirmed, and the view reads the room on and sends again. When a device of the account is removed, the account key is retired and a device of the account rotates its leaf in each room it reads (`RoomPlan::rotate`). An account with a device on an older app keeps one leaf per device. The protocol: [docs/sealed-rooms.md](../../../docs/sealed-rooms.md#account-leaves).
- **Seal, by default (J-842).** A direct room between two people seals itself: opening it once both people have chat entries sends `SealGroup` from this device, then a `Commit` adding every other device of both people that has a KeyPackage, with its Welcome. Until it is sealed the header says so. A DM with a program account is never sealed: its harness holds no device, and conversations refuses `SealGroup` there.
- **Sealing a channel (J-900).** A members-only channel seals only by hand: its details (desktop pane and phone page) offer Seal this channel while every reader is a person, this account reads it and this device's entry is live; the others need no device yet. A sealed channel's details say its messages are sealed and its name, description and rules stay public. A reader seated later is added by whichever reader's device posts there next.
- **Opening.** Opening a sealed room reads its `Group`. A device that is a leaf but holds no group yet joins by the Welcome of the commit that added it (`Welcome` at the leaf's `added` epoch), then reads on: `MlsSealed` past where it stopped, applying each `Commits` entry before the posts of the next epoch. What it opens is kept, sealed like the state, at `mls/post/<room>/<seq>`, since MLS uses each message key once; what it sent is kept at `mls/sent/<room>/<message id>`. A device that is no leaf yet says it waits for a key from another of your devices. Posts from before a device joined don't open on it. Rows of a room sealed before MLS open from `Sealed` with this device's `Wraps`. Rows that show `conversations::SEALED` are opened into a serde-skipped cache and shown from it (`opened_row`). Rows in state, and so a snapshot, hold only the placeholder, and a placeholder is never editable.
- **Posting.** A post in a sealed room first sweeps identity's removal log while conversations' `Swept` says it is behind (`Sweep`, until it says it is done), then commits when the room is Behind, owes its first commit, or was sealed before MLS (removing every leaf that is no reader's live device, adding every reader device that is no leaf), else reads on to the current epoch. Then it goes as `PostMls`: an application message whose plaintext is `Said { message_id, blocks }`, so the text is bound to its id. If another device committed first, the next try reads that commit.
- **Nothing plain leaves a sealed room.** Its messages offer no edit, and an edit sent anyway is held, not submitted. Files can't be attached there yet, and a post still carrying one from before the room was sealed is held. Link previews and quotes don't read a sealed room's links, from its rows or its drafts. A post to a DM with a person is never sent plain: an unsealed room is sealed first and the post goes sealed. When it can't be sealed yet (the other person has no chat entry, or this device's isn't there yet), the post is held in its draft and says why. On an app that can't sign, the post stays in its draft saying to update the app, and isn't held. A post held for a device goes, sealed, by itself once the room seals: the draft keeps `waits_for_seal`, which persists with it, and a seal read sealed sends every draft marked for its room. As the session opens, the view reads the seal of every room a draft waits on. Whether the other member is a person is read from the roster at send when the names aren't loaded yet, so nothing is sent plain or held for a device on a guess. Opening a room while its member's kind is unknown reads its seal without sealing it; a draft's wait already says the member is a person. A seal another device won says nothing: the room is read sealed instead.
- **Rejoining.** A Welcome that doesn't open on this device sends `Rejoin` for that room, once per leaf: chat marks the leaf rejoining and the room Behind, and the next commit (any reader's device plans a rejoining leaf as one to remove and its device as one to add) removes it and adds this device again. Until then the header says it waits for a key from another device. This device keeps its key and every other room.
- **Refusals.** Every sealed op reads `op.submit`'s `Refused` and `InDoubt` as not applied. A refused post keeps its draft and says why.
- **While it stays open.** A block that writes the room's group, a commit, the room's epoch or a wrap of a room sealed before MLS, or a device's KeyPackages, reads the seal again.
- **Header.** A sealed room says the key is held only by the members' devices, a room sealed before MLS with no group yet included. A device that is no leaf of the room's MLS group yet says it waits for a key from another of your devices. A DM with a program account says it is not encrypted, and who reads it (J-584 §5.1).

## Armored data (J-840)
The composer no longer writes armored data (eddy and chief, QA 2487; orthory, QA 4552): it has no lock. A message already posted as `Armored for <@N>, …`, then an age v1 file's ASCII armor (`delivery::armor`) in a `text` code block, still reads. A message whose blocks are exactly that paragraph and an armored code block draws as a card; any other armor, such as an age CLI paste under words of its own, draws as the message it is. The card (`armored.rs`, `ui/armored.rs`) shows who it is for, and Copy armor for anyone, which the age CLI opens. Its author and the people it names also get Open. Open opens it with this device's key into memory only (serde-skipped), shown in place with Copy and Hide, or says it isn't sealed to this device. Chat holds only the armor; chat's ops, state and schema don't change.

## Suggested ops

An op someone suggests a person run is an approvals request, and a message carries its link (`duck://<network>/@ducktape-industries/approvals/<n>`). The link draws as approvals' own view embedded in place, as any link a view draws does; chat's link preview shows the same view, since a preview whose body is an op (`PreviewBody::Op`) is drawn by the link's program, as a page's is. That view carries the request's verbs, and each op it sends goes through the host's `op.submit` behind the reader's usual confirm (`crates/app/approvals-view`). Chat keeps no state of its own for a request.

The op+json attachment card that came before (J-990) is gone: a message proposed an op by carrying a files JSON `{program, op, why}` as an attachment of content type `application/vnd.ducktape.op+json`, the op in its program's JSON op shape. A file that names `role` in place of `program` proposes the validators' vote for that role carrying the op: the card reads from programs `roles` which program fills the role and which fills validators, encodes the op by the role program's schema and tells it in that program's words, and Approve sends it wrapped as `vote {role: {role, op}}` by the validators program's schema. A `program` beside `role` that does not fill the role reads as no op. `proposals.rs` takes the file's text as attach reads it, encodes the op by the program's live schema and tells it in the program's own words (`program.describe`, else the schema's names), and `ui/proposal.rs` draws the card under the message on desk and phone, in place of the file's own preview (`Chat::drawn_by_card`). A reader the message mentions gets Approve, which signs and sends the op as them (the host's own confirm still guards identity and role ops) and posts `Approved: applied (frame …)`, `Approved: refused: …` or `Approved: sent, no answer yet (frame …)` and Decline, which posts `Declined`, each as a reply in the thread the message is in (its own thread when it is a root) that quotes the message's link and tags its author, so the turn reaches the asker wherever it asked. The thread is the record of who answered: the card reads it whenever the replies it holds move (from the message on, for a message inside a thread), and a mentioned reader's reply that quotes the message, or quotes nothing in a root's own thread, and whose first line beside the quote is one of those outcomes answers the card for them, so a question asked first leaves it open. A confirm the reader cancels posts nothing and the card says why. The card alone owns the reader's answer: it posts the outcome through the composer's delivery path (`compose::deliver`), never through a composer draft, holds it as answered until a read of the thread has it, and offers Post the outcome only when that post was refused. A root and a reply in a thread propose alike, and a reader it does not mention sees the card without verbs. A sealed room drew no card. Such a message now draws as the message it is, its file as any attachment.

## State
One struct, `Chat` (`state.rs`), with a field per pane: `room` (its messages,
members, thread), `details`, `menu`, `search`, `create`, `dm_pick`, `layout`,
`reads` (read positions, kept by the host: Read places), `closed_folders` (the room
list's closed folders, kept in the view store under `folders`), `order` (the
reader's order of the lists, kept under `reads/<signer>/order`), `drafts` (the
composers).
A send names the call it handed the host (`Draft::calls`). After a Set, `attach` adopts each
send a former instance handed the host (`Draft::adopt_in_flight`) and parks the rest for
Restore; `op.held` (`Chat::follow_held`) then says which ones the host still holds
(`Draft::adopted`), which ended (settled by its answer) and, from a host without it, that it
holds none (parked as before). A later `op.held` end settles an adopted send once; a send of the
live instance is settled by its own `op.submit` answer.
The session keeps each room it opened and left in `visited` (`Visited`): its
newest page of rows (`Chat::screenful`: the tallest pane placed this session,
or before any the window's viewport, over the shortest row), each thread open in it with its newest page of
replies, and where each list stood (`Anchor`: a row's id and how far into it).
Pages read further up are never kept, so a room costs one page however far it
was read, and nothing of it but where the timeline stood outlives the session. Opening it again draws that
at once and reads only what blocks wrote since; a reader who stood above the
kept page lands where they stood. Where the timeline stood is also kept in the
view store under `scroll/<room id>` (`view::scroll`, written by `standing` as the
list settles, one write out at a time, removed while it follows its newest
row), so a room opened with no `Visited` (a new run, or after a swap, whose
snapshot keeps no `visited`) reads it beside its first page and opens on that
row, landing on its seq when the page lacks it. A thread's place lasts the
session only. Otherwise a room opens at its newest row and a thread
at its newest reply. A message link leaves an active tag filter and stale message actions,
opens the thread of a linked reply or of a linked message that has replies, and accents the exact
linked row in both shells. A link to a row the room shown already holds lands on it in place
(`land_in_place`): the rows and the drawn timeline stay, and nothing is read again.
The accent lasts until another room/message navigation replaces it, not a timer.
A missing target says it is unavailable instead of selecting a neighboring message;
a refused read retains its refusal. Every read of rows is a screenful, and a link lands on a
screenful each side of its message; an open room keeps every page read in it
(the reader's scroll bounds it), and its list draws only the rows in view. Rooms,
members, and the rooms listened to and written in are read whole, one request
each (`PageRequest::every()`). A list reads the page before its first row once layout
puts that row in view (`listing::edged`): a scroll up to it, or a list too
short to fill its pane, until the room's first message. The reader's own posts
never count as unread: a list that shows a newer head of a room they posted in
moves the cursor past their own posts up to the first anyone else wrote.
Reads land in `Loadable` slots. `room_policy` and `message_policy` are
`policy_view::Editing` slots: the room's is read while its details, a
message's menu or its archived strip ask it, the message's while its menu or
sheet is open (`settle_policies`, settled when the place, the channels or a
busy foot moves). What the reader may do follows
them: `may_change_room` (rename, archive, seat and remove members, delete
others' messages) and `may_edit` (edit) answer the item's policy once read,
and the rule from before policies (the channel's owner, the message's author)
until then and for an item with no record. `may_delete` follows chat: the
author's delete is `may_edit`, anyone else's `may_change_room`. Both shells
offer a message's actions through one `offered`, as chat checks them: react
and edit only where the reader may write (`may_write`, chat's `writable`),
delete by `may_delete` alone, archived or not; edit only where `editable` (no
notice), and none of the three on a deleted message.

A file is drawn from files alone, never from the device: the composer reads a
picked file only to put its chunks. Its chip shows progress, and a picture's chip
(an `image/` type by its name) holds a cell the size of a message's gallery
thumbnail (`ui/attachment/gallery.rs` `thumbnail`). Once the file has landed, the
view reads it as it reads a message's file (`settle_files` takes the drafts' landed
pictures beside the room's rows, and a landing or a refused send settles
`Moved::FILES`) and draws it there, so the composer shows the very picture the
message will carry. The file lands once a block holds it in files, on the snapshot files minted there (the
commit's own answer is the node's prediction, and files mints its id in the
block). Every message, the reader's own as anyone else's, draws its files by the
file object chat holds for each (`Query::Attached`), and one chat holds nothing
for by the path and snapshot it names, read at that snapshot. A read there that answers
`not_found` (files minted no such snapshot, as for a post that recorded the node's
prediction, or this node pruned it) is read at files' newest instead, once. A
picture is named by the chunk blobs its file object names, each a blob of its
own, so no commit landing mid-read prunes them under it. The view reads only the
first chunk, for the width and height its header gives, one file at a time: the
next file's read starts once the one before it lands, so however many pictures a
page carries the view takes one chunk at a time. It draws the picture
with `blob_img` over the chunk ids: the host reads and decodes the rest, so no
picture's bytes pass through the view. A file files holds nothing at
yet is read again once a files block writes its path (one `Head` and one `Diff`
a block under the folder the waiting files share, however many wait); a read
that failed is read again on the next files block and, failing again, once the
node's link reopens or the view comes back on screen; and files' blocks stay
followed while any such file is out being read. Until a file is read, its row
says so where its size goes: "Reading…" while its read is out or waits its turn, "Couldn’t read the
file" once one failed, and "Missing from files" while files holds nothing at its
path; its Save stays faint until then.

See Agent marks below for who is writing or thinking where.

## Follows
The session, routes, visibility, the chain's heads, and the blocks of chat,
conversations, identity, ownership and harness (`watch.rs`, each program's
blocks routed in one place). No list the view holds is read again: each list is
read once when it opens, then a block reads only what its `#[reads]` say it
wrote, and a reopened link or the view back on screen (`None`) reads them all
again.

- The open room's rows and threads: the spans of the held rows a block wrote
  (`catch_up`), and the reactors of each row that lands. A draft that becomes
  its post hands its node to the post's row.
- Its members: each seat a block wrote (chat `Member`,
  `chat::view::members_written`), kept for the room reopened later.
- The rooms the reader listens to and wrote in: a posted-in key adds its room,
  and a listening key reads that room's `Chosen`.
- Who is answering: the room's working page once, then each conversation a
  harness block wrote (harness `WorkingOf`, `harness::working_written`). Its
  rows replace that conversation's marks one for one by conversation and place
  (`working_view::mark_key`); a page that goes on past its limit is read again
  when a mark joins or leaves, since only harness knows which rows its first
  page holds.
- Names: identity's accounts and narrowings once, then each account a block
  wrote (`Get`) and each narrowing (`Answers`), from `identity::written`.
- The inbox's saved list: the reader's saves a block wrote (`Saved`) and the
  saved rows it wrote (`Quotes`).
- Who holds the room busy, its peer and deliveries: read again when a block
  touched them.
- The channel list reads each room a block wrote (`Channel`).

Agents' marks are sourced from harness Working, not chat draft rows.
Human presence is independent of posted-message identity and association.

## Tests
`src/tests/` drives the view against the SDK's fake host. `src/tests/mod.rs`
`configure` answers chat (`chat_reply`: three rooms, two rows in #general,
a roster of eddy 7, his agent reviewer 8, forge 9 and ada 10), identity (no
pictures, every agent answering anyone), and ownership with no records; `opened()` seats eddy and opens #general.
`owned(cx, key, owner, policy, policies)` puts one key on record, with
identity's names. Every unhandled ask panics, so a new query needs an arm
there. `src/tests/phone.rs` holds the phone screens and the 360/390/430 sweep.

## The notifier

`notifier.rs` is chat's NOTIFIER, which the host runs once per network whether or not a chat pane
is open. It posts no notices. A notice about a message meant for the reader (a direct message, a
mention, a reply in a thread they are in, or a room set to All) is sidebar's: it comes from the
reader's attribution changes, which conversations writes as each message is posted
(`crates/app/sidebar-view`, `notifier.rs`), and names the sender and the message's first line; a
message with no readable text (a sealed one) shows the sender and why it reached the reader. The
notifier keeps the names and rooms, read once and
again as chat's and conversations' heads move, and from them answers the sidebar's `notify.lists`,
`notify.folder_lists` and `notify.titles` (`notifier/lists.rs`): the session account's seated
rooms under their folders in its order, then its direct rooms newest first. It answers `notify.endings`
from the same rooms: an asked room whose channel row is archived, and each of its threads, is told
ended once (`notify.ended`), so the sidebar lets its row go.

The level the reader chooses for a room in its details (All, Mentions or Off) is conversations'
listening and notices rows (`choices.rs`); conversations reads it when it relates a message to the
reader.

## Read places

Where the reader has read each room to is the host's alone (`host.read_places`, `host.shown`): one
place per conversation on this device, kept beside the notification centre. The pane follows
`host.read_places` for chat's conversations, every place first and then the places that moved, and
joins each into positions it keeps in memory only, the furthest of each cursor
(`ReadPosition::join`), so a read made in another pane or another view of the same conversation
comes back here. It tells `host.shown` for each room whose position moved past what the host
holds, and the host reads that conversation's notices up to it. Until the host's places land the
pane advances nothing. What an older app kept under `read-places/<signer>` or `reads/<signer>` is
told to the host once and removed, and with it the rows the old notifier posted are read away
once (`notify.seen_all`).

Opening a timeline advances only its loaded timeline; a thread advances only while its pane is
displayed. Unopened threads stay unread, including when a newer timeline post is read. A direct
room is the one exception: its timeline in view at its newest also reads each loaded root's replies
up to the root's `last_reply_seq`, so a two-person conversation in view is read whole, folded
threads included. The baseline
advances only through a contiguous prefix of loaded, read messages; a missing or unread reply stops
it. A room's mark compares ids and counts no message: it is lit while the host holds unread
notices linked into it (`host.notice_counts`), whose number it shows, or while the room's head
(conversations' `Newest`) is past the furthest of its read position and the head it was last on
screen at (`read-seen/<signer>`) and the reader did not write that head: a room whose newest
message is the reader's own, from any device, reads as read. Opening a room puts
its dot out at once, an older unread thread reply never brings it back, and only a message that
arrives after it does. `host.showing` keeps the existing room[/seq] route grammar: a room names the
timeline, a thread root names that thread.

Chat's manifest takes `chat/room` (`View::TAKES`), so the app opens a conversations link to a chat
room here rather than in conversations' view. It arrives as `manifest::Taken`'s route, which
`links::route_target` reads: the room's id, then any anchor parts as `kind:id`, then the message's
seq. A room opens at that message, and a reply's seq opens the thread it is in, on it.

The asks waiting on the reader are answered in the Inbox (`inbox/`), the row heading the room list:
Waiting on you (a stack per asking thread, answered a card at a time and posted as one reply in the
ask's thread), Answered and Saved. It opens in the room's place, and opening a message from it opens
that room at the message.

## Human live typing

The open room follows chat-authorized LiveTracks. A view publishes a per-view
randomly identified typing track only after user input, not on cached draft
load. Clearing, sending, leaving or losing write permission drops it. Device
publications are independent; rendering deduplicates by author and thread.
Waiting grants are prepared with chat PrepareLive. No typing text, draft row,
local cleanup debt or automatic hold is stored. Agents' marks remain separate.

## Destination-owned link previews

Bare duck links in visible message paragraphs read as compact clickable labels when the
destination program answers `LinkPreviews`. The view loads the program's existing schema,
asks for decoded paths in batches and retains the original URL as the target. Explicit
Markdown labels, linked quotes and code remain unchanged. A program whose schema has no
`link_previews` labels its links `program · path` (`egress · photos/a.png`); a program the
view can't read, missing objects and refused reads retain the original link. Labels are local to the current
reader and are cleared on a reader change. Destination writes refresh their labels;
starting a refresh preserves resolved labels until its answer replaces them. Changing the
visible references retains their common labels and drops removed references. Refused or
missing results fall back to the original link. Writes during a read queue one follow-up
read rather than invalidating its answer. Program deployments reload destination schemas.
Phone and desktop use the same labels; redraws do not request them, and a destination write
reads them without drawing: the view draws again only when an answer changes a label.
The labels are the view SDK's `view::labels`, shared with pages-view, forge-view and files-view;
`view::schema` supplies the code-keyed schema reads for labels, previews and widgets.

## A pressed link previews before it opens

A press on a link in a message's text (a paragraph, a markdown block) asks the host
`link.press` (`peek.rs`). With the secondary modifier held (⌘ on a Mac) the host opens it in
a pane at once, as before; otherwise it opens nothing and answers where the press was, and the
view shows a preview there: the kit menu surface at `widths::DETAIL` on the desktop, a sheet on
the phone. What the preview shows is the destination's answer to its `link_preview { path, lines }`
query (`program::preview`), read by the program's schema as `link_previews` is: a title and
caption, then nothing, prose, numbered lines, or the link itself drawn as a page (an artifact
in place, a third of the pane tall). `lines` is how many rows a third of the pane holds. A link
to a message of this chain's chat (outside a sealed room) takes only its title and caption from
that answer: the view reads the message's blocks with chat's reader-scoped `quotes` and draws
them through `conversations::document`, as the Inbox does, so mentions read as names and paragraphs, marks and
code keep their shape. The whole card is at most a third of the pane tall; a longer body is
clipped, and Open shows it whole. A program without that query, or a web link, shows its label
and address. Open (or a press on
the preview's head) opens the link as `link.open` does; Open separately and Copy link are
beside it; Escape, a press outside and the phone's Back close it. Mentions still open their
profile, and cards (code, quotes, canvases) keep their own Open.

What a bare link holds is read with `link.read` once while the link is shown (`previews.rs`),
and only from a host that lists `link.read`: a first read of 4 KiB gives its status, type and
size and is all a text card reads; a picture past it is read again whole when it is at most the
node's per-read bound (16 MiB), and anything else shows as its type and size. A refusal of a link
the host reads no other way stays unread; any other refusal is asked again once the session changes. The host answers `link.read` for an egress link
(`duck://<chain>/egress/<service>/<path>`) with an off-chain read of the service, which only a
service its machine marks `shared` answers; any other link is refused, and the message shows
nothing more. The content draws under the message, on the desktop and the phone (`ui/link_card.rs`): a picture fitted as an
attached picture is, text as a text attachment's first lines (`snippets::preview`), else
`type · size`. A row redraws when
its link's read lands (`Seen.links`), and a redraw reads nothing again.

## Agent marks

While an agent works in the room, a small mark under the text of the message it answers says
`<name> · thinking…` (asking its model), the tool it called last in words with how many tools
its turn has called (`<name> · searching code · tool 9`), `<name> · writing…` (writing a post),
or `waiting…`, `retrying…` or `stopped`; `<name> · received, waiting its turn` stands beside a
message an agent holds while its turn elsewhere runs, one mark per agent's conversation. The message answered is the root of the thread the agent's post goes to, from its draft's
`at` and `reply_to`, or, before a draft, the thread of the input that woke it. A mark answering no
message, or one the room has not loaded, stands at the end of the pane; an open thread pane
shows the marks answering that thread at its end. Pressing a mark opens the agent's
conversation in a pane beside the room, at harness's link naming it by its number.

The room reads harness's `Working` for its whole conversation as one standing question
(`working.rs`), reread on harness change events, and the turns of the conversations it holds
(`WorkingTurns`) as a question harness answers again on every block that moves it; where a mark stands, what it says
and how it is drawn is `working-view`'s, shared with conversations-view. A page holds as many marks as the pane has
rows, and Show more asks for more only when the page has a continuation.
