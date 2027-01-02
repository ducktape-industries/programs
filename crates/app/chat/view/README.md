# chat-view

The Chat view: the rooms of the `chat` program, direct rooms, search, the inbox, huddles and
widgets, on the desktop (`ui/`) and the phone (`ui/phone/`). A room's conversation (its timeline,
threads, composer, reactions, menus, find and the rest) is not drawn here: chat embeds the screen of
whichever program keeps the network's conversations (the role `messaging`; conversations-view, where
that is conversations) at the room's address (`frame.rs`, `ui/room.rs`) and keeps only
the room around it, the facts chat owns and the answers to what the frame asks. What chat's own panes ask of
what was said, a search, who hears a room and when it was last spoken in, goes by the trait `messaging` too, so
chat links nothing of conversations but the sealed rooms' crates. `lib.rs` picks the
design once per frame by `window.touch()`; what an event changes lands in `room`, `actions`,
`search`, `joining` and `policies`, which call `cx.notify()` and name nothing else. What follows from
chat's state as a whole (the window's title, the place it shows, what it stands on the node for, the
rows of the list) is brought up to it by `Chat::settle` (`settle.rs`), which chat runs on itself after
each update that notified and before the draw (`cx.observe_self`); each pass asks and tells only what
differs from what stands. Drawing only reads.
Chat's NOTIFIER (`notifier.rs`) is exported from the same module.

## Where each fact lives
- A room, its name, meta, owner, post policy, seats and archive: the `chat` program, read by
  `queries.rs` and kept in `Chat::channels` and the open `Room` (`state.rs`); who sits in it, by the
  open details alone (`members.rs`).
- A room's messages, threads, drafts, reactions and the reader's own posts, and what its reader saved:
  whoever fills `messaging`, read and drawn by its own screen inside chat's frame. chat reads no rows.
- Whether a room is sealed and the plaintext of its sealed posts: chat (`sealing.rs`,
  `member.rs`), under the member the app host holds for chat (`key.mls`). conversations-view
  holds no key and asks chat over the frame.
- Where the reader has read each room to: the host's notification centre. Chat subscribes in
  `read.rs`; the conversations frame reports the messages shown directly to the host.
