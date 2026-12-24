# view-wire

The wire between the host and a view: the nodes a view draws and the events it hears, every method
it may ask (`view_wire::methods`), and every code the host refuses one with (`methods::refusal`).
The runtime a view is written against is [`crates/sdk/view`](../view/README.md). The palette, and how
keys, bytes and accounts read to a person (`short_hex`, `fingerprint`, `preview`, an account's `badge`
and `note`), are [`crates/sdk/design`](../design/README.md)'s.

At wire level 96 (`SOUND_LEVEL`) a view can keep a voice, on a device whose `host.methods` lists
`mic/Take` (`Hosted::records_takes`). A `Node::Microphone` told
`MicCommand::Take`, in a frame a press or key brought, records until `MicCommand::Keep`; the host
writes the sound itself, as an Ogg Opus file at 32 kbit/s, and hands it over in
`MediaState.taken`: a `Picked` file, which the view puts on the network, reads and releases as it
does one the person picked, and its length. `MicCommand::Stop`, or the piece leaving the tree,
throws the take away; a microphone that goes away or fails keeps it. A take is as long as the
person makes it. While one goes on the host tells `on_level` how loud it is and how long the take is
by then (`Event::Level`), ten times a second at most and fewer when the window is busy, so a view
reads the length from there and never counts levels. The view draws the voice and stores that
drawing beside the file, and whoever reads the file later decodes nothing to draw it. A piece that
takes or hears a level needs the `recording` capability beside `microphone`: a take is the one sound
of the microphone a view can read, and a view with `microphone` alone gets none. Whether a person
speaks is told to any piece, a microphone's or a remote voice's (`MediaState.speaking`): the level
held over the host's threshold, with the host's hysteresis.
A `Node::Sound` plays a sound file (Ogg Opus with WAV, FLAC, Ogg Vorbis and MP3) while it is
placed, held where it is while `paused`, and says where it is in `MediaState.at_ms` as it begins,
at each second of it, as it is held and at its end: a view moves its picture from one to the next
and keeps no clock. A host that plays one lists the node (`Hosted::draws(NodeKind::Sound)`).
`sound.play` stays as it is, for a sound nobody pauses.

At wire level 96 (`DRAWN_TOKEN_LEVEL`) a `Node::Field` can have children: the child at the place of
an id in `drawn_tokens` is drawn wherever a token of that id stands in the text, in place of its
words, as gpui-kit's own `Textarea::token` draws one. The text, the caret and every edit stay the
host's; what is drawn gives the line its width and takes no press. A field with more ids than
children, or fewer, is refused. A host below it holds no children of a field, and a patch to one
would be lost, so a view gives them only to a host at that level (`Hosted::draws_field_tokens`).

At wire level 94 a phone puts its own controls in the title row a view marks
(`Interactivity.title_row`), in place of floating them over the view. The mark says one thing:
whether the row leads with the view's own Back. The host gives the row the right padding it has
on the left, adds its `···` after the row's last child and, where the row has no Back of its own,
its `←` before the first; that Back is the phone's own, so it goes back inside the view where the
root hears `on_back` and leaves it otherwise. Only the first marked row of the view a phone shows
gets them: a second pane's row, a row in an embedded frame and every row on a host with no
controls to add are only padded. A view whose tree marks none (a web page, a game, a view built
before this level) is drawn under a row of the host's own, with the program's name. A host before
`TITLE_ROW_LEVEL` skips the mark and floats its controls at the top right, over the right padding
a view keeps in the row for it, so a view sends the same row to both and asks for no level.

At wire level 99 a title row can go up into the bar a phone keeps over its main view, as iOS's large
titles do. The row says so (`TitleRow.rises`) and is the first child of a container with an id that
scrolls down. Where the host keeps such a bar, the view fills the screen under it too, and the row is
as tall as the bar and stands right below it until the page scrolls. Then it goes up with the page
into the bar and stays there: what the row leads with goes across to where the bar's title starts,
its heading shrinks to the size of one, the bar's own words give way, and what the row ends with
keeps its place across. All of it follows how far the scroller stands from its start and nothing
else, and a scroll a finger lets go of with the row between the two goes on to one of them. A sheet
or a modal of the view stands below the bar, and holds the row in it while it is open. A view whose
pages move over one another gives each of them such a row, or none: the host lays the bar out by the
page on top. A host that keeps no bar over the view, and one before this level, scrolls the row away
with the page.

