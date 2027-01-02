# conversations-view

One conversation of any program's place, drawn whole: its messages, the threads under them and the
composer. A place is what the conversations program keeps a conversation at (a page, a block of
it, a forge change, a chat room), and the view opens it by its conversations link
(`messaging_trait::link`): the route names the address and, when it points at a message, that
message's seq. One that names no conversation is said where one would stand. The view reads the conversation and writes to it through the conversations
program alone; what the place is, its title and who may write it, the place's own program says
through the conversations program (`Label`, `Access`).

In a writable composer Send takes a press even before the next frame reflects an edit. Like Enter,
it checks the draft when invoked, excluding text already sent. A failed attachment or no content
means nothing is posted. Save on an edit still requires a sendable draft.

Send is an arrow up on a square as tall as the field's other tools, or as a finger's press on a phone, and
says its name to a pointer that rests on it. It stands in the accent of the look: whole while the draft holds
something that can go, one letter or a file still on its way up being enough, and dim while it doesn't
(`Draft::can_send`). That is what it looks like alone, since it takes a press either way. An edit ends at the
word Save beside Cancel, since the arrow is for a message that goes out. On a computer both stand at the
left under the words, clear of the floating circle at the right. The words keep the whole width even in a
thread beside the room. A phone, which has no room for the word, draws a check. A phone's empty field has a grey microphone in Send's place, which becomes the arrow with
the first letter.

Each new post leaves the field with its target, quote, files and timeline choice before any
mention handoff. The same delivery follows the host call across a snapshot. Pending rows are
local to the chain, account and key; an indexed message replaces its row by id, author and
place. Delivery is one state machine whatever program keeps the place: the view never names a
program to decide it. Every conversation, a chat room as much as a Pages block, marks a pending
post beside it, never under it, so nothing below moves while the mark comes and goes. While the
post is under way (sent, its files uploading, or its outcome still being checked) the view SDK's
three dots (`design::dots`, someone's work under way that holds nothing of the reader's) sit beside its time, or in the face column of a post
that continues its author's run, where an embedder's own delivery mark sits. While the app says that
the network is away (`host.network_away`), a post under way says there instead that it goes out once
the network opens again, and in the app's own words why it is away, in a sealed place too, whether
the app has it already or it still waits to leave the view (`Waiting::waits_to_leave`). After a restart the app says once which writes it holds
(`op.held`), most often before the place's draft is read, so the view keeps that word (`Outbox`) and a post
read later goes on by it (`Draft::goes_on_by`). The first post that waits opens a run of its own
(`mark_message_groups`), so those words have the line a time stands on. In a sealed place a
lock stands there instead (`ui/proof.rs`): open while the post is under way, dropping shut
(`design::closing_lock`) with "Sent · Encrypted" once the network has it, until a newer message
follows. The lock itself stays, grey: every message that the network holds sealed has one, whoever wrote it,
and a press on it opens what the network has of it. So in a sealed place one without a lock is readable by
everyone. In the face column or the margin, which has room for one mark, an embedder's own stands before it.
The words of a post on its way stay grey
(`design::unconfirmed`) until the network has them. A sealed post is listed only once a block
carries it, so the view asks for one an embedder is posting by its id (`settle_deliveries`): while
the network answers it, the post counts as sent (`Waiting::counts_as_sent`), and its row takes the
pending one's place as it lands. A picture stands in the composer as itself from
the moment it is picked, read from the device (`attach.rs`), under a cover whose ring fills to nine
tenths as its locked copy goes up, stands there and pulses while conversations has yet to keep that copy and closes into a check once it does, and a press on it
opens it whole (Viewing attached pictures and videos); any other file is a chip whose bar fills, never wider than the box it waits in,
so the × that takes it out is in sight in a thread's narrow one too. One that
failed shows its edge or its bar in red with the reason beside it. A failed post stays
in the list and opens a run of its own (`mark_message_groups`), so the post after it opens another: beside its time it says Not sent and why, cut to
the line on a desktop, where its hint holds the whole, and wrapped on a phone, and
offers Send again (or Attach the file again) and Discard.
Retry reuses the original post. Discard removes the row and takes out what of its files had gone into the
open for it, once the place answers that it has no such message (`take_out_of_files`): one that is not confirmed may
stand there after all, and keeps them. Send again sends a file that failed too, where the device still has it or
its locked copy is kept (`Attaching::can_go_again`); any other must be picked again first, and rests on the device until then. A post whose reply was lost is looked for by its id and its signature,
and offers no retry while the chain may still take it. Once neither the program, the host nor the
chain can say what became of it, it says Not confirmed, that sending again never posts it twice, and
offers Send again and Discard as a failed post does: the retry carries the same message id, so the program refuses a second copy, and
the row is still replaced if the first one turns up. An outstanding call and a prediction offer no
retry.
Embedded and sealed posts take the embedder’s outcome and fail in place the same way, one that
already counted as sent included; while the embedder says something under one (`Slot::Under`), that
line stands in place of the dots. An own
sealed post keeps its words as its row lands: they are held as the embedder's answer for it. Edits keep
their own draft: the words of a refused one stand in its box still, and a box opened later offers
Restore.

An edit goes once, over the message as its box opened (`editing.rs`, `EditOver`): what someone else
changed since is conversations' to put beside it (its README, Editing), and the row shows what then
stands. Its words stand in the box until it is there, as its op says or as the message shows it,
whichever is heard first, and the box closes with it (`Draft::saved_and_says_no_more`). Words written meanwhile keep the
box open and go over what was saved; a box opened again since is left as it is. A refused one is sent
again by saving it again. A box left as it opened closes and sends nothing. While a save is on its way
the box takes no other and Enter doesn't close it (`Draft::is_being_saved`): words put back as they
were stay, and go over what was saved.

What an edit was written over goes with its words (`Send::over`): in flight, handed to the host,
refused or cut off as the view closed, they come back with it, and restored in a box opened later they
go over that and not over what the message says by then. An edit the host took is known by its op
(`compose::handed`) for as long as the app runs. Once it closed only the message says what became of
one: where writing it once more would leave the message as it stands (`crates/lib/text/both-edits`), it is
there and is not offered again. Every box is seeded with the message again as it opens. An open box
is never replaced by what another pane did to its record.

## A room that cannot be read

Where nothing of the room is held and its read was refused because no node was reached
(`host::unreached`), its pane shows a small game over why (`hurdle-view`, `away.rs`): the room keeps
its header, and the game stands still until it is pressed. The next block a node tells asks what was
refused so again, and the rows take the game's place as they land, a round under way included. So does
what the reader writes there, on a phone too, which else shows no row until all are read: the post stands
in the pane and says when it goes out. A room
that holds messages keeps showing them, a refusal a node gave is said in its own words, and a comment
list framed in a page says the refusal in a line.

## A room nobody has spoken in

A room read to its start that holds no message shows a scene in its pane (`scene-view`,
`ui/unspoken.rs`) over "No messages yet" and "Say the first thing.", or, to a reader who may not write
there, that nobody has said anything. It leaves for the list as soon as there is a row to draw: a
message, a post on its way, an embedder's row or an agent at work. Where a place's program gave an
intro the list stands from the start with the intro alone in it, at its end over the composer, and the
first message comes in under it. A conversation framed in another's page draws no scene. In a pane
too short for the scene, as over a message box grown with a file or above a keyboard, the air goes
first and then the picture from its top, so the words stay whole over the box.

## Framed or in a pane of its own

A view that owns a place (pages-view for a block, chat-view for a room) draws its conversation by
embedding this view at the place's conversations link. Framed, the view draws the conversation
with no header of its own and the embedder draws whatever surrounds it. Opened in a pane of its
own, it names the conversation by the label its program gives, with no Back, and follows that
label, so a rename shows as it lands. Until the label is read, the name and the message box's hint say
nothing: a guess would turn into the label before the reader's eyes.

In a frame that flows in its embedder's page (`FrameLayout::Flow`, from a host at wire level 63), the
view sets its rows out whole: every list is as tall as its rows (`ListFit::Whole`), none keeps a
viewport of its own, and the page that holds the frame scrolls them. Only the replies of the one message a card shows scroll
in a box there, at most a third of the pane tall (`Tallest::AThirdOfThePane`). Older messages come from a
Show older control above the first row, where a list that scrolls itself pages them in as its
first row comes into view. A thread's replies are read the same way, back from the newest: a box
that scrolls pages them in, and replies laid out whole, in such a frame or as rows of a comment
list, carry a Show older replies control. An older page that was refused says why at the list's head, with Try
again. A thread opened on one of its replies is read around that
reply, a screenful before it (`RepliesBetween`) and one after (`RepliesFrom`), and reads the newer
ones as its reader goes down, so an old reply opens as fast in a thread of thousands. Until it is
read to its newest it offers Latest and draws no reply that comes meanwhile, and the reader's own
reply takes it there. Latest goes to the newest rows, of a room or a thread, once they are read:
until then, and where they cannot be, the reader stays at the row they read.

A room entered at a message reads the rows around it and, with them, how far the conversation goes
(`queries::landing`). Rows that reach its last message make it a room at its newest before it is first drawn
(`Conversation::holds_the_head`), so a short one stands at its foot at once, with the rows an embedder supplies there, and
nothing drops as the newest is found out. Any other is a window around that message (`Room::landed`), read on from its
foot, and offers Latest once its list has said where it stands, so none flashes where the newest is in
sight already. Where the message opens a thread, the room is first drawn with that thread's replies
(`Conversation::waits_for_its_thread`), so nothing under it moves as they come. A link to a message among the rows
held reads none and leaves the room what it was: the list goes to that row.

A reply a landing names is brought into sight wherever its reader stood (`Conversation::seek`). The room
goes to the root, the thread below it opens on the reply, and the thread's list asks for that row by
`scroll_to_reveal_item`, which the app answers through the box and the room's list around it: they move no
further than it takes, so the root stays in sight over the reply where there is room for both, and the reply
is what is seen where there is not. It is asked once, as the replies are read. Where the reply is among the
rows held, as one also posted to the channel is, the list stays the one it was, and a room at its end lets
go of that end first (`Drawn::lands_under`): the thread then opens down from the root and does not push it
out. Where rows are read anew their list is made standing on the root. A reader who moved the room's list
after it went to the root and before the replies came is left where they went (`Stayed`), and a card, which
opens by nobody's press, asks for nothing around it.

A reader far up lets go of the newest rows, and the room is a window from then on, but the list goes on as the one they
hold (`Shape::OffItsTail`): one made anew stands where the view last heard they were, and takes back what the wheel turned since.
Rested at its very end it gives way to a window's own list (`Drawn::goes_on_off_its_tail`), since a list held by its
foot is pushed up by the page that lands there. A page read while a list rests there or is sent there
(`Drawn::rests_at_its_end`) joins nothing: the list says where it stands once it is laid, and the page is asked for then.

The room's Latest and a
thread's never stand on each other: while the last row in sight holds an open thread its reader
stands away from the newest of, one Latest stands, at the foot of the room, and goes to that
thread's newest first, bringing the thread's foot into the room (`latest.rs`). In place of Latest it
says how many messages of others came in under the last one the reader read there (`3 new`), by the
read positions the host keeps (`host.read_parts`). A reply shown to the room too is measured by both:
one over the reader's place is not new there, and neither is one read in its thread. It says Latest
where none came, and wherever the count would be of a part of them: the rows held stop short of the
newest, or how far one of those threads was read is not known yet. A thread that scrolls in its box
hands the wheel on at either end to the list around it. A list that scrolls itself knows its reader
is at its foot by where it stands.
One laid out whole shows all its rows at once, so its foot says nothing of the reader: a message or a
reply opened there reads on as the last row held comes into view in the page (`goes_on_below`,
`reached_last`), a page each time. A thread under its root has no edge to drag. Where a list stands
is the page's then, so only the reader's own post (`Aim::Posted`) and a row the reader asked for
(find, a burst) still ask the list to reveal it, which a host at wire level 63 carries out by
scrolling the page. The reader's own post asks for the end of a timeline that follows its tail, so
the host takes the page to its own end, under the composer, and keeps it there as rows arrive until
the reader scrolls off it. The end a pane opens at and the row it holds as older ones load ask
nothing of it. A pane frame, and any frame under an earlier host, fills the box its embedder lays out
and scrolls inside it.

A post on its way stands under the newest row. Sent from among older ones, by a reader who went up or
followed a link, it is shown once the newest are read, and until then the rows stay as they were
(`compose.rs`, `hold`; `shown.rs`). Whether a pane is short of its newest is `is_short_of_its_newest`.
The head can't say it alone, since it may be a reply the room doesn't list (`Room::has_newer`).

A post that comes while its list is on screen rises into its place once (`listing.rs`,
`settle_arriving`): the reader's own from the composer's side, another's a little. It does so only
where the list ends at the newest post and that post is in sight, after the post that was newest.
So nothing rises in a list first drawn or drawn again after a while away, among older posts paged
in, or below what the reader scrolled up to, and a post of the reader's keeps its row as it is
delivered. Of several that come in one read the newest rises. Only the row that came moves, up and
never sideways; the rows above it are placed at once, as before, and one that left the screen has
arrived. The card of a link it carries unfolds once the row stands.