- Which room sends through chat (a DM opened by its first post, a sealed room, a person's DM):
  `posting.rs` routes each post the frame hands it by chat's room facts.
- Which room newcomers start in: the `chat` program (`NewcomersRoom`), and which rooms the reader
  has opened on this device: `reads/<signer>/opened` in the device's store (`kept.rs`).

## In the reader's language

The view speaks its reader's language (view SDK README, "The language a view speaks"). State holds
what happened and words are said as they are drawn: a post that waits to be sealed holds what it waits for (`Awaits`),
and a channel form why it was refused (`Unmade`). What is handed on as words is said again when the language changes
(`settle_spoken`): a widget's file is read anew, and a room's frame asks again for the rooms it may name and the marks
under its messages. A refusal is said in the words it came in, since most are a program's own.

Two texts are one in every language, since something else reads them: the name a direct room is made under on chain
(`names::handle`), and the text kept on the device in place of a message that did not open (`words::SEALED_UNOPENED`),
which `conversations-sealed` knows again by its words. An ask for a new chat says the manifest's own label (`CREATES`),
which is English whoever reads.

## Panes and screens
- Chat draws nothing until the host has said what frames it (`Chat::framing_heard`), an item after
  its first drawing. Its screen fills what it stands in, which in a link's card is all the height the
  card may have: drawn before that, it pushed down what stands under the card, gave the room back and
  took it again with the message.
- A newcomer starts in a room (`newcomer.rs`): a reader who has opened no room on this device, and
  whom no link brought to one, is shown the room the network seats each new person in, on the
  desktop and the phone alike, as soon as they sit there, which may be a block or two after chat
  opened. Having shown it, the device holds a room opened, so whoever leaves it finds the list from
  then on. A reader already in the inbox, browsing channels, making one or picking a person is left
  where they are.
- A room window shows the room, with no list standing beside it: the app's global sidebar
  (`crates/app/sidebar`) holds the rows the reader opened. While Full-width messages is on, a
  desktop's room drops the reader's rooms from its name (`rooms_board.rs`, `ui/rooms_board.rs`,
  `Chat::drops_rooms`). A press on the name opens a board over the conversation: the inbox, a shelf
  for each folder under its whole path, its own folders right after it, the rooms in none and the
  direct rooms. It opens with the two dozen rooms last spoken in, the open one and every one with new
  messages before any other (`Chat::first_of`), each where it stands among all of them; `All N rooms`
  at its foot shows them all and `Fewer rooms` the first again. However many it shows, it covers no
  more than half of the conversation (`COVERED_AT_MOST`) and scrolls past that. When each channel was
  last spoken in is read as the board opens (`channels_spoken.rs`, which a composer's `#` reads as
  well) and never stands, since every post in every channel would then wake the window. Browse
  channels, New channel and New message are at the foot too. A room picked on the board is one visit
  more, so Back returns.
  The board is folded in every window until its name is pressed, and folds as a room is picked, at
  Escape and at a press outside it. A refused read of the rooms says why over those that stand, and
  its retry keeps them. The other rooms with new messages stand by name beside the open one's, as
  many as the header has room for (`ui/rooms_board.rs`, `unread`), and `+N` drops the board. Asked by
  the host (`host.items`), chat names a route's item as its room (`watch.rs`, `item_of`), so a room, its
  messages and its threads are one sidebar row. Its notifier answers an older sidebar's `notify.items_of`
  with the same function, with no pane open.
- Rooms: the desktop's home body, the window with no room open (`ui/sidebar.rs`), and the phone's
  rooms page (`ui/phone/rooms.rs`) list the same rooms (`Chat::room_list`) as one tree. A room's menu
  copies its link and the list says so for a moment, since the menu is gone by then
  (`words::LINK_COPIED`). The tree holds every
  channel the reader joined, a channel they have not
  joined while a notice for them in it shows as new (`host.notice_counts`), then their
  direct rooms. Archived rooms leave both lists. New message looks up people and agents by name
  (`Named` without programs). The same rule applies when the reader types an account number
  (`Chat::choices_of`, `rooms_trait::direct::offers`). On the desktop the sheet makes room for a page
  of names (`Found::PER_PAGE`) and Show more from the first draw. A full page keeps that space even
  when one name is the reader’s own. A shorter, complete list fits its rows. Once names have appeared,
  finding fewer never shrinks the sheet. Channel invitations still search all accounts.
  Browse channels (`ui/browse.rs`,
  `joining.rs`) lists every channel open to every poster that is not archived, found by name, with
  how many joined it (`MemberCounts`, on a line each row keeps before the count is read) and Join, or
  Joined beside Leave; its name opens it to read
  before joining. Wherever they stand, Join and Leave are busy from the press until the room says the
  seat that was asked for, or it is refused (`Chat::waits_for_its_seat`). Where nobody reads (`Chat::nobody`: no account here, or a key not open) one line
  over the list says what is to be done before Join is on, as New channel and New message say it. Where no key opens at
  all (`Chat::reads_only`) nobody joins or makes a room, so none of those is drawn, the line included.
  An open room the reader reads without having joined shows a strip with Join over
  its conversation (`ui/join.rs`), the one place it is offered: the first post joins the room, and a
  strip that leaves from above moves neither that post nor the message box. In a narrow room Join
  comes first, then the explanation across the strip, so even a long room name leaves Join in reach
  at the start of the scrolling band. `listed.rs` holds a room as chat answers it for the reader, its
  seat with it: the list is chat's `Rooms`, and beside it `RoomsOf` answers the rooms the screen
  names by id, the open one, so it keeps its name as it is archived. Both stand on the node, so what is drawn stays while they are answered
  again. `Chat::lines` shows listed top-level rooms and folders together
  in the order shown in Folders. A folder appears only for the listed rooms filed directly in it, by name.
  Nested folders follow the top level in their existing position order. Rooms under entries and
  unfiled rooms follow in chat's order. Direct rooms stay separate.
  `filed.rs` stands one question over the listed rooms' addresses, the `hierarchy` trait's `Located`:
  every folder each sits within, by name and by its place among what sits beside it, and the room's own
  place there. A room moved, or a folder over it, answers it anew. Only the top level is
  spaced (`design::sidebar_gaps`): a gap opens above each folder and above the first room after a
  folder's rooms. `laid.rs` holds the list as it is drawn. Its rows are laid out once all that orders them has
  answered, where each sits in Folders and when each direct room was last spoken in, so a row comes in
  where it stays, and again only when a room, its place or its order moved. The screen draws the lines
  in sight (`list`) and keeps a row until what it shows moves (`cx.memo`), so a draw costs the same
  with ten rooms and with two thousand. The same pass lays out the board and the rooms with
  new messages (`Laid::board`) while a room's name drops them. While the inbox hides the list, or a
  room whose name drops nothing, nothing is asked for it. When a folder or room comes while the list is on
  screen, the rows below slide to their new places first. The new rows then appear in order
  (`Laid::came`, `laid::slides_as`), on the desktop's list and the phone's. A chat that takes over from another, as new
  code does, or a pane opened again, draws the list that stood in its first picture: its state says that
  a session was told and the list was on screen, so the list is laid out from the answers that came with
  it (the SDK's README, What changed), and holds how many notices each room has unread until the host
  first counts them all (`read::Places::notices`). A closed folder
  counts the unread rooms inside. Which are closed (`closed/<folder>`) follows the reader across
  the account's approved devices in chat's personal Files folder, through files-sealed's
  `settings`; what this device kept under `folded` before is offered to an account that keeps
  none. The hierarchy program keeps each room's place. Move it in Folders in the sidebar, never here. The
  new-channel form files a name typed with `/` once as the room is made (the trait's `File`), and the
  per-device `folders` and `reads/<signer>/order` keys this list once kept are removed as chat loads.
- New channel on desktop and phone uses one Who may post field (`ui::dialogs::posting_policy`).
  Its caption and spoken description say who can still read messages sent before sealing. Choosing
  the owner and members limits posting only. `actions::new_channel` sends that choice as `PostPolicy`
  whether anyone is invited or not. Creating a channel never seals it.
- The room (`ui/room.rs`, `ui/phone/room.rs`): chat's header (name, Huddle, details; Huddle only
  for a reader with an account, where huddle takes a call or one is live already,
  `Chat::offers_huddle`), the frame
  conversations-view draws the conversation in, the joining strip over it (`ui/join.rs`), and a strip
  under it for what chat owns there: the
  room's rules line (`rules.rs`, whose press opens the details and puts them away), the archived
  line with Unarchive for whoever may change the room (`Chat::may_change_room`), and the tag
  filter chips a room's `filters` meta names (`filters.rs`).
- On a phone a thread opens on a page of its own (`ui/phone/thread.rs`), for below its message it would
  be too narrow to read. On a desktop it opens below its message or in the pane beside the room
  (`ui/side.rs`), as the reader set it for all of their desktops (`threads-below`, shared the same way;
  `threads_open.rs`, the Chat settings gear, `settings.rs`): a phone has no such switch, and reads
  nothing of that choice and writes none. The page and the pane are a second frame at the thread's address,
  which conversations-view draws alone. In a card (`Chat::inline`), which holds no page and no pane, a
  thread opens below its message on both. Fold long messages is the same gear's other switch
  (`fold`, shared the same way; `folds.rs`), and Full-width messages (Beta) its third
  (`full_width.rs`), shared among the account's phones as `full-width` and among its desktops as
  `full-width-on-desktops`: each kind of screen offers and hands on its own. A room a window opens
  with waits until these are read here, or cannot be (`Chat::choices_are_out`), so it is never drawn
  as they are by default first. Until then the room says it is reading the channel above the rows that stand in
  for its messages. The list of rooms says what it reads in the same way (`ui/placeholders.rs`).
- While Full-width messages is on, a desktop keeps a room as rows beside their faces, every message whole and in
  the order it was said, and gives the whole width to the words of a thread: what is said in a room leads on from
  what was said before it, and is followed down one edge, while a thread is read
  (`full_width.rs`, `Chat::words_take_the_whole_width`). The thread opens beside the room in the greater half of the
  window (`WIDE_THREAD_SHARE`) until its divider is dragged (`Layout::wide_thread`, apart from the width a thread
  has with the switch off), and closes, by its button or Escape, as any pane beside the room does. A direct room
  is one talk, so its own words take the whole width, and so do a room's where its reader's threads open below their
  message.
- On the phone a page over the room (its thread, its details) covers the room's page rather than
  replacing it (`ui/phone/mod.rs`): the room and its thread stay drawn, hidden, under the pages
  above them, so each frame keeps its one seat for as long as its page is in the stack, and Back
  uncovers it where it stood instead of opening it again at its address.
- A room or thread once shown keeps its frame in the tree after it is closed, popped or covered
  (`Frames::room_stood`, `Frames::thread_stood`, set by `Chat::settle`): out of sight, under
  the same ids, at the place it last stood. A frame that leaves the tree loses its view, and with it
  everything conversations-view received, so the next room or thread only moves the frame to another
  address. It lies whole under the edge of a box that shows nothing past its edges
  (`frame::out_of_sight`), or, for a thread that stood beside its room, past the right edge of one (`ui::side::shut`),
  where the host finds it off the screen. chat tells such a frame it is put
  away (`Given::hidden`): it stands as it was while a page that slides off the phone still shows it, and
  then asks the node nothing until it is shown. A page the phone's stack still holds is open under the page over it, so its
  frame is told nothing; the host has it wait, a link chat hands it too, until it is uncovered. Another reader starts with
  neither.
- Back (`history.rs`) is the window's, which the host keeps across every view: chat names its place
  as it settles (the open room, the thread beside it and, under a pointer, the visit's number, or the
  Inbox; none is its root, the room list) and opens the place the host returns it to. A message opened in the Inbox
  is followed as a link is, so Back from its room shows the Inbox again. Search, New channel, New
  message, Browse channels and the board of rooms name no place: they stand over what is shown and
  are done with once a room opens, save the phone's search page, which the room it found opens over
  and Back uncovers. On the
  phone a page chat pushed pops in chat and
  replaces its visit, and the page a route or a return landed on, a room or a thread, is left by the
  window's Back while a visit is before it, with the way to the page under it beside its name
  (`Chat::step_under`), which closes the page it is pressed on, and for the page under it when none is (`view::Visits`); under a pointer the room has no Back of its own. A closed room or thread
  replaces its visit, so Back never returns to it.
- A link is one visit. Chat enters the room the route names. Only the room's frame can tell where the
  message stands (`Room::landing_untaken`), so that frame has to be in sight: under a pointer the thread and the
  details stand beside it and stay until it tells; on the phone they cover it and close at once. It asks
  for the thread the message is in (`THREAD_OPEN` with `landing`, `Chat::landing_led_to_a_thread`) or
  tells chat it landed in the room (`LANDED`, `Chat::landing_taken`), and either rewrites that one
  visit. Until then the phone hears the visit named with its number too (`Chat::is_still_led`): a room is
  one screen there, and the window would take one named meanwhile for the room the link was pressed in.
  A page the reader opens themselves before that (`Chat::reader_opened_a_page_of_the_room`), or a place they
  go back to, ends the landing, and what comes of it later moves nothing. A route that names the
  thread its message is in, as Now's do and a saved message's (`message:<root>/<seq>`), opens that thread
  with the room (`Chat::open_the_thread_named`), so a phone draws the thread's page and never the room's before
  it. The room's frame has the last word on where the message stands: at once under a pointer, and on the phone, where
  that thread covers it, only when the room is in sight again. A route that names the room alone leaves
  both standing under a pointer too.
- Each visit has a number (`view::VisitNumber`), one more as a room is entered or a link moves the
  reader within it, in the place chat names and in what it hands its frames (`Given::visit`). It keeps two visits to one room
  or thread apart for the host, and tells conversations-view, which keeps where the reader stood at
  each, which one they are back at. On the phone a room or a thread is one screen, whichever message a
  link led to: the host hears it named without the number (`Stands::visit`), and a return stands at the
  visit it was left in. A place returned to lands nowhere again.
- Details (`ui/side.rs`, `ui/phone/details.rs`, `ui/channel_meta.rs`; `members.rs` reads who sits in
  the room a page at a time as they are scrolled, on a phone how many do (`MemberCounts`, with the policy on a line said once it is counted), and which
  of the people found to add sit there already (`InRoom`); a room chat answers it does not hold
  (`listed.rs`, `is_unheld`: a direct room before its first message, a link to nothing) is told apart
  from one still being read, and its details say so and list a direct room's two people). They are
  drawn once all that stands over the members is read or refused (`ui::notices::stand_still`: the
  offer to seal, what the reader hears, their agents by name); until then one line says they are read,
  so nothing moves down under a pointer. A link to
  nothing (`leads_nowhere`) has no conversation to draw, nothing to write in and no details to open:
  the room says there is nothing there and offers Browse channels in its place. A member's
  name opens their profile; on a phone the row does, or a sheet that also offers Remove. Sealing, which nobody
  can take back, is only asked for by a press: all that it does stands over the slide that does it
  (`ui/sealing.rs`). Rename,
  Archive and Remove stand only for whoever may change the room (`Chat::may_change_room`), and Add for
  whoever chat lets seat people, any account in an open channel (`Chat::may_add_members`), so none of them
  is a press the program only refuses. Whom to add is typed by name or account number and picked from
  those found, under the pane's field and in the phone's sheet (`Chat::seatable`). What was sent says it
  is on its way on the control it came from until the network answers (`Chat::pressed`, `Press`). People
  found and search results that go on past a page end in `design::show_more`, which says it reads and
  why the page did not come. A search hit says its words with each account it mentions by name
  (`Chat::hit_words`) and the room, page or task it is from, which the hit itself says (`search::said_in`). Search
  (`search.rs`), huddles (`huddles.rs`) and widgets (`widget/`, `ui/widget.rs`) are chat's panes, and the inbox
  (`inbox.rs`) is chat's head over a frame: the page of saved messages is that of whoever keeps what is said
  (`messaging_trait::link::SAVED`), told that chat says its title (`Given::titled`). A text widget reads its
  file as chat reads a message (`conversation::document`) and draws it with the markdown crate.

## By ear, by the keys and in a narrow pane

- `heard.rs` holds what is told: a room's row says its marks with its name (`row`), and what an act did,
  a refusal and what a search found are told once, over the whole view, in Browse, or in the side pane
  while it is a dialog over the room (`told`, `matched`).
- A pane beside the room slides in from the right as it opens and back out as it shuts, in the house's times, and
  turns back from where it is when it is opened or shut on its way (`ui/side.rs`, `open` and `shut`). Only the pane
  moves: the room gives way to it, and has its whole width again, at once, so its words wrap once. Its place is drawn
  whether it is open or not, since the app eases only what it drew before; shut, it lies past the view's right edge,
  with the thread's frame in it. Details and the widget's pane go from the state at once, and the app draws what they
  showed until they are out (`Motion::exit`). Nothing slides as a room comes or goes with its pane, as one pane takes
  the place of another (`Turns`), or where the pane is a dialog over a narrow room.
- Channel details and the widget's pane take the keyboard as they open and give it back as they close.
  So does a thread a press opens (`Chat::thread_takes_the_keys`): its pane at once and, where the
  press asked to write, its reply field as the frame draws it. As it closes the room's composer has it.
- When a side pane floats over the room, the desktop opens sheets inside that pane. This keeps the
  room policy in front of the details that opened it. A sheet stays under the same ids when it moves
  between the room and the pane, so resizing the window keeps the keyboard and the field's undo history.
- Escape closes the pane that has the keyboard, beside the room (`ui::connected`) as over it, unless
  something in it takes that key first: a menu, a find bar, picked messages. A draft stays.
- Both designs draw at the pane's own ladder (`window.ladder()`). Where it is `narrow` a name takes the
  lines it needs, a row's parts go under each other, and on a phone what stands over the messages and
  under them scrolls in its own share of the space **below** the title, not a share of the whole phone
  (`ui/phone/parts.rs`, `band`), so names that were not read, Join or Unarchive never push the
  conversation off it, nor are pushed off themselves. What was
  refused lies over the messages on both designs, takes no room and goes once it was read
  (`design::goes_line`, `design::goes_over_content`).
- A room is read and written in down to `ROOM_LEAST_W`: that is what a side pane leaves it, and what chat's
  own pane needs (`MIN_WINDOW_WIDTH`), so beside the app's sidebar it still fits a browser window over half
  a laptop's screen, Send and a dialog's Close with it. A pane told to need more is cut at the window's edge.

## The conversation in chat's frame
`Chat::frame` (`frame.rs`) embeds the screen of whoever fills `messaging`, called conversations-view here, at
`messaging_trait::link::path(place::in_thread(room, root), landing)` and hands it
`conversation::frame::Given`: the read entry, `fold`, the picked filter `tag`, the
`accessories` revision of a linked room, `inline` when chat itself is embedded inline, the room's `intro`,
`posts` when chat sends the room's posts (a DM or a sealed room), `whole` for a direct room,
whose threads are read with it at its foot, `followed_beside`, the thread beside the room while its
reader follows it there, and `rooms`, which moves as the list lands with rooms
other than the frame was told of (`Chat::settle_rooms_named`). A post in a room or a folder renamed
moves nothing: what a `#` offers is asked for as a person starts one (`ROOMS_OFFERED`). It hands
`full_width` too, where the reader set it for this kind of screen and the frame's words take their whole
width there. It answers each ask the
frame sends:
- `THREAD_OPEN`: `Below`, or `Opened` after opening the pane beside the room, its frame's address
  naming the reply the ask names; asked with `reply`, chat hands the thread's frame a new
  `Given { write }` (`Chat::write_at`), and the room's frame one as its reader closes the thread.
  The message the thread stands under comes with the ask as bytes chat reads nothing of
  (`Room::thread_root`), and goes to that thread's frame alone (`Given { root_row }`).
  With `landing` no press asked: the message a link named stands in that thread, and chat opens it
  only while that link is the one it still lands on. `Below` on a reply lets the picked tag go, as a
  link to a message does: the thread opens under its root, which may not carry that tag.
  Until either answer a phone's room page has no depth (`Nav::arriving`), so the thread takes its place
  and is not a second page slid over it.
- `LANDED` (told, never answered): the frame shows the landing its address named, or could not read
  it, so chat closes what stood over the room until then and drops the landing from that address, the room's (`Room::landing_untaken`) or the thread's beside it
  (`Room::thread_landing_untaken`), in `Chat::landing_taken`; any later seat of
  the frame opens where it stood, never at that landing again, and the same reply pressed again is
  a new address to land on. `Room::landing` stays
  where the route put the reader, for the read line (`read.rs`). An inline chat keeps its landing in
  the address, where it names the one post it shows, as tall as that is; one whose link names a room
  shows it at its newest, within the card.
- `ACCESSORIES`: what became of each post chat sent on to the linked network (`delivered.rs`),
  read with `queries::deliveries`: a mark beside the time, or in the face column of a row with
  no author, while it is on its way and once the other network took it, and a line under a post
  it refused. Beside the time a post the other network took names that network (`↗ tls`): chat's
  `DeliveredOver` answers the link each post's result came over, never the room's link now, and
  crosspond's `Link` what that network is called here, read once a link; a post told of before chat kept links wears the
  mark alone.
  Chat keeps what it read of each post until a block writes the room's link or its deliveries
  (`SentOn`), so a press and the room's other screen read nothing again, and the batch each
  screen (the room, the thread beside it) last asked.
- `ACCESSORY_ACT` (told, never answered): a press on a mark says under the post what the mark
  means, a press on a refused post's line opens its reason, a press on the line of a post that waits
  to be sealed stops it (`Posted::Refused`, so the frame offers it again), and a second press shuts either of the first two,
  only for the batch that screen shows; chat then moves `accessories`
  (`Chat::deliveries_moved`) and the frame asks again. Each room chat opens is handed a revision
  it never handed before.
- `SEALED_OPEN`: the sealed rows chat opens, with what opens their files. A page whose posts this device all opened before is
  answered from what it kept, with the room's seal unread; any other is held until the seal is
  read, and a seq past where the device has read has it read the room on in that same ask. A
  seq it does not open, or any seq of an open refused or of a seal that cannot be read, is
  answered none. What one reader's keys opened is never answered to the next: the page is read again
  as theirs. `seal` moves each time a room's seal is read again (`Chat::seal_landed`), so the
  frame asks for those seqs again; a refused open moves nothing, and waits for the seal's next read.
- `POST`: chat opens a DM first and sends through its seal or the person's (`posting.rs`). A post
  that cannot be sealed yet stays held until the room seals, and its line in `ACCESSORIES` says under
  it what it waits for. It never goes out unsealed: held for someone whose card then says they are an
  agent, it is refused. Only for a room read as open does chat answer `Yours`; where it hasn't read
  whether the room is sealed (no account is told, say), the post waits until it has. Asked again while
  it waits, the two asks are one post and get one answer. The posts of one room go one after another
  (`frame::Line`): the first two lines to somebody new would else overtake each other while the room is
  being sealed, and stand the wrong way round for both. Where a newer version of chat takes this one's
  place, `Given { start }` says so, and the frame hands it what was left unanswered. A file is refused
  at once, held or not.
- `ROOMS`: every listed channel but direct rooms, with its link, the workspace folder filing it as
  its group (else Channels), and offered unless a program made it or it is archived
  (`Chat::named_rooms`), as chat holds them now. The frame names a room's link by it.
- `ROOMS_OFFERED`: the same rooms for the menu a `#` opens, the ones last spoken in first. Where each
  is filed and when it was last spoken in are read as it is asked, and it is answered once both
  landed (`offered.rs`), so the menu never changes order under the reader. A chat from before it
  answers nothing that decodes, and the frame offers what `ROOMS` answered.
- `SHOWN` (a tell): informational only. Chat does not return it to the host.
- `THREAD_FOLLOWED` (a tell): whether the reader of the thread beside the room reads each reply as it
  comes. Chat keeps it with that thread (`Room::thread_followed`) until another stands there or none,
  and hands the room's frame its root (`Given { followed_beside }`), which then lights no dot for it.

## Chat in another program's screen
A view that shows a room beside a thing of its own, as Email does beside a mail, embeds chat and hands it
`view::Given { titled }` where it draws the room's name. Chat then draws no title on either design and keeps what
stands under one: how the room is encrypted, with who can read it, and why its agent doesn't answer.

An ask of the room's frame that chat has no answer for goes to that view as it is, and what it answers, whenever that
comes, is the frame's answer (`Chat::embedder_asked`): so a view may have something for the conversation it opened that
chat knows nothing of, as Email has the mail its reader shows an agent (conversations' README, A text for what is
written there). In a pane of its own nobody hears such an ask, and the frame is answered with nothing.

## Channel description and agent instructions
Channel details show Description separately from Agent instructions on desktop and phone,
even when empty. Readers see both values. Whoever the existing channel policy admits sees each
in the one field it is written in, and saves it there: a field saved empty clears it. Both editors
accept multiple lines. Description writes the
`description` metadata key; Agent instructions uses the canonical `rules` key and preserves
its inline text or files path. File-backed instructions display their resolved content.
Changes reach harness agents before the next eligible input from that room, not as an
immediate broadcast to idle or off agents. Guidance is delivered, not enforced.

What someone is writing in either is kept in the device's store until it is saved or blanked, a
record a room and text (`unsaved.rs`, over the view crate's `Records`), so it is there when the
details are next opened, in another pane or after the app was closed. The text it was written over is
kept in a record of its own beside it.

A save goes once, over that text (`SetChannelMetaOver`, `channel_meta.rs`): what someone else changed
in it since is chat's to put beside it (its README, A room's texts), and the field shows what then
stands, whichever comes first, the save's answer or the room's news. A field saved empty goes over
that text too, so what someone put in since stays. A field nobody wrote in follows the room, and so does its
name in Rename.

## Sealed rooms
A direct room between two people, or a members-only channel of people, can be sealed: conversations keeps only MLS (RFC 9420) messages, and plaintext exists only on its readers' devices (`sealing.rs`, on the device side in `crates/lib/encryption/mls-view` and its member in `crates/lib/encryption/mls-member` over the vendored openmls). A room's readers are a DM's two people, or a channel's owner and seated accounts (`Channel`, `Members`), read fresh each time what a sealed room owes is read, as it is committed in and as it is sealed. The protocol, which any client keeps: [conversations' README](../../conversations/README.md#a-sealed-rooms-protocol). This view keeps it over `crates/app/chat/sealed`, `crates/app/conversations/sealed` and `crates/lib/encryption/devices-sealed`, as the command `ducktape-sealed` does; what follows is what the app has of its own.
- **This device.** One MLS member per device, which the app host holds for chat in chat's own
  store and opens in a turn chat asks for (`key.mls`, `key.mls_turn`; `member.rs`, on
  `mls_keys::Hosted`), in place of the view keeping one. An app that holds no member refuses
  `key.mls`, and nothing seals there.
- **What a room's first message waits for.** `chat_sealed::read_room` asks for the group and for what was
  posted past the point this device read to, side by side, so a room opens in one round to the node; only where
  the group moved past those posts meanwhile are they asked for once more. What no message needs to open takes
  several rounds in a row, so it is read after that (`chat_sealed::beside`): what the group owes (its readers, their
  keys and entries, who may still let this device in), which a header, a commit or a new start goes by, and in a
  room between two networks how far the other one's keys are. A message held there is sent again each time that
  answer moves, since it moves nothing else of the room. The room's seat on this device names its network by the app's
  session and asks the node for none of it.
- **Several windows.** Every open chat view passes over the one member its app holds, so a pass first
  only reads what it owes the account; one that owes an op takes the store's turn `account/pass`, which
  every window shares, and passes again, so windows that see one change at once send each op once
  (`Local::may_write` stands before every op by which a device keeps its account). The archives a
  device kept are sent in a pass and beside each seal a view reads, so they have a turn of their own,
  `mls/archives/sending`; the list of them is read inside it, and all of it goes out at once, since a
  device that waits for them waits for the last. A room's group has a turn of its own
  too, `mls/group/<room>`: a window that seals a room, commits in it or starts it again holds it from
  the read of the group until what it sent is read on, since the member keeps one commit on its way a
  room, and a second one would leave the first to land as one this device can't follow. Turns are taken
  in one order: the pass, then either the archives or a room's group and never both, then the member.
  Taken the other way round, two windows wait on each other for good. A keeper call that fails is an
  error, never a reason to found a device group.
- **Device entry.** As the session opens, and each time the rows it stands on change, the view runs one pass (`sealing::keep_account`, the same one opening a sealed room and sending run). It first compares this device's chat entry in identity with the keys its member holds and publishes the entry when it is missing or another (`PublishDeviceEntry`, the frame's own signature being the device's, so nothing is pressed). A pass nobody pressed for puts it there once while the view runs: two apps on one signing key would otherwise take it from each other without end, so after that a press takes it back. Then it keeps 8 one-time KeyPackages and a last-resort one offered (`PublishKeyPackages`), 8 more whenever conversations offers only its last resort. How the pass ended is one state (`sealing::Entering`). `Taken` is that this device's own place is another app's on the same key, as on a copied computer, and only a press takes it back. And a refusal is said in the header of a room this device is not in and at the send it stopped.
- **One leaf per account.** Once this device keeps its device group, it moves the account to one leaf in every room (`conversations_sealed::keep_account`): every device of the account opens the account leaf's Welcome, reads and posts at once, with no other device of the account running. A room's commit and its owed state read the room's plan from `conversations_sealed::room_plan`, so a moved account counts as its account leaf: a device holding its own device leaf there adds the account leaf, joins it and then removes its old leaf (while the account leaf does not open to it, it goes on by its own), and a device that joined the account leaf by a Welcome commits once for it before it posts. A post from the account leaf goes as `PostAccountMls` and is confirmed once the chain applied it; refused, it stays unconfirmed. When a device of the account is removed, the account key is retired and a device of the account rotates its leaf in each room it reads (`RoomPlan::rotate`). An account with a device on an older app keeps one leaf per device. The protocol: [Account leaves](../../conversations/README.md#account-leaves).
- **Seal, by default.** chat's `SealedOnly` says whether a direct room, here or with someone of another network, takes sealed posts alone. `chat_sealed::read_room` asks it as it reads a room nothing was sealed in yet, and the header, a send and the sealing all go by that answer, never by the room's id or the other one's face. A direct room between two people seals itself for the first post that goes once both people have chat entries, and opening it sends nothing: the room may not be there yet, since its first post makes it too. `chat_sealed::send` then sends `SealGroup` from this device and a `Commit` adding every other device of both people that has a KeyPackage, with its Welcome, as one act before the post, so of two people who write first at once one seals the room and the other's post goes in it. A post held until the other person had a device goes that way as soon as the room reads as sealable. While chat is reading the seal, the header says nothing about it. If chat says the room takes plain posts, the header warns that anyone who reads the network can read the conversation. Only when identity says the peer is an agent does the header add that what the agent reads may go to its model provider, regardless of where the agent runs. A link can still open a room with a computer or a program. A DM with an agent has no group: it goes by a key of its own (With an agent, below), or by none where nothing here answers what is encrypted.
- **Someone of another network.** A direct room with them seals for its first post too, so nothing is told their network before something is said. `conversations_sealed::reach` says what a post to them waits for, and the header says it too while their network has not answered or cannot seal. Over a closed link a post is refused, since it may never open again. The room then has two groups, ours and the copy of theirs, read one after the other as the room is read. The protocol: [A person of another network](../../conversations/README.md#a-person-of-another-network).
- **With an agent.** A direct room with an agent is encrypted from its first post on, under a key that the
  person's own devices make and that nobody else has (the programs `encryption` and `chat`); the agent hears
  it through this app, which tells the computer that answers what was said (model's view). `chat_sealed::talk`
  identifies the other account in the room and its address. `conversations_sealed::talk`, as for a quickchat,
  reads how the agent stands there (`SealedTalk` of the trait `sealed-talk`), opens whole messages and encrypts
  a post. Where nobody answers what is encrypted, as on a network without `encryption`, the read is null, the
  room stays as it is and the line over it says that it is not encrypted. Nothing opens an old room anew: the
  line says that what stands there is open to all and the next message is not. A post asks how the agent stands
  as it goes, never what was read before, so none leaves in the open by an old read. One that finds no key waits
  under its line until this person's devices have made one, and chat has `CreateDmChannel` sent again where the
  room has none coming. The line, the details (Who can read this, Notes, both `ui/seal.rs`) and their presses Ask
  again and Clear notes go by that one read, which `talk.rs` follows for the open room. The room's frame asks
  chat how its next post leaves (`NEXT_POST`), and again as `Given::seal` moves, so nothing leaves before that is
  known and the first post's files go up encrypted; and it asks for the key an answer being written is heard by
  (`HEARD_KEY`). Both stand in `conversations_sealed::frame`. A message, the agent's
  notes and the reason it gave no answer stay shut under a key this device lacks, and are read again as the key
  comes. The line says that a key is lacked, unless the newest message has no answer: it says that first. `answers.rs` is what other programs' code on the
  device has of these keys: the one that fills the role `harness-provider` is let in with no card to a room whose
  other one is an agent, by what identity says, since it is the one that tells the computer. Any other, and
  that one for a room of two people, asks the person each time.
- **Sealing a channel.** A members-only channel seals only by hand: its details (desktop pane and phone page) offer Seal this channel while everyone seated in it is a person, this account is one of them and this device's entry is live; the others need no device yet. Only the open details ask that (`Details::sealable`), this device's entry first and then who is seated: an unsealed room of more than two reads nobody as it opens. A sealed channel's details say its messages are sealed and its name, description and rules stay public. An owner who left reads it no more. A reader seated later is added by whichever reader's device posts there next.
- **Opening.** conversations-view asks chat for a sealed room's rows (`SEALED_OPEN`) and chat
  opens them with the room's seal (`chat_sealed::shown`): a device that is a leaf but holds no group
  yet joins by the Welcome of the commit that added it, then reads on past where it stopped,
  applying each `Commits` entry before the posts of the next epoch. What it opens is kept, sealed
  like the state, at `mls/post/<room>/<seq>`, since MLS uses each message key once; what it sent
  is kept at `mls/sent/<room>/<message id>`. A row this device does not open is answered none,
  whether it was posted before the device joined and no archive opens it yet, or its epoch is not
  read yet; the view says so in its own words and asks for it again as the seal is read again. Rows of a room sealed before MLS open from `Sealed` with this device's `Wraps`.
- **Starting again.** While this device has not joined a sealed room, the room's header says a
  message joins it (`ui::room::seal_line`, on a desktop and a phone); once it reads the room the
  header says nothing of the seal. That the room is encrypted is said by the lock beside every message that
  is and by "Encryption details" in a message's menu, both conversations-view's. A send there reads the group
  again and, still outside it, starts the room again (`RestartGroup` with the commit that adds every
  other reader) and posts. Where no seat in the group stands (`Lost::NoSeat`) a room that is only
  opened starts by itself, once for each group while the view runs. Where the account's own does and
  this device cannot read by it (`Lost::OwnSeat`), an app on a copy of this computer may read there, so
  opening the room starts it again once (`Seals::pressed`), and while it stays closed the header says
  that a message opens it here. The protocol:
  [Starting again](../../conversations/README.md#starting-again).
- **Posting.** conversations-view hands chat each post of a room it posts in (`Given::posts`,
  `POST`), and refuses an edit in a sealed room itself. A post with nothing to seal, in a direct room with an agent,
  chat hands back once the room stands (`Posted::Yours`), and the frame sends it as any other. chat commits when the room is Behind (a key
  or a device entry of one of its readers left in identity, counted there in the block it left)
  or owes its first commit, and sends `PostMls`, or `PostMlsFiles` where the post attaches files: an application
  message whose plaintext is conversations' `SealedPost { message_id, said }`, which says what opens each file.
  conversations-view put the files locked and hands chat their keys with the post, so one that has any is refused
  wherever it would go unsealed. `Given::files` says whether the room takes them, which one with someone of another
  network does not. A post to a DM with a person is never sent plain: an unsealed room is sealed first.
  When it cannot be sealed yet (the other person has no chat entry, their network has not answered or
  cannot seal, or this device's entry isn't live) the post stays held, a line under it says why, and it
  goes by itself as the room's seal is read again: chat follows the seal of the open room and of each
  room a post is held for, whichever is open. chat keeps it sealed in this device's store, under its
  writer's account, until it lands, is refused or is stopped (`waiting.rs`), and takes up what the app
  closed on as this device enters that account. A post held waits while no account is told, and once
  another account or another network is here it goes no more until its writer is back: it goes as its
  writer or not at all. conversations-view keeps it too, to show it in its room, and hands it over
  again when that opens.
- **Recovering.** A Welcome that doesn't open on this device, or a commit it cannot hear, is recovered by the account's leaf (`mls_view::Program::recover`): this device adopts the newest state of the room another device of the account archived and reads on from it. A device outside its account's device group enters it as its person opens a room that reads as sealed, from the list, a link, search or the inbox (`Seals::opened`), or sends in one, with no other device awake; choosing an unsealed room never does. A send waits for that pass before it posts, goes on by this device's own leaf when the pass was refused, and says why the pass was refused when the post was too.
- **Device group.** The account's device group, its MLS key and the secrets its devices share are identity's (`FoundDeviceGroup`, `CommitDeviceGroup`, `SetAccountMlsKey`, `ShareSecret`); chat reads them again when identity writes this account's group, a KeyPackage, a departure, a recovery key or an earlier generation's archive key another device shared (`conversations_sealed::kept_by`, followed by `sealing.rs`'s `follow_device`). Each time it keeps the group it also moves the account's seats that stand on an earlier account key and reads again the rooms this device is not in and the one in view, so older posts that were closed open with nothing else happening in the room. It also seals the account's archive key of the epoch it stands at to each recovery key that waits for it (devices-sealed's `recovery`), so a person who lost every device reads the account's old messages with their recovery words alone; chat's notifier does all of this but the seats and the rooms with no view of Chat open (`devices_sealed::Devices`), where another device of the account shares the group, or one taken off the account is in it still. An app that does not know the op would ask its person to approve each seal, so Chat seals only where the app says it signs them (`Hosted::signs_recovery_seals`), and leaves it to the account's other devices else. As the words are typed on a new device, the app opens each program's row and leaves the opened keys to that program's view in its secret store (`mls_view::recovery`).

## Read places

The centre keeps how far this person read: what they read on this device, joined with what their
other devices told (`crates/app/conversations/view/README.md`, "One read for every device").
Conversations reports rows that enter view
(`host.shown`), separately for each timeline and thread. A thread beside the room reports the
same way. A direct room is read whole, threads included, when the last main row appears at the foot;
what of it never came into view is told as unseen, so its notices stay.
Chat names the place the pane shows (`host.showing`: the room, or the room and the root of the
thread beside it) whether or not the pane is on screen, and the app reopens the pane there;
naming a place does not read its contents.

Where a room this device never read begins is the notifier's to say (`notifier/origins.rs`), which
runs whether or not a pane is open: as rooms are first listed it asks `host.read_parts` which of them
were read or begun, and tells `host.start_read_display` the newest message of the rest. The centre
keeps only the first origin, distinct from a read. The pane follows `host.read_parts` for the open
room alone (`read.rs`) and freezes the divider on entry, not on each update. Existing read positions, including
an older common lower bound, stand. A display origin can suppress an old activity mark, never an
outstanding notification. `host.notice_counts` alone supplies room marks, their numbers and the
rooms counted in closed folders, and counts no notice of a message the room is read past. A new
message without a notification does not light a room.
`Heads` includes replies: it supplies the initial display boundary, not an unread test against a
timeline cursor. Clearing a notice does not advance that cursor.

On earlier hosts the pane follows `host.read_places` and joins the returned cursors in memory, and a
room never read opens with no divider. Only the notifier's migration of `read-places/<signer>` and
`reads/<signer>` sends positions from Chat; it removes those keys after carrying them. No room begins
before that import, so a late common lower bound is not hidden by a newer display origin. Switching
readers cancels the import.
The former visible-room head is not a read and is not imported.

Chat's manifest takes `chat/room` (`View::TAKES`), so the app opens a link to what is said in a chat
room here rather than in the screen of the program that keeps it. It arrives as `manifest::Taken`'s route, which
`links::route_target` reads (`Taken::of_taken`): from a level-71 app the kind `room:`, then the
room's id, then any anchor parts as `kind:id`, then the message's seq. A room opens at that
message, and a reply's seq opens the thread it is in, on it.

## Tests
`src/tests/` drives the view against the SDK's fake host. `src/tests/mod.rs` `configure` answers
chat (`chat_reply`: three rooms, a roster of one person, 7, their agent reviewer 8, forge 9 and ada 10),
identity, ownership with no records, a host that signs no device statement and holds no member,
and every frame answer; `opened()` seats 7 and opens #general. `src/tests/frame.rs` plays the
frame's asks (`simulate_frame_ask`) and reads chat's answers and the `Given` it hands. Every
unhandled ask panics, so a new query needs an arm there. `src/tests/seeded.rs` reads a room off the fake
node and opens its frame. The conversation itself is tested in conversations-view.

## The notifier

`notifier.rs` is chat's NOTIFIER, which the host runs once per network whether or not a chat pane
is open. It posts no notices. A notice about a message meant for the reader (a direct message, a
mention, a reply in a thread they are in, or a room set to All) is sidebar's: it comes from the
reader's notifications, which whoever keeps the conversations tells of as each message is posted
(`crates/app/sidebar/view`, `notifier.rs`), and names the sender and the message's first line; a
message with no readable text (a sealed one) shows the sender and why it reached the reader. The
notifier keeps the rooms as their standing questions answer them, and the names of those its direct
rooms are with, asked again only when that set moves, and from them answers an older sidebar's `notify.lists`,
`notify.folder_lists` and `notify.titles` (`notifier/lists.rs`): the session account's seated
rooms (`listed.rs`, as the view holds them) in chat's order, then its direct rooms newest first, as one level with no folders, since
where a room sits is the workspace's (`ducktape-industries/hierarchy`). It answers `notify.endings`
from the same rooms, and from `RoomsOf` for those the list leaves out: an ask is told every asked room whose
channel row is archived, with each of its threads (`notify.ended`), again each time that set moves, so the
sidebar lets their rows go and has them again once the room is unarchived. A room `RoomsOf` has not
answered, or was refused, is told neither untitled nor going on: its ask waits for it. A newer sidebar asks chat itself
(`LinkThings` and `LinksListed`, `crates/app/chat/README.md`). The notifier also says where
a room this device never read begins (Read places, above), and keeps this device among its account's others, so
that a new one reads the sealed rooms with Chat closed on the older one (Device group, above).

The level the reader chooses for a room in its details (All, Mentions or Off) is kept by whoever keeps the
conversations: `choices.rs` reads it as the trait's `Hearers` and sets it as its `Hear`, and whom a message reaches
follows it there. A level picked there, and what the reader's agents hear, shows from the press until a read begun after it
landed has answered, and goes back at once where it was refused (`choosing.rs`).