At wire level 88 a container can say how it moves, in `Interactivity.motion` (a host skips the
motion of an image, an svg or a list, which moves in a container around it): as it enters the
tree (`enter`), as it leaves it (`exit`), as its look changes from one frame to the next
(`change`), while it is pressed (`press`), over and over while it is shown (`repeat`), and as
its place in the layout moves (`layout`). A leg names a pose (a style entry it starts from or
goes to, a scale, a turn, an offset in pixels) and a timing: a duration, a delay, and a curve,
which is a cubic Bezier, a spring's damping ratio over the duration, or a number of steps, and
linear when it names none. The host plays it with its toolkit's native animation, and the view
never waits on it: the view's state is already the new one when the motion starts, and a node
that leaves is drawn by the host as a ghost that takes no input and that the view never hears
of, unless it stood hidden or out of sight: what nobody saw leaves nothing. Every value of a style that has an in-between is interpolated, and one that has none
switches at the end. A motion that begins before another of its node has ended starts from where
the node is drawn, and a slide (`layout`) goes on beside the others, each in its own time. A
`repeat` stands for as long as what it tells of, so it costs no render: a host plays it in its
scene, over the pane it last drew, and never lays the pane out or draws it again for it. So a
repeat's pose changes only what paints: opacity, a solid colour the node
itself sets (its background, border or text), a scale, a turn, an offset, and a left or top in
fractions of the parent on a node whose own side is one too. What moves is that colour, wherever
the node and what it holds paint it: words that inherit it, and a child that sets the same one.
So a colour the node leaves unset or fully transparent gives the host nothing to move, and two of
the node's own colours that start alike must end alike. A repeat outside this, a gradient or a left
or top in pixels among them (an offset says that), rests: the node is drawn still, in its own style.
Every repeat goes round on one clock of the host's, so marks that repeat alike move together
whenever each appeared, one that appears joins the round under way, and a repeat's delay is not a
wait before its first round but how far behind that clock it stands. `exit` and `layout` follow a node across frames by its id,
so they play only for a node that has one, and for what the view changed: a page, a sheet or a pane
the host moves or resizes whole takes along what stands in it, and neither plays for that. A node at
the same place in the tree is the same node, with a name or without. A node that leaves one place in the tree and stands in
another is followed by a name of the view's own, `shared`: the host takes the node carrying the name now
for the one that carried it in the frame it drew last, wherever the two stand (another row of a list, a
layer over the pane), and `goes` moves it from the box it had to the one it has, or `layout` where it
says no `goes`. The two differ in where the node stands: `layout` slides it as well when it is laid
elsewhere in the same place in the tree, and a node with `goes` alone moves with what holds it then, as
the name in a row does when the row moves down its list. What it holds goes
with it: a node in it with an id neither enters nor leaves nor slides by itself, and a change of look on
its way goes on. It grows with its box,
all of it as one picture, corners and words with it, and is cut to the box where the two shapes differ,
never stretched. Turned back on its way it goes on from where it is drawn. A list draws,
of the rows a frame holds, those in sight alone. So a node that goes to a row the frame holds out of
sight in the same list leaves past the edge that row lies beyond, and one that comes from such a row
comes in over that edge, both in the timing its name takes (`goes`, or `layout`). A row the view does not send is in no frame and gives
no edge. Without one, a node that goes out of sight leaves by its own `exit` and one that comes from
there enters. A name two nodes carry in one frame names
neither: each enters, leaves and moves as itself. A node that leaves with an `exit` of its own is drawn
leaving without the named node it held, where that one goes on elsewhere, and keeps its room. A host
that does not know `shared` lets the node leave the one place and enter the other. A node that holds
one line of words says so with `line`: it grows as its box grows tall and starts where the box starts,
so a name cut short in one place and whole in the other keeps its letters where they are read. A node
says `over` where nothing may cover or cut it on its way: it is drawn over the whole window, past the
edges of what holds it, until it has come, and then stands where it is laid, cut as that cuts it. A name
that two pages of one view hold (a row, and the head of the page it opens) goes from the one to the
other over both, and the pages fade instead of sliding; a page drawn off by a finger slides with
everything it holds.

`height` eases how tall a container stands when what it holds changes. The host draws it in a frame of
the height reached so far and cuts what is past the frame, so nothing in it is squeezed and what stands
below it moves with it. One that also has an `enter` opens from nothing the first time it is drawn. One
that holds nothing has no height, and shows what it held, inert, until it has closed; filled again on
its way it opens from where it is. The node has an id, and is as tall as its content and never as its
parent. One that holds another on its way goes with it. A `height` with no duration is applied at once
and remembered, so the node can later close from it.

`scrolled` gives a node's look to a scroller's place: at the scroller's top the node has its own look,
`over` pixels further it has the pose, and between the two it stands where the finger holds it. `of` names
the scroller by its id, the nearest to the node of those that carry it, or none for the scroller the node
stands in; no `over` is the scroller's whole way. Where that scroller is not on the screen, or not laid
yet, it counts as standing at its top, so a page with nothing to scroll looks as one that has not been
scrolled. With `leaves` it is the other way round: the pose is
the look at the top and the node's own is the one it comes to, so a host that does not know `scrolled`
rests on the end that is right without it. The node has an id and gives the look it eases no `change`.
This is no animation: it takes no time, comes back as the scroller does, and is the same under Reduce
Motion.

`ripple` is the mark of a press: the pose's background spreads over the node from where it
was pressed, within the node's corners and under what it holds, and fades; its timing is the whole mark.
It plays only on a node that takes a click. Of the nodes a press falls on, the innermost that takes a
click has the press, with a ripple or without one, so a plain button, a link or an embedded view in a
row that ripples leaves the row still.
`dust` plays in place of `exit` in a host that knows it: the node is wiped away from its left edge in the
timing, and what it was drawn with rises off it as dots, which fade about as long again after the wipe.
It plays only where what held the node stays, so a row scrolled out of a list and a screen that is left
go without it. `later` keeps `enter` the same way: the node comes in only where what holds it was drawn
before it, so a mark that turns as it changes stands still when a screen first shows it or a list
scrolls to it.