A post on its way stands from the press as the row it lands as, so that nothing moves when it does. It
is under Today, the day it is of once it lands (one whose delivery failed is of no day), and its
author's name stands over it where a quiet lies between it and the post above, counted from the
chain's time as it was sent (`Waiting::sent_at`). Its files stand in their places: a picture is drawn
from the device's own photo while it goes up, and then from its file, for which that photo stands until
the file's picture is here (`Conversation::drawing`). It stands so in the row that lands too, since a
file may still have to come back from the network, as it does to a page, which keeps none it put. No
host says when it has drawn a file, so a post's photos go as the next post from here that has any
lands (`Files::photos_landed`). Any other file is the card it lands as. None of them is read again once it
is up, since the put tells what a read would (`put_from_here`), but for a text's first lines and the
site in a zip. A line that says who, over a message or among the rows an embedder supplies, is
unseen until every name in it is read (the view SDK's `Accounts::once_named`), since a name that came last would push aside
what stood after it.

A message a person deletes while its list holds it leaves the messages at once: whatever reads them
(`Conversation::messages`) never meets it again. The list alone keeps its row, empty (`Closing`,
`listing::stands_at`), so the place closes behind it, for as long as the room holds the deleted row.
One that was answered stands as "Message deleted", since its replies hang from it, and a program's
post leaves no place, so the run it stood in folds together. The card that asked whether to delete it goes
as the message is seen deleted (`settle_delete`), and a deleted message says nothing of an edit.
The post under the place keeps the head it had, and what it takes over from the one that went, a
head or a line over it, opens as the place closes (`ChatMessage::took`), so no row moves while the
dust lies there.

A post has one name for as long as it is drawn, so nothing of it is drawn until the host has given it
its id. The next post's is asked for while the reader writes (`delivery.rs`, `NextName`), so the post
stands in the same frame its words leave the field, and nothing over the field moves down and up again.
A post with files goes by the id they were put up under, and one sent before its id came asks for it at
Send, before its files or its place's seal are waited on (`name_posts`). One the host refused an id, or that was cut off
before it came, stands as not sent under a name of the view's own (`Waiting::row`); sent again, it
takes its id where it stands, without rising.

In a frame that fits what it holds (`FrameLayout::Fit`, from a host at wire level 74), the
view's root stands at its content's height up to the space its box gives it in this layout
(`max_h_full`). A box sized by its contents has no height of its own to take a share of, so the
column inside also obeys the maximum the host tells it through `fitted`. That number alone can be
the whole window when the box takes a share of a column. The frame and its body keep their names
in every layout so changing layout keeps the keyboard on the same control. The closed overlays and the room
form a column that can shrink all the way down to the list: the pane's list is as tall as its rows (`ListFit::Shrinks`)
until the body is full, then shrinks and scrolls inside it, and the composer, with the close
button beside it, stays under it and in sight.
The list follows its end and pages older rows in as a capped thread box's does.
An `inline` conversation has no composer, so it stands at its rows and nothing else.
While its messages are read such a frame holds the composer alone, with no placeholder shapes over it: how many there
are is not known yet, and the composer goes down once, as they land, and never up. Until a view knows its room and
its host has said how it is framed, its root stands at what it holds too (`fits_frame`), since a frame is drawn at its most
for a view that fills it.

Framed at a part of a resource (a page's block, or the page's own comments at its title block),
the conversation is a linear comment list. It fills the box its embedder lays out, or in a frame
that fits stands at its rows up to that box, and its list is
the one thing that scrolls: the rows grow inside it and overflow, its list state owns the offset,
and nothing measures the content to set a height. A room's parts stay out
of it: no Jump to latest. A thread an older post holds draws its
replies as rows under their root, in the same list. Showing a post loads its replies;
only replies that appear advance the thread. The replies leave with their post.

What the two say to each other is `conversation::frame` (`crates/lib/screens/conversation`), each in borsh:

- `Given { entry }`: how far the reader had read on entry, not itself a report of reading. The unread
  line stands over the first message after it that the reader did not write (`ReadTo`), and beside a
  thread whose newest reply shows and is the reader's own stands no dot, nor beside the one the
  embedder shows next to this room while its reader follows it there (`Given { followed_beside }`).
  The embedder supplies the entry line. The app's notification centre keeps read positions.
- `Given { close_only: true, .. }`: the embedder takes no asks, and listens only for `CLOSE` (a
  notice with an empty body) and `LANDED`. The conversation puts a close button just right of its
  main composer, not the list or a reply. The embedder dismisses the frame and restores focus. As
  without a listener, the conversation handles sends and threads itself and reports reads only to
  the host.
- `Given { compose: true, .. }`: the embedder framed the conversation to be written in. On a
  pointer screen its main composer takes the keyboard once, when it is first drawn; a touch
  screen keeps its keyboard down. An embedder that opens the frame to be read leaves it false.
- `Given { write }` (`ToWrite { press, at }`): the person pressed something of the embedder's to write
  at `at`, and `press` numbers that press. The frame that shows that place, a room or one thread,
  gives its composer the keyboard once for each new number, as soon as it draws one, and on a touch
  screen that raises it: the reply field of a thread stands from its first frame, so what is typed
  while its replies are read is written there. A number it took is kept with the view's state, so new
  code takes none again, and a frame at another place leaves it alone, whichever comes first, its
  route or the number.
- `Given { root_row }`: the message the frame's thread stands under, as the frame that asked for the
  thread draws it (`ThreadOpen { root_row }`, whose bytes the embedder hands on and reads nothing of).
  With the row come the faces of the accounts it names and the day it is (`handed.rs`), so the thread's
  first drawing has the author's name and says Today where the asker did. Bytes from before that hold
  the row alone.
  The thread shows it at once, over the shapes of its replies, or "No replies" where it has none, until its own
  read answers; that a thread could not be read is then all it says. Left empty, or of another place or
  thread, the thread holds its placeholders until it is read. It and the route come in either order.
- `Given { latest: true, .. }`: the embedder opens the conversation at its newest message each
  time it frames a place (a task's conversation does). Where this reader last stood there is not
  restored, though it is still kept for a pane that opens the place; a route that names a message
  still lands on it. Left false, the frame enters as a room does: where the reader stood, else
  the newest. A card is no room: where a reader stands belongs to the pane that opens the place, so
  an `inline` frame opens at its newest whatever this says and keeps nowhere it was scrolled to.
- `Given { rows, rows_come_first: true, .. }`: every row the embedder answers stands before the first message, as the
  message a task was asked for in does. Messages and rows otherwise show together, so that no row pushes words a
  reader has begun on. Here the messages are laid as soon as they are read, behind the placeholders, and show at once
  where the list rests past its first row or older messages are unread: a row above that moves nothing in sight. Only
  a conversation short enough to be seen from its first word waits for the rows (`Conversation::is_laid_unseen`).
- `Given { hidden: true, .. }`: the embedder puts the frame away and keeps it in its tree. The
  frame stands as it was for as long as the host has it on the screen, as in the page that slides off
  a phone, and leaves its conversation once `host.visible` says that it is not (`sight.rs`): what it
  received stays, no question about it stands, a gallery closes and what plays stops, and it draws
  nothing. Shown again, it opens the place a route named meanwhile, or the conversation it left, where
  it stood. So the embedder keeps it where the host lays it out and finds it off the screen (chat's
  `frame::out_of_sight`): under a box of no display it would keep the answer it had. An embedder that
  only covers a frame it still counts as open leaves this false, and the conversation stays live under
  the cover.
- `Given { writes_to }`: whom the words written here go to, where the conversation is called something else (a
  quickchat has its own title and is written to its agent, a direct room names both people and is
  written to the other one). The field asks for a message to them, and for
  nothing while the name is empty, which says the embedder is still reading it. Left out, the field names the
  conversation by its title.
- `Given { full_width: true, .. }`: the embedder gives words the whole width (Words at their whole
  width, below), on a phone or on a desktop.
- `Given { floats_on: Some(Ground { .. }), .. }`: the frame stands over a screen that is not the
  conversation's (Words over another screen, below).
- `NEXT_POST` (`conversations_sealed::frame`): an embedder that takes the posts (`Given::posts`) is asked how the
  next one leaves, as the place opens and again each time it moves `Given::seal` or begins anew. `ToAnAgent`: it is
  encrypted for its reader and that agent, though the place may stand open still, so what is attached goes up
  encrypted too and no message offers a thread. `Unread`: nothing leaves an open place until the embedder knows,
  as nothing does before its first answer. One that answers nothing seals nothing of its own (`AsItStands`). So an
  embedder moves `Given::seal` whenever its answer is another.
- `conversations.next_text` (`attach/handed_in.rs`): where the embedder sends what is written, the view asks it for a
  text the person pressed for, such as a mail they have open in another program (conversations' README, A text for what
  is written there). It asks once what was begun in that place before stands there (`Records::has_heard_of`), since a
  draft that begins sooner hides that. The text joins the files of the draft as a picked file does, once it is known
  how that post leaves, and only where it leaves encrypted: elsewhere the draft says why it was not attached. One of
  the same thing takes the place of the one the draft still has (`Attaching::handed`, its link). One that is on the
  draft never goes with a message that leaves open either, sent again or not: its reader takes it off. Either way the
  view then asks for the one after it. An answer that is no text ends that until the reader goes to another place.
- `Given { story: true, .. }`: the embedder's conversation is an agent's own work told to one reader
  (a quickchat), so its part is drawn as a story (`story.rs`). An agent at work stands at the
  timeline's end as the message it is about to write: its face with a ring round it, since when it
  works and its steps with the one under way last, or what it waits for, or that its model did not
  answer and a press that asks again. Its answer keeps those steps as one line over its words, which
  opens to them and to the full log, and what it made on the way as cards. What led to a post is what
  its agent did since it was asked, or since its post before where nobody wrote in between. A network
  whose agents tell none of it leaves the marks a frame that says false has.
- `Given { visit }`: the embedder's number of the visit it shows, 0 where it numbers none. The view
  keeps where the reader stood at each (`stands.rs`): the row at the top of the room, or of the thread in a
  frame of one thread, as the list comes to rest. Shown an earlier number again, it stands there
  again and drops what it kept of the later ones, whatever links took the same room or thread
  elsewhere since. The route and the number come apart, in either order.
- `Given { at_the_end: Some(AtTheEnd { .. }), .. }`: the conversation is of a thing agents work on (a task), and
  the embedder names their conversations, wherever they talk. Under the last message stands who works on it
  (`at_the_end.rs`, `ui/at_the_end.rs`; Work on the thing a conversation is of, below), in place of the marks of who is at
  work here. The rows begin at the top and follow their end (`Shape::Flow`), so a short talk leaves its empty space
  under it. `conversations` is only the set: what each does is read here, and no step of theirs moves what the
  embedder says. `more` says that it knows some of them only, and a press on Show more tells it so
  (`conversations.more_sessions`). With `finished` the work is over, and `helped` stand there in its place.
- `Given { said_alone: true, .. }`: the embedder tells a person what was said there (a task's talk), so the marks of who is
  at work here do not end it and no badge says who manages the author.
  The notices programs post in the room are left out of its rows, save one someone replied to, which stands
  over what was written under it (`MsgRow::is_a_notice_alone`), older pages are read until there are
  words or no older page, a reader at the foot of a window reads on past a newer page that draws no row, and
  who read the words has read the notices right below them (`read.rs`); a room of notices alone is read as it
  is shown. The conversation itself keeps them, whoever hears it.
  Every message from a person or an agent stands on its own, even one agent asking another for help.
  Reading the request does not mark the answer read. Only consecutive posts from the same program can
  share a line (`bursts.rs`). A new day, the unread mark or a row the embedder supplies parts the run.
- What a reader opened or folded in place, a run, a long message, a link's card, Details, a story's steps, an
  embedder's row or the rest of a thread's foot, stands so until they press it again: over a room left and
  entered, and as new code takes the view's state over (`Folds`, and `Offers::chosen` for a card that asks the
  reader for an answer). A run is known by any message it was seen to hold, since which of them are loaded
  changes. One opened to show the message a link or Find led to is no press of theirs: it stands so until they
  press it or leave the room. A reader who comes back to a row in a folded run stands at the run's line.
- `THREAD_OPEN` (`ThreadOpen { at, root, seq, landing, reply, root_row }`): asked when a press or a link opens a thread and an
  embedder hears the frame. `root` is the message the thread stands under, and `seq` the reply it
  lands on: the one pressed or linked, none where the thread was opened by its root. `landing` says
  no press asked for it: the message the frame's own route named turned out to stand in that
  thread, so the embedder that made that route a visit makes no second one. `reply` says the press
  asked to write (Reply in thread, T, Open thread on the strip, the swipe), so an embedder that opens the
  thread itself names it in `Given { write }`. On the message list a bare letter can start an edit, so
  the frame of a reader who may write takes the keyboard off it at that press (`compose::Replying`):
  it rests where a key does nothing until what the embedder opened takes it, or the field here does.
  `root_row` is the root as the timeline here draws it, empty where it draws none, for the frame of
  that thread (`Given { root_row }`).
  `ThreadOpened::Opened` means the embedder opened the thread itself, and the timeline here stays
  where it is; `Below`, a refusal or no answer opens it below its root here.
- `SHOWN` (`Shown { at, read_to, threads }`): each visible message advances its own part. A loaded
  page or a visible parent alone does not show its replies. The frame reports advances together to
  `host.shown` and tells the embedder, which need not return them to the host. It is never answered.
  A message the advance passed and that never came into view is reported as unseen
  (`ReadPlace::unseen`): a room opened at its foot says so of those above the screen, and a direct room
  of the replies in threads nobody opened. While the app counts a notice of such a message
  (`PartRead::unseen_notices`), each older message is reported to it as it comes into view, which reads
  that notice; the embedder hears of none, since how far the room is read does not move.
  On hosts offering `host.read_parts`, each reply button follows the position and outstanding
  notifications of its thread. Neither mounting a button nor subscribing marks a message read.
- `THREAD_FOLLOWED` (`ThreadFollowed { at, root, followed }`): a frame of one thread tells as its reader
  begins to read each reply as it comes, and as they no longer do: they look at the frame, its replies
  are read and its list stands at their end. The embedder hands the thread to the room beside it
  (`Given { followed_beside }`), and a reply that comes there lights no dot on that room's button while
  the frame is only about to say it was read. It is never answered.
- `LANDED` (`Landed { at, seq }`): told once, while an embedder hears, after a route names a
  message of a room or a reply of a thread, `at` then naming that thread, and the view shows it or
  could not read it. Where a room's message stands in a thread, `THREAD_OPEN` was answered before.
  A route that then names that room or thread alone, as the embedder's address does once it drops
  the landing, leaves the view where it stands.
- `Given { rows }` and `ROWS` (`RowsAsk { since, after, limit }`, answered
  `Rows { items, next, reached, time, said_to, told_by }`): an embedder that supplies rows of its own names their
  revision, and the view asks them in pages, newest first, each row whole under a key that stays
  its own. The embedder answers an ask with `limit` entries from `after` on, and where `since` is
  given it reads on until it has passed that block time. `reached` is the place of the oldest entry
  the page read in the embedder's order, larger newer, and `time` the block time down to which its
  rows are whole: that entry's, or a newer one where the embedder still leaves a row out that an
  older entry may go on with. A page may give no row, or one newer than all it read. The frame still
  accepts `said_to` and `told_by` from older embedders but neither decides what appears. The view reads
  as far down as the screen reaches and a screenful above, a page at a time, and in one ask (`since`)
  down to an older row it opens on. While its message list has no place for a row (a tag none of the
  posts has) it asks for none. A place it opens shows its messages once the first page is answered, for a
  row that came after them would move those already read (`has_yet_to_show_a_row`). At a desk a place read for the
  first time stands there whole at once: its ground covers it for as long as its placeholders are unseen
  (`Room::is_first_read`, `design::comes_whole`). In a frame that fills its pane, a line above the rows
  says what the pane reads until its messages or replies arrive. On a new revision it
  reads again from the top until a page reaches the newest place it had
  read, and replaces each row in place. New code goes on from the rows read, except where their room may be
  sealed, for its embedder's words lie in no snapshot either. An ask left without an answer is not repeated in that room before a new
  revision, and says nothing of the next room the frame shows. Each row is a row of the message list of its own: one that says
  words (`Piece::Said`) is drawn as its first actor's message, the newest of them in full ink and those before it
  muted, and any other is one small line in the words' column. The embedder hands the message those words are as
  `Row::blocks`, since it alone knows how they were written, and they are drawn, pressed and heard as a posted
  message's are: a link by its words or by what it names, a mention, the marks, a picture. No card stands under
  them, since a row says how a thing stands and hundreds of them would each unfold one. With no blocks the words
  are letters alone, their mentions named. What such a row itself opens (`Row::link`) lies under its name and
  time, never under its words: the host hands a press on a link in a text to what lies under the text too. A
  message right under a row says its author, and a day
  is said once, over whichever row opens it. A room with nothing else to show keeps its placeholders
  through empty pages that name a next page. Only when both sources end does the pane or card say that nobody
  has spoken. A refusal ends the wait for supplied rows. Only accepted messages divide the rows by block time. Rows after the last accepted message (all rows
  if none are accepted) stay above any pending posts. While older messages are not read, no row
  older than the oldest one read is listed or asked for, whether that message is drawn or left out; while a window around a landing may have
  newer messages below it, no row newer than its last one is listed.
- `Given { fold, tag, inline, intro, posts, whole, rooms, seal, accessories, files }`: the embedder's settings and the
  place's facts it owns: fold long messages, each ending under a whole line of its words (`folds::whole_lines`);
  the tag whose posts alone are listed; only the linked post (`inline`); the intro over
  the first message; `posts` when the embedder sends the place's posts; `whole` when, on showing the last
  main row at the foot, the loaded roots' replies are read with it; the revision of the rooms it names (0 names none);
  the revision of what its seal opens; the revision of the accessories it draws beside messages
  (0 offers none); whether a sealed post of this place may attach files (`FilesHere`), or why not, where an embedder from
  before they could says nothing and none is taken. An embedder's frame carries these as bytes. A field appended here changes no
  input of the app host's: its render tests draw frames of their own, kept in the app
  repository beside its render tests (the tree `pages-comments-open` holds these), which an app change
  replaces when the host's tests need a newer frame.
- With `inline`, a frame whose address names a message is a card of that message, as a link's card draws it,
  and no room. It reads that one row (`Rows::Around` with a limit of 1) and holds it: it pages, follows and
  goes to no other, has no Latest, no unread line and nothing to write in. It stands alone, so nothing marks
  it as the message its link names, while a reply a link names is marked among the others
  (`Conversation::marked_as_linked`). Where the reader stands in the room and how far they read are neither
  changed nor told by it. The message's replies open below it without asking `THREAD_OPEN`.
- An `inline` frame, of one message or of a whole conversation, takes no height until its messages are read
  and no answer is to come to anything the view asked for them (`Conversation::settle_card`, `view::CardOpens`):
  the thread, a picture, the cards of what they link or what links them, a web page. So what stands around
  it moves once, whichever read comes last; what can't be read holds nothing back. Its list is laid before it
  shows, since that bounds how many of its embedder's rows are read (`Hosted::wants`). A message that is gone
  says so, and so does a conversation nobody spoke in.
- A link in this view's own form is framed by the card itself, which frames every view alike and hands
  only that it does (`view::Given::inline`). The view then gives itself what a program that shows one
  message in a card gives it (`Given::a_cards_message`), and how it is laid out (`Conversation::laid_out_as`), a
  message as tall as it is and a whole conversation at its newest within the card.
- A card sets what it shows in from its sides, so an `inline` frame draws its rows out to its very edges
  (`Conversation::flush`) and their words begin where the card's own do. The box its replies stand in ends
  at that edge too, so their own words keep the room they have to its side.
- The host cuts an `inline` frame off at the card's edge, and one whose embedder is itself shown in a card
  is cut off there with it: such an embedder says so (`Given { in_a_card: true, .. }`, as a task and a
  quickchat a link's card unfolds do) and its conversation stays whole, `inline` too where that is all the
  card shows (a task's, a quickchat's, a chat room's), so that it stands at its newest. Nothing opens over
  the messages of either (`Conversation::opens_over`). An `inline` one has no field to write in
  (`Conversation::writes_here`): it is what the card is for, and a press on the card's title opens the
  place. A page's card opens no comments: the one message a comment's link shows is all it frames. Neither
  draws a button that opens a menu or the emoji picker, and a press
  that would open one, or a face's card, or a picture whole, opens the message in its room. What needs
  no more room works in the card: a link, a reaction already there, 👍, saving, the replies, a fold, a
  proposal's answers.
- A frame whose address names a thread draws that thread alone: its root, kept from conversations'
  `Thread` answer with the replies, then its replies and reply field. Its list fills the frame and
  scrolls inside it, the reply field at the frame's foot, and its rows rest on the frame's own
  background (the cap, the dragged edge, the line and the bubbles are a thread's below its message in
  a place with threads; a place without them draws a thread's replies as rows in its flow).
  The thread it was routed to is kept with the room it holds, so a view whose state new code takes
  over (the host hands a route out once) still draws that thread alone. Framed, it reads that thread
  and not the room's timeline, and a thread the frame is moved off closes. A route that names one of
  its replies lands on that reply, the thread read around it. The frame reads the
  thread without asking `THREAD_OPEN`, and tells it read in `SHOWN` as that thread.
- `ACCESSORIES` (`AccessoriesAsk { at, batch, slots, messages }`, answered
  `Accessories { items }`): what the embedder draws for the rows held, in the slots this view
  places (`accessories.rs`, `ui/accessory.rs`): `Byline` beside the time of a row that shows its
  author, `Gutter` beside the words of a row that shows none (its face column, or the margin where
  words take the whole width), `Under` below the body. Each
  `Accessory { message, slot, pieces, hint, action }` is one target: its pieces but a `Link`, its
  hint on hover, and one press for the whole of it where it carries an action; the first answered
  for a slot is the one drawn. A batch starts when the place opens or `accessories` moves, with
  an ask that may name no message, and its number is never used again; only the answers of the
  batch on screen are taken.
- `ACCESSORY_ACT` (told, never answered: `AccessoryAct { at, batch, message, action }`): a press
  on an accessory that carries an action, with the batch that answered it.
- `SEALED_OPEN` (`SealedOpen { at, seqs }`, answered `SealedOpened { rows, files }`): a sealed place's
  rows, each its blocks, or none while it is not openable yet, and what opens each file they attach (`SealedFile`); an answer that does not read is
  none for every seq asked. A row not answered yet is in no list, and rows that follow none the
  pane drew last (its first ones, or a jump's) are drawn once each has its answer; a row answered
  none says it does not open on this device, in the view's own words, and is asked again when
  `seal` moves. The answers are kept for each place while the reader stays the same. The
  view holds no key of the conversation, only each opened message's files' own. "Encryption details" in a sealed message's menu, and the lock
  by it, open a card of what the network holds of it, read as the card opens (`proof.rs`, by conversations-sealed's
  `held`, drawn by proof-view): the first bytes and length of what was posted, their SHA-256,
  and by account the public keys of who is in the conversation. Of one with an agent those are the parts of `EncryptedWords`
  one after the other, and the keys of whom `encryption` names as an opener: the person alone. With the seal it reads conversations' `Restarts`, and draws "Started again" above the
  first message past each place the conversation started again, so a reader sees why the older ones
  above it do not open (`ChatMessage::begins`). In a person's encrypted conversation with an agent it reads
  `EncryptedWords` instead, whose `since` is the newest message from before it was encrypted: the first past that has
  "Sealed from here on" above it, since what was said before stays readable by anyone, and what the agent posts
  there in the clear says under its words that everyone can read it (`ChatMessage::in_the_open`).
- `POST` (`PostAsk { at, message_id, blocks, in_timeline, files }`, answered `Posted::Taken` or
  `Posted::Refused`): a post the embedder sends, where `posts` is given or the place is sealed;
  the view refuses an edit in a sealed place itself. The embedder may hold one unanswered for as long
  as it needs. One it still held as the app closed, as the pane was taken down, or as the reader changed
  is looked for by its message id once its reader stands here again and, where the conversation does not
  have it, asked again under the same id. So is one the embedder's view ended without answering, as a newer
  version of it takes its place, once `Given { start }` says that the next one began. An embedder that hands no
  `start` leaves that to the writer: the post stands as not sent.
- `ROOMS` (`RoomsAsk { at }`, answered `NamedRooms { rooms }`): the rooms the embedder names, asked
  again when `rooms` moves (`named.rs`). An embedder moves `rooms` when a room's name, link or offer
  changes, or a room comes or goes. A message's `#word` that is one of their names alone links to it
  (`links::Rooms`).
- `ROOMS_OFFERED` (the same ask and answer): the rooms in the order the embedder offers them, asked
  once as a person starts a `#`, so an embedder reads what only the menu needs then. The menu opens as
  it is answered, each room by its `group`, writing `[#name](link)`; an embedder that does not know the
  ask is offered by what it answered `ROOMS`.

An embedder that hears nothing gets the defaults: no unread line, threads below their messages.
Fields and variants are only appended, and both sides read with `frame::decode`, which takes the
prefix it knows, so an embedder and this view on different Sets still read each other.

## How wide a link's card is

The card of what a message links stands under it whether its words write the link, the thing links the
message itself or an agent made the thing on its way there, and one place says how wide it is
(`ui/embedded.rs`). Folded, it is the design width `DETAIL` wide, so how its thing
stands and how long ago stay near its title in the widest pane, and the cards of one message
are as wide as each other. Open, it holds a whole page or task, so it takes up to the 768 px words are
read along (`full::COLUMN`), wider than a page's own column. A pane narrower than that, a phone's too,
gives it all of its width. It begins at the words' left edge both ways, in a quote, a folded part and a
slab too. Under the reader's own words, where those stand at the right in a box, it ends at the box's
right edge (`full::on_its_side`).

## A press on a link

A link or a mention opens at the press (`Conversation::open_link`, the host's `link.visit`).
In comments on a computer, a link to another item of the same program asks for `Beside`. The
conversation address gives the item directly. For links written by the program itself, `LinkedAt`
names the item while the link shows. A block or a quote in the same item still opens here. The
anchor and message number choose where to go within it, not which tab to use. A link with no known
item, a link in a room or a press on a phone asks for an ordinary visit.

A desktop that matches `Beside` by item brings an existing tab to the front. Earlier desktops
open a new pane for `Beside` even when another pane already shows the destination. The secondary
key still opens a link to the right of the reader.

A right press, a held finger or the Menu key on a link opens the message's menu on it
(`src/pressed_on.rs`), and Copy link address then copies the whole address of that link, whatever
words it stands under. The words hear it themselves (`InteractiveText::on_aux_click`), so the view
is told which link it was, and a card of a link opens the menu on that link too. A mention is no link
to copy. Opened anywhere else, from the ⋯ button or in an app that doesn't tell of the link, the menu
copies the only link the message has beside a message it quotes; of several it offers none, since
which one is meant was not said. A picture pressed so is copied the same way (`src/copy_picture.rs`).

## Web links

An `https://` link that reads as its own address shows, under its message, what the page says of
itself: its title over the site it is on, then its description and picture (`src/web_pages.rs`,
drawn by `design::link_card` with `LinkShows::Drawn`). It is as wide as another link's folded card,
stands unfolded until its chevron folds it, and opens the link wherever it is pressed. Its picture is
at most 360 by 240, and narrower where the card is, in its own shape (`picture::in_its_shape`), so the
card ends right under it.

- The device of whoever writes the message reads the page. As the message is sent, or an edit that
  adds a link, the host is asked for each page (`link.page`), which it reads only where the person
  typed or pasted the address. The message waits for none of it.
- Once the network holds the message, each page read goes under it by conversations' `ShowWebPage`,
  its picture put up first; where the picture does not go up, the words go alone. A page the host
  reads nothing of, or an op refused, leaves the link as it is, and only the log says so. A post
  discarded, or a view that closes before its message is held, shows no page.
- Every reader draws what the network keeps (`WebPages`, stood for the messages on screen), so no
  reader's device visits the page.
- In a sealed room no page is read and none is asked for, but of a message that stands there in the open.
  A host that does not list `link.page` (the web, an app older than it) reads none, and still draws what
  others' devices read.

## Links to messages

A bare link to a message on this network is drawn as the view SDK's link card, as any bare link
is, titled by the name its place's program gives the place (conversations `PlaceLabel`: a page's
block reads as its first line; followed while the card shows), captioned by the message's author and text as it reads now
(`Quotes`), a notice by what it says beside that title, under its author's name unless a program sent it (`named_author`). A press on its words
opens what the link names, as a press on the link written in a sentence does: a comment on a page's block opens the page at that comment. A link that conversations mints itself, which is what Copy message link gives, is its card
alone, with nothing to unfold: the app frames no view in one of the same program (`links::unfolds`). A
link of any other program unfolds. Unfolded it has no caption, since the message in it says who wrote it,
when and what, and it stands whole, as tall as the message drawn in a room: a long one is cut at its Show
more, which opens the rest in place. chat's and conversations' own links say in themselves which message
they name. One of any other program that ends in a number may name one too, as `task/7/136` does, and only that program can tell, so the view
asks (`LinkedAt`) and the card stands empty and frames nothing until it hears, a press on its arrow answered there meanwhile; one that names no message is that link's own card.

A notice with no subject whose link names a message is a remark, drawn as a quote the way a
reply quotes in chat: the place's name in a quote strip over the message's own blocks as they
read now, under the notice's author. A press on the strip opens the message as the card does. While
the place's name is on its way the strip stands empty, and where its program names nothing there, as
pages does for a block that is gone, there is no strip: the message stands alone, for its address
tells a reader nothing. Only where the message cannot be read either is the link itself written out. It
uses no host embed, so it draws the same on every host and on a phone. A page's Discussion shows
a block comment this way: conversations leaves an activity notice there with no subject and the
comment's link, and nothing is copied into the row. A notice with no subject that links anything
else draws as that link's card where embeds draw, and as its link where they don't.

A link followed within the room that is open keeps the reader at their row, and the threads they
opened open, until the rows around the message it names are read (`land_once_read`). Where that message
cannot be read they stay there, and the room's notice says why. A room not read yet opens at its newest
with that notice (`found_no_landing`): the place is there though the message is not. A card of one
message has nothing else to show, so it says it in that message's place. A reply that is not there leaves
its thread as it stands, with the same notice.

A composer that quotes a message says who said it and what in the words that message is drawn in
(`words_quoted`): a notice by its subject, never the address under it, a program's post by its line.
A message on the screen says itself in the frame it is quoted in (`src/tests/quotes.rs`). One not read
yet, or whose read was refused, is "Quoted message"; only one read and not there is called
unavailable.

## In the reader's language

The view speaks its reader's language (view SDK README, "The language a view speaks"). What it
keeps of its own making is read again when that changes: `Folded` holds the language its messages were folded in and
`Proposals` the one its cards were read in. A refusal and a note beside the composer keep the words they came in, since most are
a program's own words, and go once there was time to read them.

What goes into a post is the same in every language. A quote is written `> [Quoted message](link)`, the words chosen out of
the message as `>` lines under it, and that text
(`words::QUOTE_MARK`) is how a reader's view knows the line for a quote; `words::QUOTED` is only what is drawn in its
place. An approval's outcome is posted in English, and the refusal in it is worded by
`sentence::in_english(..)`, whatever language who approved it reads.

## Who owns what

Each part keeps its own state and its own reads, and moves alone (view SDK README, entities):

- `Conversation` (`src/state.rs`): the room open and its rows, the menu, find, what stands beside
  messages. Whatever only follows from it (what to read, whom to ask about, how the list lies) is
  brought up to it by `settle` (`src/lib.rs`) after it moved and before it is drawn. A draw only reads:
  `fold` makes a pane's messages of its rows as the conversation settles, `messages` hands a draw or a
  press the ones made last, and what the shown links read as is minted once a pass (`settle_rooms`).
- `Working` (`src/working.rs`): the marks of who is at work here and what each one's turn does, and
  `Linked` (`src/linked.rs`): how each thing the shown links name stands. Both move many times a second
  where agents work, so each mark, card and foot asks for its own line of them (`Entity::tells`) and is
  drawn alone. The conversation hears `Working` too, for what follows from it (the answers being
  written, the stories), and is drawn again only where the row of marks that ends a pane comes or goes.
  Given `at_the_end` it holds two things more: the conversations the embedder names, at work or not, as a
  second standing question, and `Latest`, the last page of frames of the one whose steps are in view, which
  asks on from the last of them.
- What a message draws is said in one place, `words_in` (`src/markup.rs`): its own words, those a fold of
  its holds, and those of each message it draws whole (a comment under the line of its page that tells of
  it, a message quoted), as deep as they are drawn. The links named and carded, the files read and what
  draws a row again (`ui::message::Seen`) all go by it, so nothing is drawn that nobody reads: a debug
  build stops at a file that is (`Files::tile`).
- The links the shown rows name (`src/links_shown.rs`) are read off those words once a settle, and what
  follows from them, names, quotes and cards, is told by that and walks no row again.
- `Telling`, the room's own (`src/story.rs`), only where the frame says `story` or `at_the_end`. For a
  `story` it holds the steps that led to
  each agent post shown, read once and kept by message since a frame never changes, and one standing
  read for each conversation at work here, which asks on from the last frame it folded. What it told
  of its posts is kept as its mark leaves. A call made beside a post may end after it: the frames its
  conversation goes on with end it, and a post left with one that had not ended when its agent came to
  rest is read once more. The room's rows alone say where a post's steps begin. A task's conversation can have
  led to its posts over thousands of frames, so given `at_the_end` it asks how many steps led to each (the
  `agents` trait's `Steps`) and reads the steps themselves only of an answer a reader opens. The question stands
  until each number is known; an agents program that knows no such question leaves the posts without the line.
- `Draft`, one a composer (`src/drafts.rs`): the words, the files staged, the posts on their way. A
  key press moves its draft, so its composer is drawn again and no message is. What a draft asks of the
  conversation around it is `settle_drafts`.
- `Thread`, one an open thread (`src/threads.rs`): its root and replies, its older and newer pages, its list and
  the links its messages write. An answer lands on the thread that asked for it, so one that comes late
  never lands on another thread or room.
- `Files` (`src/attach/files.rs`): each file a message or a draft carries, read once, and the one sound,
  video or voice that plays.
- `Gallery` (`src/attach/gallery.rs`): the files opened whole over the room, as the pages of a
  [`gallery-view`](../../../lib/screens/gallery-view/README.md) gallery, which holds which is seen, its zoom and its colours.
- `Picking` (`src/attach/picking.rs`): what the attach button opened, the composer it is over and the
  files conversations lists for it (`AttachedIn`), read as it opens. Which of them the draft has is the
  draft's to say, by the chunks both are in. It closes with its composer.
- `policy_view::Held`: who can edit the message whose menu is open, and the write that changes it.

## What it holds

What it received, for as long as its frame or pane lives. `Room::held` is every row the open
conversation holds: the timeline's, then each open thread's root and replies the timeline does not
list, then the reader's own rows still on their way. What reads something for each row held (its
files, the proposal it carries, who reacted to it) reads it from there.

`Conversation::left` holds each conversation the reader left (its rows, its threads, who reacted,
and where its list stood) and `Room::closed` each thread closed in the open one, whole. Neither
stands a question, so a conversation the reader left, or one in a frame its embedder hides, costs
the node nothing. Coming back draws what is held at once, before any answer. Another reader starts
with neither. A link that drops and comes back is the same reader of the same network: what stands
goes on standing, and nothing is asked again but what was refused.

New code takes the open conversation over as it stands (`src/handover.rs`), and so does a pane opened again
on the state of the one that was shut. Its rows and open threads are in the view's snapshot, and so is
where the reader stands in each list (`Drawn`). So the first picture, drawn before the host says a word, is
the last one of the code before: a reader far up is at their row, and a field within a row, as the reply
field of a thread below its message, keeps the keyboard and what is being composed in it. With the rows
goes all they are laid out by until the host and the embedder say it again: how the room is framed, whom
its field writes to, that its card is open, the rows supplied to it, how
tall its long messages are, the pictures drawn. A message a link named whose rows were being read is asked for
again (`Room::lands`), since no route is told twice.
Nothing is entered anew, so the newest rows, read again, join those held. Where more came meanwhile than
one read brings and the reader is up among the rows held, those stay as a window short of the newest
(`Conversation::tail_landed`). The route a pane is opened with is heard by the state it takes up too: where
it names the place that state stands in and no message there, the reader is there already. Three are read
as a room just opened is: a sealed conversation, whose words are in no snapshot, a tag's posts, and the
state of older code, which does not say where its reader stood.

Every page of messages is read as conversations' `Reread`, naming the rows held (`RowsHeld`): the
answer carries only the rows that are new or are answered differently, so an edit, a deletion or a
reaction made while the reader was away shows, and a message received once does not cross again.
The standing questions (`questions.rs`) ask the same way over the rows held as they stand, and put
each later answer together over those. A question names what was held when it was asked for as long
as it stands, so each later answer carries every row changed since then, not the newest change
alone. It asks the rows held and a screenful past them, and is asked anew once an older page or more
new rows than that screenful move what it must cover. A new read that may meet a held row takes
`rows_held`; one that asks past them, for older or newer rows, names none.

The view names no table of any program. What it shows is what a question answered, and the node says
when that answer has moved (view SDK README, "What changed"), so a program that keeps a fact
elsewhere from one version to the next moves nothing here.

In the open conversation, rows more than two screenfuls from where the reader stands go as they
scroll, and a room followed at its tail holds a window off its head however much lands. Notices left out
(`said_alone`) take no room on the screen, so they count for none of those rows (`room::is_told`). A run of one
program's posts folded into a row goes by its first post, and shows as far as its newest: at the foot
none of it is past what is shown, however long it is. A thread
the reader opened keeps its root and the rows between it and the window; a comment list's replies
keep no row.

An older page lands above the row the reader is at, which stays at the top, so its first row, the
one that asks for the next page, comes in out of sight and one page is read for each the reader
scrolls to (`src/listing.rs`, `src/tests/older.rs`). So a list that opens away from its end always
stands on a row, its first where no other is known, and a row opened at before the ones under it
fill the screen, supplied ones too, is stood at again as they land, until the reader moves. A window
that reaches the newest message becomes the list that follows the room's end, and stands where it
stood (`Drawn::gives_way_to`): supplied rows may come below that message, so the end may be far from
its reader. The message a link names stands at the top, so it says who wrote it though a row above
begins its author's run (`Drawn::opened_on`); one named while in sight under others is lit where it is.
A thread shown alone holds the first reply under its root as older ones land between the two, a program's
run that goes on into the page above is still the row read, and a tag's posts, let go, give back the row
read before them.

The row that asks for the older page is the list's first, in a thread the one under its root, whatever stands
in it: a message, a supplied row or the place of a deleted one. While older rows remain, the oldest one held is
held back (`Folded::held_back`): it says how the next one opens, and neither it nor a supplied row above it is
drawn before an older page says how it opens itself, so no row is missing between two that are shown. A row the
list is to stand on (the message a link names, the row a reader left) and the one it opened with already are
drawn at once.

The network's custom emoji are one followed answer, for the session. In a line of words the picture stands
over its `:name:` as a mention's pill does, so the line stays one text to select and copy; an app that
draws no range of a text gets the line in pieces, word by word (`custom.rs`).

Who somebody is (their name, picture and whom an agent answers) is asked for the accounts drawn and
no others (`view::accounts`), and a name stays empty until it is read. The menu after `@` offers
those already known here, the ones a question on the way finds joining them as it answers
(`Found::who_answer`), so Enter picks somebody seen before without waiting; a program's own account
is never offered. A chip's line names at most twenty who chose its emoji and counts the rest
(`SomeReactors`), and the phone's sheet pages through all of them (`ReactorsOf`).

The recent reactions (`emoji`, a list of texts) and the skin tone (`tone`, a number) follow the
reader across the account's approved devices: the view keeps them in its program's personal
Files folder through files-sealed's `settings` (see its README), and offers the values this
device kept before, which stand only where the account keeps none of its own. A
changed list replaces the shown one without reacting or moving the open conversation.

Of a picture in a message the view reads only its sides, by the file's first bytes (`file-reads`,
`sides`), so that its tile has its shape before it is seen. The picture itself is the host's to read, as
it comes near to being seen (`host_image`), so what is in sight comes first and what nobody scrolls to
is never fetched. Until the sides are known the tile holds the place of a large picture, and a video's
card that of its film. Files has let go of some old snapshots, and a file the message sealed is in no
files: there the first chunk says the sides, as it says a text's first lines.

The view remembers where an attachment is (`attach::Known`: its file object, how files holds it and a
picture's sides) under its snapshot and full path in the
host’s per-network, per-account view store, so the next run draws its tile with nothing asked. On a miss it asks conversations (`Attached`),
then files if the message holds no object: `Stat` at the recorded snapshot, then `Stands` for
what the path holds now. Until a file is found those answers are followed, so one that lands later
shows by itself. Only a match at the recorded snapshot is kept, never a sealed file’s wrapped object or a different version found at the head
when files has pruned that snapshot. The object and chunks still come from the host’s
blob store, not a second copy. A file of a sealed message is in no files: the message says its chunks and
its key, and the view hands the host both (`BlobUnseal`, `opens` in `src/attach.rs`) before it draws or saves one, so a
picture, a video, a voice and a download take the same way as an open file's from there on, and the device
keeps the locked bytes alone. A link to it, a page or a canvas drawn in the message and a copy of its
path need a path of files, so none is offered. Reads belong to the individual attachments in the open
window and drafts: one waiting for the network does not hold up any other.

A file that is no picture is a card (`ui::attachment::view`) or, where its text is read, a snippet
(`ui::snippet`): a press on its name opens it beside the room, once files holds it, and Download is
answered by a check on that button itself (`Conversation::save_file` gives the answer to the control
that asked). Until the host answers, each Download of that file turns and takes no press
(`Conversation::downloading`), so a long recording is seen to come and is asked for once. What keeps a
file on the reader's device says Download, as it does in Files: Save here is an edit, and Save message
the reader's own list. A read that failed puts Try again where Download stands, since there is nothing
yet to keep. A refused download stands in the open gallery, under the file it is about
(`Gallery::unsaved`), else over the messages. A picture that was not read or that nothing here can
draw says so in its place. A press reads it again, whole, and there Download takes it elsewhere.

Between a press that picks files and the files being on this device, a phone's composer says it is
getting them (`Conversation::picks_for`): a photo may still have to come from the cloud. A desktop's
own dialog says that itself.

## What was copied

A copy made from a menu or a selection says so in a line over the messages, in a room and in a
thread alone, once the clipboard has it (`Conversation::copying`), and the line goes by itself. One
made with a button of its own (a code block, what stands written in a closed conversation, a hash or a
key of an encrypted message) is answered on that button. Neither is a state: nothing is kept that says
a press was once answered (the view crate's `design::Answers`).

## Viewing attached pictures and videos

Several pictures of one message stand in one line (`ui::attachment::line`), in a room, a thread, a
quote and every other place that draws a message. All are one height and each is as wide as its own
shape is there, within the bounds in `attach::line`; one past them is cut at its sides or its top and
bottom, never drawn on a ground of its own. A video starts as narrow as a picture that has not arrived
yet. When it plays in the line, its tile grows to 16:9 and the line slides to it. The film fits inside
without cropping. Only the tiles beside it move, not the message. The app moves the line under a finger,
a trackpad, Shift and a wheel, or its bar, and keeps where it stood as the message is drawn again.
At its start a swipe to the right is Back as anywhere, and up and down over it is the room's.
On a desktop it is one Tab stop, and the left and right arrows go from a picture to the one beside it
and bring that one in. A picture turned to in the open modal is brought into the line it was opened
from, so closing goes back to it (`Conversation::slide_line`). One picture alone keeps its own box and
stands in no line.

A single picture and a gallery share the same modal, on a desktop and on a phone:
[`gallery-view`](../../../lib/screens/gallery-view/README.md) draws it, out of the picture's place and back, and says what a
person can do in it. The files its pages show are Chat's (`attach::gallery::Attached`), and so is a page with
no picture (`ui::attachment::gallery`). A phone uses its own viewer for a file the view cannot
show, including a picture when the host cannot read its colours (`Conversation::see`).

A picture staged in a composer opens in the same modal from a press on it there, in a room, a thread
or a frame, with the composer's other pictures beside it (`Conversation::see_staged`), on every phone
and desktop. It needs no connection and no finished upload: the modal draws the device's own copy
(`Attached.photos`), so one still going up or one that failed opens too. Download and the picture's ground wait
for its bytes to be up, and come on in the open modal as they are (`attach::gallery::landed`). Open in Files is
not offered, since files holds nothing of a draft. A picture restored from a kept draft has no copy on the
device, and opens once its locked copy is read back. The press changes nothing in the draft and raises no keyboard on a phone; the
× over the picture's corner takes it out of the draft and opens nothing. Each picture keeps room above and to the right for its own × and its press, so
it stays clear of the next card and of the edge of the scroller even when the pictures wrap.

A tap on a video plays it in its message, in a card or in the line. A second tap pauses or resumes it.
This is the same in a room, a thread and a conversation on a task. `attach::plays_video` says which
files can play. `Files::press_video` starts one from the names and lengths of its pieces, so it need not
wait for the whole file. On a computer a click on a still plays the video in the gallery instead. Play
on a lone card starts it in place on either device. Play, the seek line and Full screen are separate
controls, so a screen reader reaches each one.

Full screen takes the playing or paused video into the gallery. Back or Close puts it back in the
message. `Files` keeps one `Watching`: `origin` names its pane and the card or tile it came from, even
if another shows the same file. Leaving the room or closing that pane ends playback. Folding replies
leaves a film in the room alone. Only its current `Place` draws the player, with the same name and file in
both places. The app carries the player across the move, including a seek still on its way. Older apps
may reopen the video. Stepping to another file stops it, as does closing a video started in the gallery
itself. In a wide touch window the film fills the screen; pausing shows the controls over it. Download
opens the phone's sheet for saving or sharing.

An app that draws video may not play this file. On a phone `Watching` keeps the tap until the first
picture (`Live`), another press or a move out of the message. If the player answers `Failed` or
`Unsupported` before then, that tap opens the device viewer directly. The app decides whether the
press still counts. If not, the next press opens the viewer. A denial or a failure during playback
says why the video stopped instead. Playing is not a wait: only a file still coming has a spinner
beside its size. A still cannot open the viewer or speak for the player.

The viewer needs whole files, so `Conversation::handed_on` sends only the selected video and the
pictures beside it, never a second video.

How far a video or a GIF is stands on a line that is dragged to take it elsewhere (`design::play_line`): under a
video that plays in its card, inside a playing tile, under a lone GIF, and at the foot of the modal
with Play and the times. GIFs that share a line have no bar there: the line of each would be as wide
as a thumb. Each has one in the modal. Whether a GIF stands is the app's to keep, so one that is held in its message is held as it
opens whole, and the other way round: `Files` and the gallery each keep in a `Played` only what they were told of it.
Of the one video that plays, `Files` keeps it all. A video that has played to its end stays, full and held, to be
taken back; an app that tells no length has no line, and there it goes back to its first picture. The button of a
card's video is Stop while it plays, which puts it away, and Play while it stands, which has it go on.
A row is drawn again when the origin or place changes or the line changes its look (`Played::turn`),
not for each second.

## A voice

A voice is an ordinary attachment, an Ogg Opus file, whose own meta in files says how long it is
(`sound.ms`) and how loud along the way (`sound.levels`, one byte a level in hex). `src/voice.rs`
writes both as the voice is kept and reads them back, so a card draws its bars before a byte of the
sound is read, and a sound without them keeps the file's row. The card (`ui/voice.rs`) plays it with
the app's own placed `sound`: one voice at a time in a conversation, held where it is by a second
press, and what is left of it is counted down. The app says where the sound is as it begins, at each
second and as it is held, and the bars fill from one to the next in steps, so a playing voice costs a
frame a bar and one at rest none. An app that plays no placed sound (`Hosted::draws`)
shows the file's row.

What records a voice is a strip of one height in the composer, but for a microphone that was refused:
the app words why, so the strip is as tall as those words are.

What a voice says stands under it, whole however long, in muted text, since a machine wrote it down and
may have misheard (`src/spoken.rs`): conversations' `Voices` is followed for the messages held that
carry a sound, and no other room asks it. While the words are being written the line says so; a voice
nobody speaks in says that; one that could not be written down offers another try, and one posted
before the network wrote any down offers to have it done (`WriteDown`). Nothing stands under a voice
with no words where no computer of the network writes voices down (`Said::Off`). Copying a message and
finding in the room read a voice as its words, and whoever hears the message hears them after its name
(`heard_of`).

## Fenced blocks that draw

A message's `mermaid` block draws as its diagram and a `json-render` block as its screen
(`crates/lib/screens/fence-view`), in its room, its thread and the page or task it is said on alike; any
other block, and one whose source does not read, stands as its code with its copy button. A block is
named by its message (`fences.rs`) and its place in it (`markup::block_key`),
`chat-message-<id>-block-<n>`, wherever the message is drawn, a quote of it too: an op a reader
settled on its screen in one place is settled in all of them, and stays on this device as a mark,
never its words, under `reader/<signer>/settled/marks`. A screen that asks (`queries`) is asked as
the reader while it stands in some place, and is told when its message was written, or last edited (`Whose::written`), which it
says beside a value nothing answered. A
diagram's zoom and source switch belong to each drawing (`Whose::fence_at`), since a room, its
thread and a quote are each as wide as their own column.

## Where an agent wrote from

After an agent's name stand a few words for the place the conversation that wrote the post is bound to
(`origins.rs`, from the `agents` trait's `At`, asked by the messages it wrote): `inbox` for the agent's current conversation, a room or
its thread by the title its program gives it, a direct room by its peer, any other resource as
conversations' `view::called` calls it (`task 1952`, or `page` where its id is a number nobody
counted), and `conversation N` for one bound nowhere. A room whose title is not read yet draws no
words, and one that has none for this reader is `a room`. Where that place is not the one on screen, the
words are a link that opens it, by the path its program gives it (conversations `Label`), and a thing
called by a number says its title too, cut where the line ends: a press goes from what a task's
conversation said in a room to the task. A pointer over the words reads the
resource's title, the conversation's topic and its number, a line each. The place's key is never
drawn.

On a computer the badge gives up the manager's name first, but keeps room for “Agent”
(`ui/message.rs`, `header_badge`). Then the place is shortened, then the author's name, so the
clock still fits in a thread beside the room.

On a phone an agent's name, these words, its badge and the time stand on one line
(`ui/phone/message.rs`, `byline`), so a post is as tall before who manages the agent is read as after.
What does not fit is cut in this order: the badge, never past "Agent", then these words, then the
name. Until the message is there how its agent stands is said in their place and cut as they are, never past
"Writing". The time, `Saved` and what the embedder draws there (`Byline`) keep their width, and an author's
status is cut to what is left but keeps as much as the badge does. A line with no badge that is a message already
goes on to a second one, since a post of the reader's own may say there that it was not sent, with two
buttons, and so does an agent's in the largest letters.

## Words over another screen

`Given::floats_on` is for an embedder that stands the conversation over whatever screen the reader is on
(`ui/floating.rs`), on one ground that the embedder draws and gives its outline. So the conversation draws no
ground of its own: an answer stands bare on it, the reader's own words in a soft box at the right, and an
answer under way is a line that says what is done now and opens that work at a press, whose room stays once it is
over (Agent marks, below). The field has a row of
its own with no box, parted from the words by a line. No name, face, time, day or unread line is drawn beside
them, nor the hover's actions: a press on a message, and its menu, reach those. Who hears the conversation is
told all of it. Its colours are those `design::Afloat` gives a ground over another screen, which the embedder's
is drawn in too.

`Ground` says where the field's row stands. It is `field` pixels tall while it holds one line, so what the
embedder draws beside it, clear by `left` or `right`, stands level with it. It is at the foot wherever the ground
stands. There is one button in it beside the paperclip: the microphone, and Send in its place once there is
something to send. The debug line over a post's words is drawn on no such ground.

The words fade out in the ground over the frame's top `FADES` (`floating::fades_out`), so they come and go there
without an edge, and what the embedder draws right over the frame needs no strip and no line under it. The oldest
message rests clear of that, by a row over it that is there only once nothing older is left to read
(`OverTheFirst::Clear`): the older ones would come in under it and push away what is being read.

The view draws nothing at all, and takes no keyboard, before the first messages are read
(`Conversation::is_yet_to_float`), and from then on its field, or a notice in its place with the messages over it.
So the embedder keeps what it shows in their place until the frame is as tall as the field, and does not go by any
height: the app draws a line of its own in the frame while this view loads.
Escape goes first to the input method while composing a letter, then to an open list of names.
In the desktop edit box the next Escape does what Cancel does: it leaves the message and the separate
draft unchanged. The message list gets the keyboard back for an edit opened by key, the pane's
composer for one opened by pointer. Outside the box Escape releases a chosen message or a copy range.
Otherwise it belongs to the embedder.

## Words at their whole width

`Given::full_width` turns this on for one frame, and off each message stands beside its face. The words stay
the size they are and what stood around them goes (`ui/full.rs`, and `ui/phone/full.rs` for what a phone
alone draws). On a desktop the messages, the field and what stands between them (the line over it, a message
being edited, the count of those chosen) stand in one column of at most 768 px in the middle of the pane,
since a wider line is hard to read along, and begin at one edge in it (`full::edge`), the rows an embedder
supplies among them too (`full::inset`); the hover's actions, the arrows' cells and an author's status stay
as they were:

- A ground means one thing: the reader's own, their words and the field they write in. Their words stand
  in a soft box at the right, on a phone and on a desktop, under no face and no name: the side they stand at
  says whose they are before a word is read. They take the width there is, so a line of
  theirs wraps only where the pane ends: their time stands at the left of the
  box where the line has room left for both, and on the next one, at the box's edge, where it
  has none. The layout says which (`full::beside_or_else_under`: a row that wraps, the words first).
  A post on its way has that room already, as wide as the newest time that landed
  (`full::room_for_the_time_it_lands_with`), so it stands still as it lands. What they hand
  over stands outside it, so no box holds another: a table and code as wide as the pane, a link's
  card, a quote, a picture and a file at the box's edge, as wide as they are (`full::own`,
  `full::is_own`). A quote that shows a table or code, one in a
  part unfolded in it too, is as wide as the pane (`markup::shows_a_figure`), and what a quote holds begins
  where the words it quotes do. Anyone else's run from edge to
  edge under its head: a face, the name and the time.
- The head is where the eye finds the next message, so its face is taller than a line of words
  (`columns::Head`). On a phone two lines stand beside the face, the name as large as the words and the
  time under it with what else is told of the post, and the face is the one of the design's scale
  (`Ladder::avatar`), no taller than the two: a larger face or name fills the screen and says no more.
  A reply hung below its message keeps to one line, as its smaller face does. On a desktop the head is
  one line. The name is as large as the words. Only the face (`full::FACE`) stands taller. The space
  over the head gives it most of its height, since a message must not fill the screen. Who types has the same head
  (`answering::Head`), what they do where the time will stand, so nothing in it moves or changes size
  when the post lands.
- A line as wide as the pane, or as the column on a desktop, parts two messages that both stand bare,
  since neither has a ground to end at. Between two replies below their message it begins at
  their faces, clear of the line they hang on. It is stronger than a figure's rules, which stop at the words'
  width. The reader's own part by their ground, so over and under them there is space alone, and no line
  stands where a day, an unread mark, a seal or a conversation started again, or a thread's count of replies already
  does. What parts a message is worked out with the runs (`mark_message_groups`), and the draw adds
  nothing to it (`full::parting`). There the one over the first drawn is known, or, where it is not read
  yet, taken for a bare one, so the first has its line before the page above lands and stays where it is.
- An agent's post always has its name, since it is an answer of its own. A person types in bursts and a
  program tells events, so a post of theirs that is a single paragraph or notice goes on under the name
  over another such one, as the reader's own go on under theirs. Its marks (the lock, an embedder's own) then
  stand in the right margin, so they take no width from the words and nothing below them moves.
- The dots of the reader's own post on its way stand in the lower edge of its box, which has that room
  whatever the words are; one of no words has them on the line of its time.
- On a phone, where a post was written from, and what debug mode says of it, stand on no line of the
  message. They open with the card a press on its name opens (`post_debug::about`).
- What a piece is says how it is set (`markup::Part`). A figure stands between two rules as wide as the
  words and with nothing round it, as print sets one: a table, its columns sharing that width by their
  longest words (`markdown::ruled`), code, which names a file and no language, and a screen or a diagram
  (`json_render::Stance::Ruled`). A thing to open stands in one line round it, in
  the page's own colour, so it stands off a row that lights: a link's card (`LinkCard::slim`), its chevron
  after its words, a file, a snippet and a recording.
- A line that is nothing but links, by their addresses or what they read as, whose cards stand under
  it is not drawn, since it says the same twice. A link in words of the author's own stays, and so does
  one still being written, whose card waits.
- What is under way stands once, over the field (`ui/strip.rs`), in place of the marks under
  messages, the end row and a thread's foot: who is at work in the conversation the pane shows, one
  that moves before one that waits, then in a thread the unfinished work its messages link in the
  foot's order. A row says the work first (working-view's `Given`, read for the marks of this
  conversation alone): the thing the agent's conversation is bound to, else the words that opened
  the thread it answers, else the words that asked it, else its topic, passing over what the pane
  says itself, so the rows of one thread are told apart by what was asked in it. Under that stand
  who does it, what it does now and when it was asked. Work nothing names is called by who does it. The agent the row of a linked thing names is said by
  that row alone. One thing is one line, with what is being done after it, and a press opens it.
  More are the first with the rest counted, and a press unfolds them. Marks are read a page at a
  time for the whole conversation, so where more follow, the count says so (`3+`, or `more` past
  one) and Show more ends the rows, or stands alone where none of those read is the pane's. The line
  goes away with the last item.
- The field is one line on a soft ground, a plus at its left and the microphone or Send at its right
  (`ui/phone/field.rs`). It grows with its words. A thread's offers its share to the channel once it
  holds the keyboard or something to send.

## By ear and by the keys

`heard.rs` holds what a person who does not see the screen is told, and each fact has one place there:

- **A message is one thing.** `line` says it: what stands over it (its day, New), who wrote it, its
  words with each picture and file by name, its time, whether it was edited, how its sending goes, its
  replies with how many are new, and its reactions. It is the label of the message's cell on a desktop,
  and the cell answers a reader's ask for its menu (`with_its_menu`). On a phone the row is an `Article`,
  read whole and stopped at once, with the same menu. A new mark on a message goes into `line`. Who
  wrote it is said by `ChatMessage::spoken`, which is "account 7" until the name is read; `author` is
  what the eye sees, and is blank until then. In a pane read whole a message says which it is (`placed`)
  and its list alone of how many (`holding`), so one that comes changes no message but the last.
- **Up in an empty main composer on a computer** puts the keyboard on the message list. The field
  claims that arrow only at the start, with nothing drafted and messages to move to. In the list,
  T opens the thread to write a reply. Like E and Delete it takes the message under the pointer,
  otherwise the one the arrows have reached (initially the last). On a phone with a keyboard it
  takes the focused row. Only E and Delete require a message of one's own. T follows the thread
  button, including on a reply also posted to the room, and opens no thread inside a thread.
  The message menu shows the current keys for Reply in thread and Edit from Settings.
- **What comes while the person is elsewhere is told once a pane** (`told`, from each pane's `Drawn`): a
  message that came, by who wrote it and its first line, since a long one cannot be cut short; the
  reader's own, sent or not; an agent that begins, where it answers the reader or stands at the end, and
  one no AI account answers begins once one does. What the room tells is `told_of_the_room`, once over all
  its panes, and why no AI account answers here is among it.
- **What a draft tells is drawn with the composer** (`told_of_the_draft`), so a key typed draws the
  composer alone. The field names the list its arrows walk (`mention_view::list`), so the person picked
  after an `@` is heard as they move. What a step or a zoom in the gallery tells is the gallery's own
  for the same reason. A step off a playing video also puts its still back in the message.
- Nothing live is drawn in a message's row: a row scrolled away and back would be told again.

## In a narrow pane

`Layout::ladder` is the pane's own (`window.ladder()`), and where it is `narrow`, as the largest letters
make a phone, everything stays in reach (`src/tests/narrow.rs`). A phone lays its messages at their whole
width, as above. The composer's field stands over its controls. Where the timeline fills its room and
its composer stands below it, the whole composer scrolls in at most half the room's height, not a share
of the phone. That leaves messages in sight even under Join. In a fitting pane the field and controls
scroll within a share of the pane. A refusal scrolls once unfolded. The menu, the lifted message, the
delete dialog, the picker of files and the gallery wrap, and scroll to what is left.

## Debug mode

The view follows the host’s debug setting (`HostDebug`), and a switch of it changes the open conversation.
No mode shows the block a message was written in: whoever saw the number asked what it was, and it says
nothing about the message.

On both desktop and phone, debug mode shows each agent post’s conversation and,
when the answer has recorded, its model, requested effort (when known), input and output
tokens, cached input and available context percentage, the tokens left out where whoever
answered told no count. The `agents` trait's `At`, asked which
conversations wrote them, tells the visible agent posts, and a post it accounted for is not asked about again. Parent activity notices such as those in Pages Discussion
use the original post for diagnostics, not for the notice’s own links, actions or label.
A later change of settings never supplies a missing effort.

## Agent marks

While an agent works in the conversation, a small mark under the text of the message it answers
says `<name> · thinking…`, the tool it called last in words with how many tools its turn has
called (`<name> · searching code · tool 9`), `<name> · writing…`, or `waiting…`, `retrying…` or
`stopped`; `<name> · received, waiting its turn` stands beside each message an agent holds while
its turn elsewhere runs; one answering no message, or one not loaded, stands at the end, where the
words of the messages begin. It goes at once, for what takes its place stands there already. A tool's
words follow a picture of its kind, which looks, writes or runs something as the `agents` trait says, and each
new line pushes the one before it up and out. Pressing it opens the
agent's conversation, by its number, in a pane beside it. The view reads the marks of the program that runs the agents for
the whole conversation as one standing question (`working.rs`), and the turns of the
conversations it holds (`Turns`) as another; where a mark stands, what it
says and how it is drawn is `working-view`'s, shared with chat-view.

An agent that stopped goes on only once somebody acts, so its mark, its line over the field
and its row there are red, while whatever goes on by itself is quiet or blue. A press leads to why it
stopped and to Try again, which stand in its own conversation alone.

When the last mark moves under its message or goes away, it leaves no empty row above the field.
The last message sits as close to the field as it does when the reader reopens the conversation.
This holds for a list of messages, a full-width conversation and one over another screen.

An answer's words are being written for as long as they stand here as no message yet: its mark says
so until the room lists it, also once its reply was heard to the end (`tell_heard`). Words that may give way are
none of those, and there the mark says what the agent does.

An agent that is written to encrypted is told the words by the person's own apps alone. So while this one can't reach
the computer that answers, which may be the person's own and off, the mark says that the agent waits for that computer,
by its name (`Conversation::waiting_for_a_computer`), and not that it thinks. Elsewhere the words stand on chain and are
answered whether or not this device reaches who answers, so nothing is said of it there.

While no AI account answers what is asked here, the mark says that it waits for one, and a line over the field says
why and holds the one press that ends it (`standstill.rs`, `ui/standstill.rs`), from working-view's `standstill`.
It names the reader's own account first, for nobody else can put it back in use; then the limit that ends by itself,
with a time only where the provider gave one; then whose account it is; then that the network has none. The press
opens that account's sign-in or key or the form that adds one beside the conversation, so the answer is
seen as it comes. The path is the provider's own. Where harness holds the agents seat its **AI accounts** tab
frames that path (`harness_contract::in_ai_accounts`); elsewhere the provider opens it directly. The line stands once a provider however many questions wait: in the thread that fills its pane, else in
the room, whose line is in sight of a thread open below its message, and
never in a card of one message.
It is no message, so it keeps its room rather than lie over one, and it goes as an account answers: as the first
words of the answer are heard, or as some of it lands where none are.

In a frame given `story`, work on the timeline itself is drawn as its story in place of that mark
(`story.rs`, `ui/story.rs`); a message still held, work in a thread and an agent whose steps nobody tells
keep the mark. Where a model did not answer, `Open to try again` opens the conversation on the screen of the
program that runs its agent, where the model is asked again.

## Work on the thing a conversation is of

In a frame given `at_the_end` each agent at work on the thing has one place under the last message, whether its turn
goes on, waits for a build it started, or belongs to a conversation that never spoke here. `Working::agents`
says who stands there, from the marks of this place and the conversations the embedder named, each of those once:

- The one named `first`, a task's owner, comes first and stays while it rests, with what the embedder says it
  waits for. At work it shows its latest steps, the one under way last. It says when this stretch of work
  began, from its last words here or the message here that asked it. With neither in view it gives no time.
  Until its sessions and whether the conversation is sealed are read, and where the embedder says nothing yet
  (`Rests::said`), its line stands empty under its name, as tall as with what it rests on, so that no word over
  it moves when that comes.
- Two more have a line each, in the order their conversations began, with what they do and for how long. The
  rest are faces in one line that opens to such lines.
- A press on an agent with one conversation opens that. One with several lists them right under its name, those at
  work first, each by its topic, what it does and since when (working-view's `session_line`, as a task's Details draw
  them). Each session follows the resource it is held for, not the one showing the list. Its resource’s
  wait comes before a booking. Session lists and the steps beside an answer use working-view’s `Hold::of_work`
  to show a booked time on the reader’s clock. An idle session says `Stopped` only for a resource under way with no wait.
  The first one's list takes the place of its steps, which are the steps of one of them alone. While
  the embedder knows some only, one conversation is listed too, never opened as if there were no other.
- An answer being written stands for the conversation that writes it. Its agent has a place at the end meanwhile only
  by another conversation it is at work in.

Nothing stands there over older messages, since that is not where the work goes on, nor in a sealed conversation, whose
steps nobody tells. `Latest` reads the newest page of frames, then only what came since. It keeps one page
and the calls still out. A build that started before the agent wrote here can thus say how long it has run
from a minute on. Only its call gives that time: a progress notice moves the session too. Without that frame,
as in a helper's line or the list of sessions, the build has no age. The line over an answer never takes its
count from these frames. It has the number the program that runs the agents counted, a refused call and a
post elsewhere among them, which the steps it opens to leave out.

A reader who turned the murmur on feels an answer being written here: while `host.felt` says so and
the view is on screen, `Haptic::Murmur` goes out as the words of an answer already drawn grow. An
answer opened midway comes whole at once, and its first pieces may be felt at once with it.

## What someone is up to

Pressing the author's face opens a card. When a program keeps rooms, the card offers Send message
for another person or an agent (`rooms_trait::direct::offers`). A computer or program keeps its
profile link without an invitation to write to it.

Pressing the picture on the card closes the card and shows just that picture on a plain dark ground,
so the card is not seen leaving behind it. The picture and the surface backing transparent pixels
fit together inside the measured dialog, which can be shorter than the height reported to a frame.
The dark ground extends under a phone's clock and home bar, but the measured room stays clear of
both. Pressing outside the picture closes it.

The custom status an account sets on its profile (identity's `Who`) stands last in the head of
its posts, after the name and the time, on every width. One that changes while its post is on screen
rolls up out of the way of the next (`design::rolls`), and a post that scrolls into view shows what
stands. It is asked for the writers of the messages held and of the answers being written, a question
each (`statuses.rs`), so the head of an agent's first answer here has it before the message lands.

## An answer as it is written, and the face beside it

An answer an agent writes to a public place stands in its place in the list as it is written
(`forming.rs`): its words come in as it writes them, and the post that lands takes over the same row.
In a direct conversation encrypted with an agent the feed is encrypted too (`sealed_heard.rs`): the view reads where
it is said from whoever runs the agent (`sealed_talk_trait::SealedTalk`), hands how it begins to its embedder, which
has the conversation's key and answers the feed's own (`HEARD_KEY` of `conversations_sealed::frame`), and draws the
text the reply ends on as words that may give way until its message lands. A stream that breaks, or a computer that
is away, is asked again at the next block for as long as the feed is named, and bytes heard already say nothing twice.
A line of them is one text, as it is in the message, and no word is a box that moves by itself: a box is as wide as
whole pixels and never breaks inside, so a line of boxes would break elsewhere than the message does and jump as it lands.
The newest words of the last line come from faint to clear (`Newest`, `comes_clear`): the words before them hold the line's
ink, and the newest take the colour of the box round the line, another box for each piece, which comes in once by the app's own
motion. The change is a colour's alone and falls between two words, where the letters are shaped as they are in the message.
An answer is heard, for every conversation at work here, where the program that runs the agents says each reply is said
(`working_view::Heard`), and one that grows is added to its row and asks the chain nothing. A reply that
is begun again, by another computer that answers it, takes the row of the first with it. What becomes of it is
for whoever runs the agents alone to say (the fates of the `agents` trait's `Now`, asked by `forming::tell`), in a question that
stands from the moment the row is new: a row stands until the room lists its message, and leaves only once it is said
that it becomes none. That conversations has no such message says neither, since a node answers each program's
questions apart, so one said to be posted keeps its words until its message is read, and an encrypted one until it is
open here, since no pane lists it before (`Conversation::has_listed`). Where the host follows no lane, or the chain has more than was heard, the drafts in the `agents` trait's `Now` tell the text after what is held, for the conversations whose mark says
they write or whose words stand here, and for no other, so a mark's own question stays free of text. The two are read
apart, so words may be told before the mark says that their agent writes: they are then by whoever said the words held.

Words that their agent may yet replace, since its turn goes on (`Draft::may_give_way`), are grey, as every post is
that is no message yet (`design::unconfirmed`). They stay through whatever the agent does next, and what it says next
takes their row as soon as it has a word to show, so the row is never empty between the two and nothing that looked
like its message is taken back. What is heard may be ahead of the chain, so words that gave way to a post heard are not
taken up again while the chain tells them still. They are ink once the turn has ended on them.
In a frame given `story` the head of an answer being written says right after its writer's name that it writes, or what
the agent does while such words stand, where the place it wrote from comes with the message (`by_the_name`): so no line
over the words goes as they become one, what is read stands still, and the quickchat circle at a phone's right edge does
not lie over it. That agent stands nowhere else: not at the end either while the room lists the
answer and the marks, which a node answers apart, still say that it writes (`told_by_its_answer`).

The newest face of an agent in a list says whether the agent is at work there (`worn.rs`,
`design::stirring`): asleep while the marks hold none of its own, up and swelling once where its row
stands as it is called, glad and then asleep again once its work is over. The older faces only say who
wrote, and so do those of an agent whose marks are not all read, whose turn stopped here, or whom
another network runs. The face on its card says what the newest one does, whichever face was pressed.
Where that agent's story stands at the end, or its line in a frame given `at_the_end`, its own face there says it
is at work, and every older one stays still.

## The first post of a room

An agent's post that is all a room holds comes word by word to a reader who looked at nothing there yet, as if it were
written before them (`Conversation::first_post`, `comes_in_turn`). It is posted whole: the row has its full height
from its first frame, a screen reader, a selection and a copy meet all of its words, and nothing here waits for one of them.
The words are hidden (`Comes::Hidden`) until the host drew that frame and the app said that this reader looked at nothing in the room: a room
is most often the first thing this view draws at all, and a host plays no `enter` in a view's first drawing. Each
word is drawn over its own place in the line's one text (`draw_over`), a link's with the space after it so that the
line under them goes on, and comes from faint to clear in the app's own motion, later the
more words are before it (`comes_at`), so with reduced motion all of them stand at once. A piece that is no
words, a card among them, comes in its turn too. What is left after six seconds comes together.

Whether it was looked at is the account's to say and not this device's (`WatchReadParts`): the place was read on one of
its devices, and no notice of it is unread still. How far it was read says less than that, since a press on the room's row
in the sidebar reads it through before anybody saw it. It is asked once, as the post is first laid out (`settle_first_post`), whether or not anybody looks at the
window yet, and beside what follows the reader's place, since that one sets out only once somebody looks and moves as they read. The words
stay drawn each by itself until the row leaves the screen, whatever is posted under it: a line of them may break
elsewhere than the text does, and so nothing moves in the reader's sight. Then the message is as any other. A person's
post, one of several and one in a conversation that is no room stand whole.

## What a linked thing stands at

A link's card says under its title how what it links stands, in place of the link: the agent at work
there and what it does, what it waits on, `Stopped` where nothing says what it waits on, or its
program's word once it is over (`linked.rs`). What it waits on is worded by `working-view`'s `Hold`, the same
on every screen. A thread's foot, over its reply field, lists the
work its messages link that is not finished (`ui/foot.rs`): one line, the work waiting on the reader first,
else the one that moved last, with the rest counted beside it and unfolded by pressing the count, and with it
the work that links them (below); pressing a line opens its work, and the foot goes once all of it is over. The
view keeps none of it and nobody writes it: whether a thing is over is its program's (`link_standings`, read by
`view::labels::Standings`), who is there is told by the program that runs the agents (a standing question
for each link shown, so an agent that moves is read again at its own link and at no other, with `Turns` for
the ones at work), and which links a thread's messages write, loaded here or not, is conversations'
(`ThreadLinks`). How they compose is `working-view`'s `Stood`. Each card holds the space for both lines
while it waits for its own answers. If its program says it is under way but the question of who works there
is refused, the card says `Status unavailable` under its title and the foot omits it. Neither a slow answer
nor a refusal holds up the other links. A link to a message keeps the message under its title. In a sealed conversation the network reads the links of what stands
in the open alone, so a thread's foot there lists only the work that links its messages. A listing longer than a screen is asked again twice as
long until it is whole.
A card whose link comes to stand another way while it is on screen turns its line over and is washed once in
the new state's tone (`Linked.moves`); another tool its agent takes up changes the words alone.

A message's row lights under the pointer, or a finger while it is down, where a link landed on it, while
its menu is open, where the keys chose it or Shift took it, and where a find stands. Everything in the row
is drawn with `Theme::on_any_ground`, so a card, a table, a picture's frame and the replies button stand as
far off a lit row as off the page. A card with a line is filled with the page's colour besides, as the
reactions and the replies button are: in a room at rest that shows nowhere, and in a lit row the whole card
stands out and not its line alone.

A press by hand on a message chooses nothing (`press_message`): no row stays lit and no actions stay
open. A desktop shows a message's actions while the pointer is over it, one being edited like any other,
and a phone opens them for a finger held on it. Where they lie follows from the message's own top line, so that they cover nothing
written there (`with_the_strip`). Under its author's name they lie at the end of that line, and where the pane has no
room for both beside each other, as in a narrow thread, they hang over it whole. A message without a
name over it, the reader's own at full width among them, has them half over the row above, clear of its first
line of words. Over the top message of a list stands its day, so what hangs there is not cut off. All a press leaves is where Shift starts to take messages from (`CopyRange`), which
shows nothing and goes with the next press elsewhere. On a phone Enter, or a screen reader's press, opens
the message's menu. On a desktop it chooses the message: its row lights and its actions stay, so the arrows
reach them, until it is pressed again, or until Escape, an arrow to another message or a press by hand.

## What links a message

A thing may link a message with nobody writing the thing's link there, as a task does the message it was asked
for in, and then its card stands under that message, on every screen (`linking.rs`, conversations' `Linking`,
one standing question). The view names no program for it. It asks for the messages it holds: the stretch of the
timeline loaded, and each thread open or shown in part whose first message is outside it. The card yields where a
message on screen of the same thread draws one for the same thing by writing its link, as opening the
thread may show, so a thing is carded once in a thread; a link that spells its program by a former name counts as the same.
Where agents' work is told as a story (`Given::story`), it yields to the card an answer shows among what was made on the
way to it, whichever message it stands under.
A deleted message shows none. The card is the same as a written link's: how the thing stands, its chevron, its
answers. It does not depend on who wrote the message, since the link is told by a program of this network and not by
an author, but an app that draws no views in a message shows none. In a sealed conversation it stands too, since the
link is public at the thing's own program and asking for it tells nothing of what was said.

## A card the reader answers on

A linked thing's card opens by itself when both hold (`offers.rs`): it waits on the reader
(`link_standings`), and its program offers the reader something to do on it (`link_actions`). Neither alone
is enough: a task waits on people and offers no answer on its card, and an asker may take back a request that
waits on somebody else. The view names no program for it. Such a card stands whole: its label written out, its
frame as tall as what it holds, with no scroll of its own, told by `Given::titled` that its label is already
written over it.

An answer may be a signature, so nothing may slide under a press:

- Every card found wanting an answer when the room opens opens together, in one step.
- One found later, because it arrived, was scrolled to or came to wait on the reader, comes folded while an open
  card still wants its answer. It says it waits on the reader, and one press opens it.
- A card neither folds nor opens because it was answered, here or by another signer. Its program takes its
  buttons away and its line says how it ended. One that opened by itself is folded the next time the room opens.
- The reader's own press wins, and holds until their next one, though its thread closes, its rows leave or the
  card is answered.

What a card shows of its offer is one value, `offer_stands`: whether it stands whole and whether it stands open.
The card draws it and its message's row is drawn again on it (`Seen::offers`), so a press on the chevron shows.

A read of `link_actions` that failed is not an answer of nothing: the card stays folded and the program is
asked again once it changes.

A card that opens by itself changes no row's key, so the list keeps what a scrolled reader has at the top, and a
reader at the end stays there. A card inside a quoted message never opens by itself, and where the
conversation is itself shown in a card none does (`Conversation::is_in_a_card`): it would take the room of
what the outer card is part of, and could offer the same answer a second time.

What the reader opens in place, a card, Details or a run of program posts, is judged by where they pressed it
(`in_place.rs`), in a list that rests at its end. In the upper half of its pane it opens down from the press: the
list lets go of its end, or what was pressed would leave by the top. In the lower half it might open out of sight
under the composer, so the list keeps its end and what stands over it makes room. A thread's box judges by its own
halves. A host whose list cannot let go of its end keeps it in both.

Show more under a long message or a file's first lines is no such press: the text comes in over the button, and the
reader goes on from the line they read last. So the list lets go of its end wherever it was pressed, that line stays
where it was, and the rest comes in under it. An app would take the text up to show the rest to its foot for a button
that says `aria_expanded`, so this one says none, but where what frames the conversation scrolls it too (a page, a
link's card): what the app does there reaches the scroller around the frame by it.

The box a message is edited in opens the same way. In a list away from its end it stands at its whole height at
once, since the list holds the row at its top and a box that grew there would push what the reader sees a step at a
time; at the end it unfolds. The empty place there stands at zero height (`src/ui/timeline.rs`, `edited`),
so the box can open from it but gives the list its space back in the very frame it closes. Otherwise the
first edit's mark or an extra line of words pushes the list up before the box lets it down.

## Reporting and blocking

Someone else's message carries Report and, while its author is an account the reader has not
blocked, Block, in its actions on a pointer and on a phone (`trust-view`'s dialogs). A deleted
message and the reader's own carry neither. In the growing menu the rule above these actions
appears with the first of them, so it never stands outside the menu. Another screen that offers to
report an account links to
`messaging_trait::link::report_account(account)`: the route `report-account/<n>` opens the same dialog for the
account, and closing it opens the account again.

Reports (`src/reports.rs`, `ui/reports.rs`) is what whoever runs the network was told: the route
`messaging_trait::link::REPORTS` opens the list and `report/<n>` one of them. It takes the
place of the open room, and a room's route puts it away. The list is conversations' `Reports`,
which refuses everyone else, and says so. A report shows the message as it stood when it was
reported, opens it where it is, deletes it, suspends or resumes its author, and is settled for
every operator at once. The report the reader picked stays picked as newer ones arrive.

## What the reader saved

`src/saved_page.rs` lists every message the reader saved, wherever it was said, the newest saved first, at the
route `messaging_trait::link::SAVED`. It takes the place of the open room as Reports does. A row opens
its message where it stands; one taken out shows Undo in its place for as long as the page stands open.
Whoever wants that list on a screen of its own frames the route, as chat's Inbox does, and says by
`Given::titled` that it writes the title above it itself.

## Writing

A post goes to `conversations_contract::Op::Post` at the open address, a reply at its root's thread
(`place::in_thread`). The composer's hint is "Add a comment" where the place has no threads. Elsewhere it is
"Message" and whom the embedder names in `writes_to`, as chat does for a direct room, or else the title. It says
nothing while that name or the title is read, and "Message" alone where the place has no title. Once its own
post, edit or delete lands, the view asks `Refused` for that message and says in the room's notice
what conversations could not have done: no one was told, or a file is still there.

**A file is its writer's alone until the message is sent.** A blob on the network can be read by whoever knows
its id, and everyone reads files, so a file that lay open while its message was still written would be out before
anybody said so. So a draft's file goes up locked in every place, as a sealed message's does: cut and sealed under
a key drawn for it (`lock_up`), kept for the account by conversations' `KeepFile` under the id its draft had
then, and let go of by `DropFile` when it is taken out. The key is in the draft alone, and what the rows tell is
that an account keeps some locked bytes, and how many. The file carries the name it is kept under from there on
(`KeptFile`), since a draft joined with another device's goes under another id.

As the message leaves, each file sets out for where the message names it (`files_set_out`):

- *In a sealed place* the locked copy is the file. Its name there and its key go to the embedder with the post
  (`PostAsk`), and files never holds it.
- *In an open place* the bytes are put as they are and committed to files, and the post waits for that: a chat
  room's under its room folder (`chat_contract::room_of`), any other place's under its `at/` path, each naming the
  message it was put for in its meta, and conversations as the program that may take it out again. They come from
  the device, which keeps the file until then (`Source::Device`). Where it has none, as after a restart or on
  another of the writer's devices, they are read back out of the locked copy (`BlobUnseal`, `Source::Copy`) and cut
  anew, since a locked piece holds sixteen bytes less than one of files does. The copy is let go of once the file is
  committed. One that is not all up yet stops there, as nobody needs it any more.

So one `Attaching` has two trips: `upload` with `sealing` is the locked copy's, and `open` the one into the open,
which nothing but the message leaving begins. Two files of one name in a draft are told apart as the message
leaves (`name_apart`), since they lie in one folder. An app whose host opens no locked file (`host_seals_files`)
locks none: there a file rests on the device (`Upload::Here`) and goes up as the message leaves, so one that was
not sent does not outlast the app. A file whose copy came from another device fails there with why
(`APP_OPENS_NO_COPY`), as do all that a refusal stops, and one no node took goes again at the next block
(`retry_seals`).

conversations takes a message's own files out of files when the message is deleted or an edit drops one (its
README, Attachments). The view removes only what it put into the open for a message that then did not go, at the
snapshot it was put at, and what a draft of an earlier version of this view had there.

**A file a message has goes on another as that one's own.** Attach again in a message's menu takes the
picture pressed, or every file of the message, and the attach button offers the files the conversation
already has, the same bytes once, beside a way to this device's files (`ui/picking.rs`). Both hand
`take_in` the file and the chunks its bytes are in, the way every file enters a draft, so no byte is
read or put: as the message leaves, the chunks are committed to files as a new file of its own, and
files and the network keep one copy of them. Deleting either message leaves the other's file. In the
draft it shows the file it is from (`Attaching::read_as`), and nothing on the network says that it is there. A file whose chunks are not
known, being gone or on its way from another network, is not offered, nor is one of a sealed folder,
whose chunks open only by the key in its own meta (`Files::kept`). A file of a sealed message is attached again in a
sealed place alone, with the key it has, and an open one in an open place: what lies readable already is not sealed by
sending it again, and a sealed one's key is never said in the open. In a sealed place the attach button
opens this device's files at once, since the network cannot list which files its messages have. A picture copied and pasted goes up again as any pasted file does; its bytes are cut into the
same chunks, so it too is kept once.

**Words win over a picture that came with them.** Cells copied from a sheet bring a picture of
themselves, and a paste writes them as a table (`crates/lib/screens/writing-view/src/cells.rs`), on lines of its own over the
caret's: a field sets the tab between two cells hardly apart, and a message lines up no columns by it.
One row, rows of unequal length and indented lines stay the words they are, as does all that goes into
code. Files are attached where the clipboard holds no words, or only where the files stand, as a
system's file window writes beside those it copies (`file_reads::picked::only_names`, which a page's
paste asks too).

**Files dragged in are taken by the whole pane.** Let go anywhere over a room they go to its new
message, and over a thread, open below its message or alone, to the reply written there
(`ui/dropped.rs`). What lights a pane while they are over it is a layer over all it holds (`lit`),
since a message paints its own ground. A part of a pane that keeps the pointer, as a message's
strip and the message box do, hides the pane from what is dragged over it. So it
is drawn through `keeps_the_pointer`, which hands the files to its pane, and
`src/tests/dropped.rs` drops one on every such part. A place the reader may not write in takes none,
and neither does a phone's pane while an edit stands where the new message was.

A field's text stands at most three tenths of the viewport height the host tells the view
(`threads_open::Share`), and under a thread open below its message no more than an even part of the
thread's box. `composer::chips` puts the files across the box above the text and its controls.
The first picture leaves as much room on the left as its remove button needs above it. The file
count names the group for screen readers instead of taking a line above it. It includes uploads
in progress and failures; the separate notice of a finished upload counts only files ready to
send. Cards wrap in order and scroll vertically
under a wheel or finger within the height of a picture, its close and a gap. Names wrap above the
size, progress or reason for failure. The text scrolls in its own column within its share, so the
messages above stay in sight however many files a draft holds: in a room, a thread below its message
or alone, a frame, an edit and on a phone. The field and the files each
keep their own height and are never squeezed (`composer::text_column` and `composer::chips`), so the text never runs
under a staged file. What was refused of a draft stands over its field in the composer's own column
(`composer::under_what_was_refused`), on a phone too: the messages make way for it, and none lies
under it.

A room's composer stands under its list, in a place of its own (`ui/room.rs`), so whatever makes it
taller, a line more, a file or a voice staged, moves the messages in the same drawing. A wheel over it that neither the files nor the text can take
moves the list, which it names with `scrolls`, and a thread alone names its replies the same way. The rows run on
behind what stands clear over the field (`OVER_THE_FIELD`), and the list keeps as much free at its foot,
so its last row comes to rest over the field and not behind it.

**A voice is said into the draft it was started in.** The microphone stands beside the paperclip; on a
phone it takes the place of Send while there is nothing to send, and a press there answers for the
draft as it is by then: one made on the frame before the words came sends them. A press opens it. Until it listens the
button turns and is named as waiting for the microphone, and a press on it takes the wait back: that may
be the device, or the person who has not said yet whether it may be used, and nothing moves under that
question. Then the strip under
the text shows the level as it is heard, with a way to discard it and one to keep it. Kept, it is one
of the draft's files, drawn as the card it will be. A send while the microphone still listens keeps
the voice and waits for it, so words and voice go in one post; if nothing was recorded the words
stand in the draft as unsent, with Restore. One draft at a time holds the microphone. Leaving the conversation keeps what was
said in its draft, and closing the view throws an unkept recording away. The app keeps the recording
until it lies where its message names it, so an upload that broke goes again without saying it twice. No microphone is
offered in a sealed place that takes no files (`FilesHere`, or an app that seals none), or in an app that records none
(`Hosted::records_takes`).

**Code in the draft is drawn as it will be sent, and one line of it is not several.** What code is, the
conversations contract says once (`message/fence.rs`), for the parse of a message and for the marks of a
draft alike (`parse_message`, `markup`): ticks closed on their own line are one line of code, and leave
what is under them words; ticks alone, or with a language's name, open a block of lines, which as many
ticks alone on a line close. Ticks with nothing after them are still words. In the field a block is one
box where the host draws one (`Mark::CodeBlock`, `Hosted::draws_code_blocks`), its ticks hidden but on the
line the caret stands on, and its first line reads as its language. `crates/lib/screens/writing-view/src/code.rs` says what a key
does at its edges:

- Enter on the ticks opens the block and closes it under the caret, so no words below are taken in; in
  the block it goes to the next line, with that line's indent, and on the last of two blank lines leaves
  it; the command key's Enter sends from inside. After one line of code Enter sends.
- A phone's Return, Shift+Enter, and the writer's own closing ticks change the text first; what breaks a
  block's edge is then finished as Enter would have made it. Only what the host says his own hand did is
  (`TextChange.by`): an undo stands as it reads. A host that does not say it has his closing ticks
  finished and nothing else.
- Backspace at the start of the code takes both lines of ticks away and leaves the code as words; whatever
  else is deleted across an edge of the block, its ticks stay on lines of their own. The caret a key or a
  press put on the closing line goes on from it, and words written there go under it.
- The lines under an edit stay what they were, words or code. Ticks put into a block lengthen its own, and
  end it only at the end of its last line; a block whose opening ticks are broken loses the closing ones
  too; code left open over words, or over another block, is closed where the edit ended. Ticks typed over
  words alone stay open, for the writer to close under them.
- A block pasted beside words stands on lines of its own.
- No name is offered in code, a mention there is what it reads as, and a phone's keyboard corrects nothing.

**A mention in the draft is a pill** with the face of whom it names (`ui/pill.rs`), where the app
draws a field's tokens (`Hosted::draws_field_tokens`); elsewhere it stays the text it is. The one just
picked turns into it from the name as it was typed, and one read back with its draft stands.
What was posted wears the same pill (`Posted`) over each mention, wherever a message's words are drawn,
its tables, headings and quotes among them, where the app draws a text's ranges
(`Hosted::draws_text_ranges`). It stands over the words and takes no place from them: the line keeps
its height, a press opens whom it names and what is copied is `@name`, as where the app draws none and
the mention is text. So the pill is no taller than a line of the body, and its ground is a wash, which
shows on a lit row too. Find marks the pill itself where it finds the name, as it marks words.
`@everyone` and its like name nobody and stay text in both.

A press of Send taps (`Haptic::Tap`), or, where a post waits for its voice, its leaving does. A post or
an edit that did not go says so to the hand as it says Not sent (`Haptic::Failed`), once, and a file
that did not go up does while its message has not left; a post that had already failed when the view
opened says nothing.

## Holding a message

On a phone a finger held on a message opens what can be done with it (`src/ui/phone/lifted.rs`). The
message is not drawn again and does not move: its list goes on drawing it, on no ground of its own, and a
veil in the room's own colour lies over all the rest, so its words stay sharp where they were. Its
reactions and what is done with it float apart from it, in strips on a raised ground, with the rest under
More.

They are placed by where the host last laid the message, its list, the room and all the veil covers
(`stand`), and stay in the room, short of the field. A conversation that stands as a box in a page, such as
a comment box under a block, is only as tall as what it holds: what floats there takes all the veil covers,
and so it does in a room dragged lower than the folded panel.
Where the room under the message holds what is done with it and some of More,
the reactions stand over the message and the rest under it. Otherwise all of it is one panel, over the
message or under it, whichever has room for the folded panel and some of More. Beside a message that
leaves neither, the panel stands at the end of the room where it hides less of the message, the foot for
one that fills the room. It takes at most three quarters of the room or what the folded panel needs, and
the message stays sharp up to the panel.
The folded panel is cut, and scrolls, only where all the veil covers is lower than it is. More unfolds in
place and never turns what floats to another side.

The host tells the rows a list shows before the list itself, so a message still unheard when the list is
told is out of sight, as one a new message pushed up may be, and the list is asked to bring it back
(`brings_the_lifted_into_sight`). From then on nothing moves it: while a message is lifted every list keeps
the rows it was laid with (`keeps_the_rows_it_laid`), and what lands meanwhile is laid once the message is
put away. Such a list stays laid with the ends it is read on from too (`Ends`), so a page that lands asks
for no other, and an embedder is asked for none of its rows. A message the room lets go of altogether is
put away with it.

A press on the room or on the message puts it away, and so do Back and a drag as long as a control is
wide, any way, begun anywhere but on the rows under More. The veil hears the drag, so a swipe begun there
is the view's and leaves the room open.

Where the panel has no room to show any of More, as in letters so large that the pane is narrow or over a
keyboard on a low screen, all of it is one scroller: its reactions and what is done with the message go on
to further rows, a drag over the panel scrolls it, and a press or a drag on the message or the room and
Back still put it away.

## Choosing some of a message's words

Select, among what can be done with a message held on a phone, puts its words in a sheet of their own
(`src/ui/phone/select.rs`): a field that is only read, where the phone's own handles choose. It opens
with all of them chosen, so the handles are there to be dragged, and Copy and Quote below take what is
chosen then. The field wears no ring of focus (`caret_only`): the words stand on the sheet, and the
chosen ones show where the choosing is. They are the words Copy takes of the whole message
(`text_of`), and they stay as they opened while the message is edited, since a change would lose what
is being chosen. A message deleted meanwhile takes the sheet with it. The field grows to half the
window and then scrolls inside itself, where a handle dragged to its edge brings the next words.

It is offered on a message that says something, in an app that selects in such a field
(`Hosted::selects_where_only_read`), and stands in the row of what is done with the message while it fits
on one line there, else first under More. A pointer chooses the words where they stand.

## Quoting some of a message's words

A quote is a reference to its message, and the words chosen out of it stand under it in quote lines of
their own (`Quoting`, `src/quoting.rs`). Its card shows those lines alone, under the name of who wrote the
message, as far as the message holds them one after another as it reads now (`held_of`). Anybody can write such lines, so one
that the message does not hold is the writer's own and is drawn below the card, and where it holds none the
card shows all of it: nobody is shown to say what they did not. The lines end at another reference. Where an
edit since took the words out, the card shows the message as it reads now and the words stand below it. A quote of
all the words is a quote of the message.

In a draft kept here or shared with another device the choice is one (`Quoting`), merged, sent or
removed as one. The link stays in `quote`; only a part adds `quoted_words` beside it. A view that knows
only whole messages can still open the draft and goes on with a whole-message quote.

## Pulling a message aside

On a phone a finger pulls a message to the left to answer it (`src/swipe.rs`). The row goes with the
finger as far as a control is wide, where it catches (`Haptic::Catch`) and its mark takes the accent;
let go there, its thread opens with the keyboard in the reply, and let go short of it the host slides
the row back. It is Reply in thread and is offered where that is
(`Conversation::offers_thread`): to a reader who may write, or over replies there are to read. The host gives the row the drag
only when it goes left and no scroller inside, a code block or a line of pictures, has room that way
(`pans`), so a scroll up or down never reaches the view; an app older than that is offered no pull.

## Gates

**Nothing leaves before the seal is known.** Whether a place is sealed is one of three states
(`src/seals.rs`, `Seal`): unknown, open or sealed, and a place its program keeps to sealed posts counts as sealed
before its first group (`SealedOnly`), as one does that its embedder says the next post seals (`NEXT_POST`), so
its first message's file goes up locked too. What stood there before is still read as open (`seal_held`). A post, an edit, a put of a picked file and a
read that sends part of a message (a quote, a link, a card) go out only where the place is known
open; unknown is never read as open. The composer stays while it is unknown, and a send waits with
the row it drew. Where no node's answer came (`host::unheard`), a post whose files are up waits on and the
place is read again at each block the node tells (`retry_seals`), so what is written in a place opened
while the network is away goes out by itself, also where the place was left before anything answered: the
read that follows the open place (`Followed`) ends with its room, and is then no longer out. If a node
refuses the read, what waited says the seal could not be checked and offers Send again, which reads it
once more; a refused read never takes back an answer in hand. A file that no node took goes again at the same
blocks. A place
known sealed still counts as sealed when the reader comes back to it, until it is read again; one
known open is unknown again once it is left. A file picked before the answer joins the draft once the place
is known, since a sealed one may take none, and only then goes up, locked as any is. Where a place turns out sealed after a file of a message lay in the open,
as one that was going out or that an earlier version of this view put there, that file is given back to be attached again (`SEAL_CHANGED`),
since a put blob is already readable, and a message goes only with files of its own kind.
A message sent as one that goes sealed (`Waiting::only_sealed`, kept with its draft) goes sealed or not at all, however long it waits: where the
place takes only open ones by then, as with an agent that answers nothing sealed any more, or the embedder hands it back
(`Posted::Yours`), it says so (`NOT_SEALED_NOW`) and stays, and only its writer's Send again sends it open. Until then its words lie sealed on this
device too, in their record and out of the view's snapshot, though the place stands open.

**An unsent draft outlives its pane and the app.** A snapshot lasts no longer than the app runs, so
every draft with something unsent (`compose::says_nothing` says which) also has a record in the
device's store, under its place and an id of its own (`src/kept_drafts.rs`), or that of the
account's row its words were taken in from, so panes that take in one row keep one record. The
record is written as its words change and goes once nothing in it is unsent. If a post has its id
before its draft has a record, the post can name the record too.

Send moves the words into the post at the press. Between the press and the host clearing the field,
`DraftField` gives the record and the snapshot just what was typed since, with its mentions.
The host updates its field before the view hears the edit. Each edit carries the sent spans forward
and gives the draft the words outside those spans in that same edit, so even a snapshot taken in
between never reads the new field with the old spans. Once the clear lands the field itself holds
the unsent words again. Before handing a new post to its embedder or submitting
it itself, the view waits for the store's answer to the write with that attempt and its message id.
If the app stops after the write succeeds, what comes back is the outgoing post. If the store refuses,
the view logs the refusal and sends anyway. A full disk can leave an older draft on the device, but
it does not stop a message.

When a place opens,
each of its records whose composer holds nothing is taken up. Where the composer is in use, what it
holds goes on in the record if that is posts alone, beside them; any other stays for the next time, so
two panes that write in one place lose neither's words. A draft that several panes
show is one record: what one of them changes, sends or clears, the others show too
(`store.changes`), one whose composer holds nothing takes up what another begins, except a pane that
is sending it, was typed in since, or holds the only copy of a recording: a voice being said is in
no record, nor is the sound of one whose upload broke (`Draft::is_busy`). A post taken up from a
record goes on as one a former view left: one that had not left the device goes out by itself
(`goes_on`), under the message id it has, so the place takes it once, but not before the view is told
who embeds it, since that says who sends it (`framed_by`); any other is looked for in the
place, dropped where the place has it, and otherwise offered again under that id. Only a post whose view is gone is taken up so. A view goes on
sending when its pane closed, so the place may be open again before the post went: while a view sends
or uploads for a record it stands in its place's line (`store.turn`), asked for before the record says
so. Whoever reads or hears such a record leaves the whole of it to that view, what was typed in its
box since with it: shows its posts as they go, offers nothing for them, and asks for the same turn.
That comes once every view that stood before it is done or gone, and then the record says how the
post ended, or, still sending, that its view was cut off. Except while a post waits for that write,
an open record counts as written once its write
is asked for, as the app makes a write it was asked for even where the pane is gone, and until the
store refuses it; so newer words replace a write still out, and typing redraws nothing. A sealed
record counts only once the store has it, since its words are sealed before the write is asked for,
and newer ones wait for that. A refused read is asked again when the place next opens, and a refused
write then or with the next words.

A draft is its writer's. The app starts the view anew as another key is seated, over that account's
own store. Where the same key comes to another account while the view runs, the view drops the
drafts it shows, and whatever it still was reading or writing of them, and reads that account's
(`seat_writer`): the first one's words lie in its own store and are there when it is back.

**A draft of a place not known open is in no snapshot, and its record lies sealed.** The app keeps a
leaving pane's snapshot on the device as it is, so only a draft written where the place was known
open goes in it, and only such a draft's record lies as it is (`drafts/`). The others' are sealed
(`sealed-drafts/`, files-sealed `keep_sealed`), and a draft whose place turns out sealed has its
record taken away and kept sealed instead. The draft remembers if its words or files were in the
box when the next post was to be sealed. Losing that seal before Send does not make them public:
they still stay out of the snapshot and the post takes that requirement with it. Clearing the box
leaves a new draft to go by the place as it then stands.

**An unsent draft goes on on every device of its writer** (`src/account_drafts.rs`). Conversations
keeps a row a composer for the account (`KeepDrafts`, `KeptDrafts`), named and sealed by the key this
view's settings folder is shared by (files-sealed, `Shared::row_keys`), so what is told says to nobody
else where or what one is writing, in a sealed place as in an open one. While a composer is drawn its
row is followed.

- *What goes up* is what another device can go on with (`said::Words`): the words with the names in
  them, the quote, the files whose locked copy is kept (each with its name and key), and whether
  the draft must go sealed. Where two drafts meet, the result must go sealed if either had to.
  An edit of a posted message, a post on its way or refused,
  a file still going up and a voice being said stay on the device that holds them.
- *When.* As the words stand unmoved from one block to the next, so a person who walks away from a
  screen left open has them on the phone; as the pane leaves the screen, or the place gives way to
  another, at once, so one who types and puts the phone away does too; and as nothing is left, so a
  draft that was sent or cleared is offered nowhere. Never a letter at a time, and never on a clock.
  A draft whose words a pane only heard from its record is the other pane's, the one they were typed
  in: a pane out of view tells none of them and takes nothing in under them, and one in view tells
  them only once they rest. They are its own as soon as they move in it.
- *What comes down* stands where nothing moved here since the words both grew from. Where words moved
  on both, the two are merged over those (`src/account_drafts/merged.rs`), once the ones here rest, so
  nobody's typing is interrupted: a change of either, cut by words, is there once and in its place.
  Where both wrote in one spot, one that holds the other stands, and otherwise both do, a blank line
  between, the account's first. A file or a quote either put in or took away goes the same way. Where
  one holds nothing any more, the other stands whole. A message id only one side still names is let
  go, since a post may have gone out under it.
- *What says which words both grew from* is kept in the device's store as the row's own sealed bytes
  (`account-drafts/`): the row last taken in and the one last told. A row numbers the writes of each
  device it grew from, each number growing by a digest of the words it said, so a device knows a row
  that grew from what it told, and two panes that wrote over one row never take the other's write for
  their own. A row that says what has stood in this composer since the row last taken in, as another
  pane of the device may tell it late, is this composer's own past, and the words here stand; what
  stood before that row counts no more, whichever pane took it in. What is known is kept after the
  words' own record, so a device that stops between the two never takes its older words for newer
  ones; a pane whose words were put there by another reads it again, since that one may have taken a
  row in or told one.
- *Who goes first.* A write names the row it replaces and is refused where another stands, and the
  refused one waits for that row and takes it in first. A write whose end is not known, as the app
  stopped, the link broke, or it never came to stand by the last block that may carry it, is told
  again as it was before anything newer is: the words the account may have by then are never
  forgotten for newer ones.

Beside a conversations that keeps no drafts, or while the device holds no key, a draft stays on its
device as before.

The composer is drawn only where the reader may write (`Access`). A sealed conversation, one
conversations holds a sealed group for (`Group`) or seals to its peers (`Sealing`), shows "This
conversation is sealed, and this view writes no sealed message."; a closed one "This conversation
takes no new messages. It keeps its history.", with what stands written in the box under it and Copy
beside it, since nothing more is sent from there. So does a thread from before a conversation sealed
what is written to an agent (`Gate::NoThreads`), whose replies stay to be read. Where this device's key is what stands in the way,
the line opens Account (`Gate::way`); a reader with no account is told in words alone,
since the host brings Account up only for one who has an account. Where no key opens at all nothing
stands in the composer's place (`Gate::is_silent`) and a message offers no reaction, where a closed
conversation draws the buttons dim (`Conversation::only_reads`): whoever is there only reads. A room
chat could seal but has not, a plain DM or members-only room, takes posts as any other. A hold on the
place is broken by whoever may write it.

Reply in thread is offered only where the place's program takes thread replies: the view reads
conversations' `Switches` for that program, and one that turned `Threads` off (quickchat) offers
none. Until the switches are read no reply is offered; a refused read keeps the default, threads on.
Where threads are offered, a message's action strip carries Open thread for whoever may write, and
for anyone else where there are replies to read: under it, or beside it where the message is itself
a reply posted to the channel too (`Conversation::offers_thread`). The list keeps a drawn strip only while the program's answer about
threads still applies. New code takes the room over with its rows, not with its gates: it
reads access, switches and sealing again without waiting for another route or change. A place left
keeps what it was told of these for when the reader comes back, and lets go of what it was still
asking (`Room::received`), so that no answer is said of a place but the one it was asked about.

A thread is kept by its root (`Room::threads`), while a reply also posted to the channel stands in
the timeline under its own number. So nothing opens a thread by a bare number: each control takes
an `InThread` (`state.rs`), the root and the reply it was pressed on, made from the message drawn.
Replied in a thread, Open thread and Reply in thread open the whole thread on that reply, on a
pointer screen and a phone. Where the thread opens below its root, the timeline goes to the root
first, reading the rows around it when they are not held, as a link to a reply does. Pressed
again they land on the reply again; only the root's own count hides it. That button is one in both
layouts (`ThreadButton`, `ui/reply_mark.rs`): over the thread it opened it is the label of its
replies, and its name says what a press on it does.

The count is the root's total of posted replies still standing, even when only the last page is
open. A thread shown alone can already have more posted replies than its copy of the root knows
about. Its fold takes the larger of the root's total and the live replies it has read, including a
message read by id before its page arrives. Words still being written or sent have no message
number yet and do not count. The separator belongs to the root of the open thread, not to the
count: it says Thread until the first reply is posted, so the number takes its place without
pushing the reply down.

A thread open below its message is comments on it, and is drawn as such (`ui/below.rs`). Under the
root, in the place of the button that opened it, a label in line with the replies' faces says how many
they are, and a press on it hides them. It stands in the root's own row, so the arrows reach it there
and it stays over the replies however far they are scrolled. A line runs from under the root's face, or
down the root's row where it has none of its own, beside all the thread holds, which is set in so that
a reply's face is where the root's words begin. Nothing leads from the line to a reply, and what lies
across the thread, as the edge a reader drags, begins at the replies' faces: from the line it would
read as a branch. Each reply says all it says in one bubble as wide as its words, with the code, the
pictures and a link's card that stand among them, since two bubbles would read as two replies; what is
told of it (the steps that led to it, that it was edited, the cards that follow its words) stands bare
around that. Where words take the whole width a ground is the reader's own, so no reply has a bubble
there. A reply's head is a step smaller than the room's (`columns::Head`): its face everywhere, and
its name too but on a phone at the whole width, where the names are one size and a reply's head is one
line, not two. It leaves who manages an agent to the messages of the room. Its words are as large as
any: most of what is long here is said in threads. A day is said among replies only where it is
another than the one above, the root's over the first, and with no rule across, which would read as
the room's own. All of this is asked of `Conversation::hangs`: a thread shown alone, as beside its
room, and replies in the flow of a place without threads are drawn as the room's own messages.
On a phone as at a desk, a thread shown alone has the room's ruled date above its root and above
only the first reply of each new day in the reader's time zone (`listing::day_opened`).

The message after one whose replies are open, below it or in the flow, says whose it is and when even
where it goes on from there, since what others say stands between the two (`Around`, `message.rs`).

The replies scroll in a box that opens at their end once they are read. It opens at most six tenths of
the pane tall, the replies and all that stands under them together (`threads_open::box_tallest`), and
the replies give way as that grows (`ListFit::Boxed`). `threads_open` alone divides the box: what
scrolls inside itself, the text of an edit, the text of a reply and the work unfolded over it, takes no
more than an even part each, the replies having one too (`Share::OfTheBox`), and what stands around
their words, the buttons among it, keeps its height. The field a reply is edited in stands under the
replies in the box and not in their list, so they give way to it too. In a pane too short for all of
it, as a phone's with its keyboard up, the box itself scrolls, so nothing in it is ever out of reach.

The pane is the view's own, with the room's composer in it and without what an embedder draws around
it, so the share leaves some of the room in sight whatever the reader opens. It is a style fitted to
the pane: while a pane or a window is dragged the host moves that one length and the view draws
nothing. Once the reader drags the thread's edge the replies stand as tall as they dragged them,
whatever stands under them, never under a reply's height (`ThreadsOpening`). Only a drag writes it. The
host draws a list with no height until it knows its width, each time the thread is drawn anew, so a
height told by what was drawn would hide the replies; how tall the replies and what is under them were
drawn says only where a drag begins.

A wheel or a trackpad that goes up over the replies brings the root into sight first and goes on in the
replies, in one swipe: `below::wrap` is the box around both and says that it leads the replies
(`.leads`, wire level 113). What is in sight and how far there is to go is the host's to know. Going
down, the replies move first, as before.

The line is drawn in two parts: the one in the root's row goes with a row a finger pulls aside, the
other stands beside the replies. A folded burst folds the thread open under its first message with it.

The columns a message's face and words stand in are `ui/columns.rs`; a thread below, a supplied row and a
folded run keep to them.

## One read for every device

What a person read on one of their devices is read on all of them, one that was closed included,
as it opens. `src/account_reads.rs` is this view's notifier, which the app runs on every device
with no pane open, a phone too:

- **What.** How far they read each conversation, the notices about each item, each notice they
  opened, and everything at once (`view::methods::ReadMark`). Each number only grows, so two devices
  join by the furthest of each and, of the messages passed, by what either looked at
  (`ReadPlace::unseen`), and neither undoes the other. The app's notification centre keeps this
  device's copy and says which marks the record does not hold yet (`host.reads_owed`).
- **Where.** The notifications role keeps the record, a row a name (`Read`, `Reads`), and knows of
  none what it says: each row's name and bytes are sealed by the newest key of this program's
  personal folder (files-sealed's `custody` and `Keys::seal_rows`), which every device of the account
  gets from another as a view of this program opens. The bytes are the mark in the view wire's codec,
  so a device reads past a field that a later build added. A thing read again after that key was
  replaced takes a row of its own, and every device joins it with the older one. An account with no folder
  yet, or a device whose key has not come, keeps what it read until it has one.
- **How.** One step at a time. It takes in what the record holds past the last row this device took
  (`host.reads_taken`), and only then tells what this device read further (`host.reads_told`), so a
  device that was away never tells over a read it has not heard. Another device's row that lands in
  between refuses the op as `stale`; its push is what makes it go on. A refusal is tried again when
  something is heard that the refused step did not know, never on a clock.
- **Who carries.** The app names no program: it hands what is owed to whichever notifier follows
  it, one at a time on a network, a later one taking the place. This one rests when its place is
  taken, and asks for it again when the session moves.
- **Who signs.** The notifier signs no mark. The host writes and signs the one op itself, only for
  marks it owes.
- **A device that left** holds the folder's key until a view replaces it, so nothing is sealed in
  between. A row under the newer key waits until this device has that key.
- **A folder started again** opens nothing sealed before it. Where files answers the folder as this
  device has it, a row under a key it does not know is one of those and is passed over; what the
  record said in it is gone with the key.

## Tests

`src/account_reads/tests.rs` runs two devices of one account over the real attribution and files
programs. `src/tests/` drive the view against a fake host answering the conversations program: opening by
link, the frame protocol, the gates and where a post lands. `seeded.rs` and
`upload.rs` there run it over the rig's fake node with the real chat, conversations, files and
ownership programs: a seeded room read off the chain, a composer post landing, and a posted
picture every app draws from the one files address.

For a proposal attachment, Approve sends the op once and answers in the thread with how it ended,
an op in doubt once a block says or none can. It is offered again only when it never ran, with why,
or as it stood where the reader declined it on the app's card.
For a role proposal it sends one vote and answers with its frame.
The answer distinguishes votes still needed, a change applied, a refused change with its reason,
and an unconfirmed result. Posting that answer again never submits the vote again.