Under the system's Reduce Motion a host draws each leg's end at
once and a repeating node still; the delay of an `exit` is still waited out, since it is how long what
left is there to be read. Every struct under `motion` is sparse: a host before level 88
skips it and draws the node as it always did, and a trigger or curve a later build adds is
skipped the same way.

At wire level 97 a node's motion can have a `light` go over the words it holds itself (its
`Text` children, not what stands deeper): from before their start to past their end, once each
round of its timing, over all their lines at once. The words are drawn at `rest` of their opacity
where the light is not and whole at its middle, and it has faded out `reach` pixels from there.
The curve's `steps` say how many places a round has, evenly apart, and between two of them the
window sleeps. A light is a `repeat` in every other way: on the host's one clock, in its scene
with no render, nothing at all while the words are out of sight, and under Reduce Motion the
words whole and still. A host that draws the light leaves the node's `repeat` alone, so a view
sends in it what a host before this level is to play instead.

At wire level 97 the modal of a `Node::Overlay` that fills it can say it is the whole screen
(`Interactivity.full_bleed`): a phone takes the node on to the edges of its screen, under the
clock and the bar at the bottom, and pads it by what it went over, so what it holds in its flow
stands where it did and only its ground, and what it places absolutely, reaches the edges. The
clock is white over it while `dark` says so. It covers the title row, and the phone's controls in
it, so the view draws its own way out and hears `on_back`. Where the view's pane is not the screen
(a desktop, the web, the view a phone keeps between its header and its tabs) and on a host before
this level the modal fills the view's layer, as any other.

At the same level `file.shrink` answers the picture the blobs it names hold, in order, made as
small as the view asks: a grid of `columns` by `rows` is laid over it as the host decodes it to draw
it, and each cell comes back as its mean colour, row by row from the top, as red, green, blue and how
much of it shows. A pixel counts in the colour by how much of it shows. What the cells are for is
the view's own: one that sets a picture on a ground of its colours asks for one by two.
`malformed_request` says the blobs hold no picture the host can decode, or that the grid has no cell
or more of them, one way or the other, than the picture has pixels.

At wire level 102 a node can follow how loud a voice is (`Interactivity.motion.voice`): a live
track that a microphone or a remote voice of the same frame publishes or plays, and the pose the
node reaches when that voice is as loud as it can be. While `MediaState::speaking` would say the
person speaks, the host holds the node as far between its own look and that pose as the voice is
loud, from nothing at the level where speech is heard to all of it at full scale; else the node
stands in its own look, and so it does under Reduce Motion, for a track no piece of the frame
carries and on a host before this level. The view hears of none of it, since a level moves faster
than a view should draw. It plays as a `repeat` does, in the host's scene, so its pose changes
only what a repeat's may. A node that has a `voice` plays no `enter`, `change`, `press`, `repeat`,
`layout` or `goes`; `scrolled`, `height` and `ripple` play beside it, and it leaves by its `exit`.
`MediaState::picture` says how large a picture a camera, a screen or a remote picture drew last,
in the picture's own pixels, so a view can lay something over a place in a picture that is fitted
into its box.

At wire level 83 an embedder can mark a `Node::Embed` as `body`: this frame
is part of its own screen, not a link preview. A preview can show its body
at the link nesting limit; that does not let it unfold more links. A chain
of body frames cannot return to a program already composing that screen.
Older hosts ignore the hint and older frames default to previews.

At wire level 84 the host keeps one history for each window, across every view in it, and a
view takes part with two methods. `host.navigate` says the view's step: `Visit(place)` when it
shows a place, `Replace(place)` when the place it showed is gone or it stepped up from it, and
`Back` to return to the visit before this one, in whichever view that was. On a `Replace` the
host looks through the view's unbroken run of visits in the window: where the view named
`place` earlier there, the host returns to that visit and drops every visit made after it,
however many; otherwise it rewrites the current visit. Either way Back never returns to the
place left. A place is bytes only the view that names it reads, and the empty place is the
view's root, where a view that has named no place stands; the host never reads one. `host.return` is the subscription the host answers `Back` on: each item
is a place this view named, to show again. `Back` needs a press or key (`needs_gesture`), as
`link.open` does. With the place, and on a `Replace` that returns to an earlier visit, a host may
stand the page's scrollers where they stood as that visit was left, unless the reader or the view's
own command scrolls them first; a view draws the same page either way. A host before this level answers both `unknown_request`: there a view steps
back inside itself only.

At wire level 101 the host tells a view whether the window holds a visit before the one the view
stands in, `host.before`: an item at subscribe and one per change. The history is the host's, and
which page lies under which is the view's, so each says its own half of what Back does: with a
visit before, Back returns there; with none (the program opened from the phone's home, by its icon
or by a notice), there is nowhere to return to and the view leaves each page for the one under it,
down to its root. A host before this level answers `unknown_request`, and a view that asked `Back`
with no visit before is returned to its root.

At wire level 87 the host tells a view the reader's languages, `Event::Locale`: BCP 47 tags,
most wanted first, ahead of the first tick and on every change, as it tells the UTC offset. The
host owns the fact (the OS's languages, or the one its reader chose); a view reads it through
the SDK's `Window::language`, which matches the tags against the languages the view offers in
one place, `locale::pick` (core's `abi::locale`), which a host's own words, a node's, a program's
and a page a node serves to a browser pick by too: the same tag first, else the same language, in
the reader's order. A view a host never told, a host before this level, or a reader's languages the
view does not offer: the view reads as it was written. A view before this level is never sent it.

At wire level 100 the host tells a view whether it draws the view's pane, `Event::Drawn`: on every
change, ahead of the tick's other events, and with the first tick of a view that opens in a pane the
host does not draw. The host owns the fact. It says `false` only where nothing of the pane is painted,
and it goes on ticking the view, sending it every answer and doing what it asks. An undrawn view sends
its first tree, and its tree whole on `Resync`; its other frames carry no tree and no patch, and the
first frame after `drawn: true` carries what moved meanwhile. A command to a part of the tree (a
scroll, a selection) goes out with that frame; one that asks for the keys goes out at once, since the
host judges it by who holds them now. The fact is not `host.visible`, which says whether a person has
the view before them and is `false` for a pane painted in a window behind. A view never told is
drawn, and a view before this level is never sent it and draws always.

Wire level 85 carried `store.personal` and `store.scan`, which no published host answered;
level 86 withdraws them. The host carries no preference of any view: a view that shares
settings across its account's devices seals them into its program's personal Files folder
itself, with files-sealed's `settings`, over the generic `store`, `store.secret`,
`program.query`, `program.watch`, `op.put` and `op.submit` methods.

`chain.packed` lists every blob the connected node's pack holds, each with its kind, and
`op.catalog_put` puts one under the kind the view hands back with it (`CatalogCode::kind`),
so a press asks the node nothing it said before. It takes the place of `chain.pack`, which
no published host answered: a view built on that name sends no kind with what it puts, so a
host that listed the pack to it would have the node refuse the press.

`op.bulk` sends several ops as one frame of the seated key (the kernel's `$bulk`, from
protocol 3): they run in order and land all or none, a step's `fills` writing an earlier
step's whole output into its body first, and the person confirms every step on one card
where any needs one. It answers `Bulked`: every output, the refused step, or in doubt.
`bulk_fill` finds a fill's slot from the body encoded with the filled value as all 0x00
and all 0xFF bytes. A view sends one `op.bulk` for each act of a person's that takes more
than one op, never a chain of `op.submit`s that a refusal could leave half done. A network at an
earlier protocol runs no `$bulk` and refuses the frame whole, as the ask's own error and not a
`Bulked`: `unknown_program`, naming `$bulk`.

At level 81 the sidebar asks each program which of its items an address belongs to.
`slot.itemed` lists the programs whose notifier answers, an item at subscribe and one
per change. `slot.items_of` subscribes to one program's answer for some addresses, with
no pane of that program open. The host hands each ask to that program's notifier
(`notify.items_of`), which answers every asked address with its item (`notify.item_of`),
as its view answers `host.item` for the same route. An empty item says the address is
none of the program's items. Older hosts omit these methods from `host.methods` and
refuse them with `unknown_request`.

At level 79 `host.read_parts` watches just the requested conversation paths
and thread roots (`None` for the timeline). The first snapshot and each
changed snapshot match the request in length and order. Each part has its
own optional read position and unread notice count. `display_after` is
instead the optional starting boundary for new-content marks across that
conversation. Only `host.start_read_display` establishes a new boundary,
once per conversation, without reading anything. Subscribing never writes.
`host.shown` still advances read positions, not the display boundary.
`slot.oldest_unread` asks for the oldest outstanding original link of one
slot item. It returns `None` if none remains and does not mark it read.
Older hosts omit these methods from `host.methods` and refuse them with
`unknown_request`; the earlier methods and their replies are unchanged.

How far a person read is one record for all of their devices. The host keeps this device's copy
and hands the notifier that carries reads what the record does not hold yet (`host.reads_owed`, a
`ReadMark` for each conversation, item, opened notice, or everything at once). Any program's
notifier carries them by following that, one at a time on a network, a later one taking the seat;
which program does is the network's choice, and the host names none. The notifier seals
each for the person's devices alone and hands it back (`host.reads_told`), and the host writes and
signs the one op that keeps it, the notifications role's `Read`: a notifier still signs nothing,
and nothing is written that the person did not read here. What the other devices told comes in through
`host.reads_taken`, which the host joins with its copy, so every surface that asks it what is
read (`host.read_places`, `host.read_parts`, `host.notice_counts`, `slot.unread`) follows.
`notify.told` is `notify.change` with what the notice is to the person (`NoticeNews`): one another
device received stays unread until some device reads it, where `fresh: false` filed it read. A
host lists what it answers in `host.methods` and refuses the rest `unknown_request`.

At wire level 98 what the person chose about the app itself, such as its language and its colours,
is the same on each of their devices. The app owns the choices and counts them: a `Choice` is a
thing's name, how many choices of it came before, and what was chosen, in words the app alone reads.
`slot.choices` says this device's to the sidebar's view, an item at subscribe and one per change;
the view keeps them where the person's other devices read them, and hands back what those chose
(`slot.choices_taken`). Of one thing the later choice stands (`Choice::is_later_than`), by the same
rule in the view and in the app, so neither clocks nor which device spoke last decide it, and a
person's networks agree through the app they all share. The host leaves a thing it does not know.
Older hosts omit these methods from `host.methods` and refuse them with `unknown_request`.

At wire level 92 a host signs identity's `SealToRecoveryKey` for the program that submits it
without asking the person, as it signs that program's other device group ops. A host before
`RECOVERY_SEAL_LEVEL` cannot read the op and asks the person to approve it, so a view seals to
recovery keys only where `Hosted::signs_recovery_seals` says so.

At wire level 78 a node handling a long press can supply `Interactivity.on_press_cancel`.
A platform cancellation then ends that press with `Event::PressCancel` instead of a release.
A real release, even at the original point, is still `MouseUp`. Without the listener the
original release path is unchanged. A host before `PRESS_CANCEL_LEVEL` cannot distinguish
these outcomes for a view: do not start a gesture that requires the distinction there.

At wire level 80 a `Node::Embed` can set `shares_layer`. Its frame then draws
what floats in it (deferred draws, an overlay's modal, a sheet, a tooltip) in
its embedder's layer, over the embedder's pane, instead of inside the frame's
box. The embedder decides it frame by frame: a frame that is a column of its
own screen shares; content it places in a document does not, so an embedded
program never draws over its embedder. Hosts before level 80 skip the field
and keep the frame's floating draws in its box.

At wire level 77 a container can set `Interactivity.scroll_overlay`. The host
lays it out over the nearest vertical scroll viewport instead of in the
scrolling content. A flowing frame shares its page's viewport; a separate
frame does not. `BeforeEnd` shows it only while the viewport can scroll
further down; `Always` also shows it at the end, for example when more
content is available beyond the loaded page. With no viewport it is absent.
The view supplies the content, placement within the viewport and actions.
Hosts before `SCROLL_OVERLAY_LEVEL` ignore the field and draw the container
in place, so check the level before offering a viewport-only action.

`host.network_mark` (wire level 75) sets the picture the shell draws for the
view's own network. It takes the SHA-256 digest of one held image blob, as
returned by `op.put`, or `None` to remove the picture. No network, account,
path or URL is supplied. The host uses its own connection and the program
bound to the network's `profile` role, not a network chosen by a view. The
last picture can remain visible when the network is not connected. A host
without this method keeps drawing initials. Views discover it through
`host.methods`; its absence does not prevent reading or changing a profile.

The `voice` capability (wire level 9) makes WebRTC voice calls on the app's
own voice I/O: the echo-cancelled microphone and the speaker, encoded as
Opus, which only the host touches. The view never sees audio; it relays the
signalling through its program. `voice.open {call, input, output, channel}`
is a subscription of `VoiceItem`s: first the host's `Offer {sdp}`, then
`Connected` once `voice.accept` handed it the peer's sealed answer and
media flows, then each text message the peer sends on the data channel named
`channel` as `Event`, `Microphone {problem}` when the microphone fails or is
refused, `Speaker {problem}` (level 93; an older view hears it as a
`Microphone` problem that names the speaker) when nothing sounds on the
speaker, or when the one picked is not there and the call plays on the
system's own, and with an empty `problem` once neither holds (the call stays
up through all of them), and last
`Closed {reason}`. The app has one choice of microphone and speaker for every
call it plays, which these, a `Node::Microphone` that publishes and a
`RemoteMedia::Audio` all pick alike: `input` or `output` left `None` keeps the
device a call already up is on (else the system's own), so that a call that
names none moves nobody off a headset, and an id moves them all. Dropping the
subscription hangs up. `voice.send {call, event}` puts one text message on
the data channel and answers once it was taken. `voice.mute {call, muted}`
stops or starts sending the microphone. `voice.output {call, output}` (level
42) moves a live call to another speaker: an id `microphone.devices` lists,
such as a phone's loudspeaker or earpiece, or `None` for the system's default.
A second `voice.open` for a call the view has open, and an answer, send, mute
or output for no open call, are `malformed_request`. A host without calls
refuses them all as `unknown_request`.

A `Node::Field` carries `marks` (styles, comments and a find's matches over
byte ranges of its text) and `edge_claims` (keys the view takes only with the caret on the field's
first or last row), and a `TextChange` carries the marks where the host's edits
left them (wire level 21). A host below 21 sends no marks: `TextChange.marks` is
`None`, and the view carries its own across the change's edit.
A find's match is `Mark::Found { current }` (wire level 62): the host draws it
over the words, the current one stronger, and never reports it back in a
`TextChange`, since it is the view's find and not the text's own. A view sends
it only to a host at level 62 or above (`Hosted::draws_found_marks`).

A `Node::Field` also carries `conceal` (wire level 29): markup spans whose hidden
ranges the host lays out as their `shown` text while no end of the selection lies
in the span, and as themselves while one does, drawn faint either way. The host
carries them across its own edits as it carries marks.

A `Node::ResizeHandle` carries `hold` (wire level 55): the pane beside it that the
host sizes while it is dragged, as `ResizeHold { side, axis, size, min, max }`. A host
that reads it draws that pane at `ResizeHold::moved` of the drag so far and sends no
`Event::Drag` while the handle is held, then one with the whole move as it is let go;
a host before level 55 sends each move. `frame_sanitize` drops a hold no host can hold
(a size that is not finite, or `min` above `max`).
A finger that lands in the box its content is laid out in drags it as a pointer does, and
`on_release` hears every end of a drag: let go, taken from the finger, or a pointer's
button that came up where no one heard it. An app of December 2026 or before may hear no finger
on a handle: a view that is to work in one hears the pan around the handle as well
(`on_scroll_wheel`), as harness-view's day does.

A `Node::Field` and a `Node::RichText` name a `language` when their whole text is
code (wire level 44): the host colours it by that language, a fence's name or a
file name, and an unknown one stays plain. A `Node::RichText` also carries
`marks` as a field does; the host draws a `Code` mark as inline code. A host
below 44 draws the text plain.

A view that shows a long text a line per row hands it to the host once with
`code.open` (`CodeSource { text, language }`, the `code` capability), which
answers a handle the host keeps for that view, and lets it go with
`code.close`; the host drops a view's handles when the view goes. A
`Node::RichText`'s `code_line { source, line }` says the row is that line of
that source: the host colours it from the source's own parse, so a comment or
a string that spans lines keeps its colour. A row naming a handle the host
does not hold is drawn plain (wire level 44).

A web pane takes `WebCommand::Find` (its text, forward or back), `StopFinding`,
`Zoom` (the page's zoom in percent) and `Print` (wire level 30), and its
`WebState` tells `icon`, the site's icon as the host drew it into a PNG (empty
while the page has none), and `found`, the last find's matches and the active
one, from 1. A host below 30 takes none of these commands and tells neither.

`InputOptions.caret_only` (wire level 22) asks the host to show a focused
field by its caret alone, with no ring around it, as a document's blocks are.

`Interactivity.focus_within` (wire level 60) is a node's look while the focused
node is the node itself or one inside it, as CSS's `:focus-within`: a box drawn
around a field lights while the field holds the keyboard. It needs the node's
`focus_handle`. `in_focus` is the other way round, gpui's: the look while the
node sits inside the focused one. A host below 60 skips the key and draws the
node without it.

`Interactivity.pans` (wire level 36) says the one way a node that hears the
wheel drags with a finger's sideways pan, `Left` or `Right`. A swipe of the
host's own that begins over the node the other way is the host's: on a phone,
a rightward swipe over a row that drags left is Back. Absent, the node takes a
sideways pan either way, and no swipe of the host's begins over it.
From level 97 a node that says its one way takes part in a scroll as a
scroller does: a gesture belongs to one of them, the innermost with room the
way it goes, and the node's `on_scroll_wheel` hears only the gestures that are
its own, cut to their sideways part. So it hears nothing of a scroll up or down
over it, nor of a drag a block inside it scrolls by. A host below 97, and any
host for a node that names no way, sends it every scroll over it.

`Interactivity.detent` (wire level 97) says a node is one step of what a finger
scrolls: a row of a list, the line a new day opens with. On a device with a
haptic engine the host clicks once (`Haptic::Tick`) as such a node comes to
stand across the top edge of what shows it, either way, while a finger or the
glide it left scrolls what the node stands in, and at no other time: not for a
scroll the view or the host made, for a drag that is another node's, for rows
that arrive, or for a screen first drawn. The mark counts on
a node with an id, which is what the host knows it by from one frame to the
next. The view hears nothing of it and need not know which rows are drawn. A
host below 97, and one whose reader scrolls with a pointer, skips the mark.

`Interactivity.stays` (wire level 99) says a node stays in sight while what it
stands among scrolls: the tabs that pick which rows show, a line that answers a
press. It counts on a child of a container with an id that scrolls down. The
node goes up with the page until it meets the top, or the end of what stays
before it, and stands there, and what comes after it is cut where it ends, so
it needs no ground of its own. A row the host brings into view is brought clear
of it. A host below 99 scrolls it with the rest.

`KeyDown.inside` and `Interactivity.consumes_own_keys` (wire level 49) say
where the keyboard is. A key goes up the focus path, the focused node first:
`inside` is false for the focused node's own listeners and true for every
listener above it, whose node holds the keyboard only through a node inside
it. A host below 49 sends no `inside`, which reads false. `consumes_keys`
stops its keys at the node whichever node inside it holds the keyboard;
`consumes_own_keys` stops them only while the node itself holds it, and from a
node inside they go on up. The view SDK's composite holds the keyboard itself
and acts only on keys whose `inside` is false, so a field drawn inside one of
its items types its own keys.

`file.preview` (wire level 8) opens an ordered native file/image preview, starting
at `PreviewFiles.selected` (zero-based). Its `files` are existing `SaveFile`
entries: original names and network-held SHA-256 chunks, not local device bytes.
An empty list or an out-of-range selection is malformed. Like `file.save`, it
needs a user press or key. The host batches verified blob retrieval, materializes
temporary files off the UI thread, and hands their paths to its native viewer.
The boolean answer means the viewer was shown and closed, not that a file was
saved. Cancellation before presentation suppresses opening; after presentation,
temporary files remain until native completion. Unsupported or unavailable items
retain their names and positions. A host without a native preview refuses the
method. A view may draw a picture whole itself instead, on a phone too (`Interactivity.full_bleed`,
above).

From wire level 73 (`Hosted::draws_svg_pictures`) a host draws an SVG's bytes
(`ImageData::Encoded`) or blobs (`ImageData::Blobs`) in a `Node::Image` as a
picture in its own colours, and hands an SVG item of `file.preview` to its
native viewer as the picture it drew. Views give a host below it no SVG
picture: they show such a file as any other file.

`host.quickchat_agents` and `host.choose_quickchat_agent` (wire level 68) are
withdrawn at level 72: which agents a reader may ask is harness's `Askable`,
which quickchat-view reads itself, and the agent it opens new quickchats with is
the view's own choice, kept in its store.

`chain.slow_blocks` is an optional Chain method, discoverable through
`host.methods`. It reads the connected node's existing `/v1/health` JSON
observations without a node upgrade. `SlowBlocksAsk` supplies an inclusive
`since`, exclusive `before` cursor and explicit `limit`; pages are newest first.
A zero limit returns no blocks or continuation. `next_before` continues below
the last returned height. Each page is a fresh node-local observation, not a
snapshot across requests. Node start time/height and oldest remembered slow
height describe retention, not complete coverage. Absence never means zero
processing or a fast block. Only slow blocks are retained. Pruned/future `since`
heights and transport/JSON failures remain errors. Existing hosts may refuse
this method without preventing facts-derived history.

`chain.traffic` is an optional Chain method, discoverable through `host.methods`.
Its `methods::traffic` request and page mirror the node's typed `/v1/traffic`
observations: separate bounded lane, peer and service cursors; cumulative payload
and outcome counts; node/start/time identity; connection paths separate from
signed-height observations. Zero limits ask for totals only. Pages are current,
non-atomic observations, not retained history. Payload bytes are not physical
wire usage; blob traffic overlaps Halo. Missing support or failed observations
remain unavailable, not zero traffic. No wire-level change is required.

`chain.storage` is an optional Chain method, discoverable through `host.methods`.
Its `methods::storage` request and page mirror the node's typed `/v1/storage`
observation: the filesystem's total, free and available bytes and each workspace
entry's allocated bytes (physical), the blob log's segment, live, dead and framed
bytes (its own accounting), and per state namespace the keys and key and value
bytes the confirmed view serves (logical), paged by an exclusive namespace
cursor. A zero limit asks for physical figures and the namespace total only.
Each page is one current observation with its time; the node keeps no history,
so growth needs earlier observations of the same node. Unknown values stay
unknown, not zero.

`chain.door` is an optional Chain method, discoverable through `host.methods`. It answers
where a halo's lanes take plain HTTP from this computer and the halo's key, for the halo at the
address the app reaches the network by (`HaloAt::Node`) or the one the app runs itself
(`HaloAt::Computer`). A node's key is not its halo's: `chain.status` names the node, and only
this method names the halo a person's `halo` placements stand on. An address is this computer's to
use; `127.0.0.1` in it reaches nothing from another. There is none where nothing
answers as that node at the address the app knows it by, so that only its coordinators reach it: no
plain HTTP arrives that way.

At wire level 89 a view can offer acts: things a person, or an agent the person let use the
app's windows, can run on what the view shows right now, such as unstarring one Desk row. The
view sends its whole list on `host.acts`, then what changed, each act under a key of its own that
names one target and one action and is never used for another, with the target and the action in
the reader's words, where it sits, and the text it asks for first. The app lists them in
Spotlight and in its gateway beside its own commands, under the view's network and account, and
forgets them when the view goes or its connection moves (an account switch). A run reaches only
the view that offered the act, on `host.act_runs`, as the key and a value for each input, and
the view answers once on `host.act_ran` when the act is done or refused, so the asker learns the
outcome only after it happened. Acts are for how the person's own screen is arranged (their
Desk, what is open), never for a fact a program keeps for others, such as a room's name: that
changes only through the program's own ops, which an agent sends with its own account.

At wire level 90 a view can say it has no door of its own: its manifest's `doorless` line is `1`
(`manifest::doorless`). Such a view shows what a link names, such as one conversation of any
place, so opened bare it has nothing to show. The app leaves it out of every list of doors it
draws (its rail, Home, Spotlight, its Settings) and names it to the sidebar's view on
`slot.doorless`, which leaves it out of Resources; a link to what it shows still opens it. A
manifest without the line, every view's before level 90, has a door, and a host before level 90
reads the line past and lists the view as it did.

At wire level 91 a view can open a page whose answer comes back to this computer: `link.catch`
(`CatchAsk { url, back }`) hands `url` to the system browser as `link.open` does, listens for the
one request the browser then makes to `back`, a loopback address with a port
(`http://127.0.0.1:<port>/…` or `http://localhost:<port>/…`), and answers the whole address it came
back to, telling the tab it may be closed. It needs a press or key (`needs_gesture`), so a view
sends it inside the press; dropping the request stops the listening. The host reads nothing past
the scheme, host and port: which page, which port and what the answer means are the view's (an
OAuth sign-in's code and state, read by model-view from model-wire's catalog). It is in the app
only because only the app runs on the person's computer, where `127.0.0.1` is theirs. A host that
cannot listen there (a phone, the web) and a host before level 91 answer `unknown_request`, and a
view opens the page with `link.open` and takes what the person pastes.

At wire level 94 a view can leave the host one op to send as it goes: `op.farewell` (`Option<Call>`,
`None` to take it back). A view's code does not run as its pane closes or the app quits, so what it
would have said then (leave this call, close this session) it says while it runs, and the host sends
it once, whichever way the view goes. Replacing a view's code sends nothing: the new code stands in
the old one's place and takes its farewell over. It starts from the snapshot, holding none of the old
one's calls or tracks, so it goes back into what the old one was in, ends that and takes the farewell
back, or leaves it for when it goes itself. The host judges a farewell when it is left, as it judges
`op.submit`, and refuses one the person would have to confirm. An app that crashed or was killed says
it as it next runs, late, so a farewell is an op that takes back only what this view did; a device that
never runs again says nothing, and the program still ends what nobody said goodbye to by its own rule.
Before level 94 a host answers
`unknown_request`, and a view closed without a word stays in what it was in, as before.

At wire level 96 a view can name places inside it that a phone offers in its dock: its manifest's
`places` line lists each as a route, an icon and a label (`manifest::places`). A phone draws the
view of the program in the network's `sidebar` role as its main screen, one dock cell per place
before its own Notifications and Settings. A pressed cell hands its route to the view on
`host.route`, and the cell whose route the view names on `host.showing` is lit, so which place
shows is the view's alone. A manifest without the line, or with one that does not read, names no
place, and the phone keeps its own dock; a host before level 96 reads the line past.

At wire level 97 a view can put one thing of its program on the device's lock screen: `host.card` (`CardAsk`: the
thing's own link path and how the program is asked its progress), `host.card_lower`, and `host.cards`,
which tells the view which of its things are up. The view names nothing the card says: the app asks the
program its `link_progress` as anyone may, draws that, and has the network's push program move it
while the app is closed, so a card is the same whatever program it is of and a view's update changes
none that is up. The person puts one up, by a press, and nothing else does. A device without such cards
and a host before level 97 list none of the three in `host.methods` and answer them `unknown_request`;
a view looks there first, and where they are missing asks for none and offers no card.

At wire level 97 a view can have the device under the reader's hand answer a moment: `host.haptic`
names how it feels (`Haptic`), and the host plays the nearest thing its device has. The view that
knows the moment sends it, or the kit it is built on (`view`'s README, "What is felt"), once,
whatever the device: a program names no platform and asks for no setting. The host plays it only for
a view on screen in the app in front, and only while the reader's own switch is on; `Murmur`, which
repeats while something is on its way, has a switch of its own that starts off. A Mac's trackpad is
felt only while a finger rests on it, so a Mac plays `Tick` and `Catch` alone, the two that come
while something is held and moved. Everywhere else and for everything unplayed the answer is the
same `()`, so a view never says in words that something was felt. A view that would read or do
something only to know when to send one follows `host.felt` first: whether the reader would feel
that haptic here (this device can play it and its switch is on), an item per change. Nothing else is
worth asking it for. Before level 97 a host answers `unknown_request` to both.

## Scenarios

`scenarios/*.txt` (feature `scenario`, `src/scenario.rs`) are transcripts of
the wire that both halves replay: a view's tests on the SDK's fake host
(`view::testing::Replay`) and the app's host on itself. A scenario's first line
is `level N`, the host level (`host.methods`) it holds from, or `level N until
M` once a behaviour change at level M supersedes it; a host replays only the
scenarios that hold at its level, and views replay them all. Next come the
`methods SEAT [KINDS]` lines, one for each seat a view replays: the kinds the
scenario's host answered that seat's `host.methods` with, as a JSON array.
Kinds differ per seat and per host, so they are recorded, not implied by the
level. The fake host answers with them, and the app's host checks it still
answers each one. Each recorded kind is one a host of this wire answers: the change
that deletes a kind from `methods`, or retires it (`methods::RETIRED`: still declared,
answered by no host), drops it from every recording, and view-wire's own tests refuse a
recording that names such a kind. A line starting `#` is a note. Then, in order:

- `input open window M pane N PROGRAM`: the person opens PROGRAM in pane N of
  window M. This is a host input, not a wire call. Window 1 is the console,
  where the sidebar slot sits. Window numbers are the scenario's own, and a host
  maps them to its windows.
- `input front window M`: the OS brings window M to the front, as it does a
  window the person opened or the one left when another closes. A host
  input too.
- `SEAT -> KIND REQUEST`: the seat calls KIND with REQUEST, a subscription's
  opening included (`null` for no payload).
- `SEAT <- KIND ITEM`: the host sends the seat ITEM on its KIND subscription.

SEAT is `slot` (the view in window 1's sidebar slot) or `wMpN` (the view in
pane N of window M). REQUEST and ITEM are JSON in the serde shape of the
method's types; `scenario::kind` knows the kinds a scenario may name, and a
replay refuses a call of such a kind that the scenario does not list. An item
of a feed that carries state (`slot.windows`) is what the seat holds by then;
an item of a feed that carries each happening (`slot.showing`) is the
next one it hears. A behaviour change adds a scenario at its new level and leaves the
old one as it is. The app pins merged programs, so a scenario changed on one
side breaks the other side's replay at the app's next pin bump, not at the
edit.
