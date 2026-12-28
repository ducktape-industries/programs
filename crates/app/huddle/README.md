# Huddle program

Private invitations and public rooms use the same Call lifecycle and
per-account live seat. Start keeps its invitation semantics; StartPublic
alone adds public/<id> metadata. No legacy call becomes public. The stored
Call fields/encoding are unchanged, and new Op/Query/Reply variants append.

Public Join needs no invitation or admission. It writes the joining
account's camera/microphone/screen/pointer grant and subscription, never a wildcard seat.
It does not manufacture a ring. Leave revokes that person's seat before
last-person closure; End also revokes non-invited joined people. The last
Leave or End removes public metadata. Public rooms remain available while not ended and at least one account is
joined. Discovery adds no timer.

PublicRooms uses SDK PageRequest/PageResponse over public metadata keys,
then filters eligible calls. The explicit default scans20 candidates
because this pinned SDK otherwise defaults to an unbounded page. Caller
limits are preserved. Empty filtered pages can have a next cursor; clients
must not treat them as the end. Rows contain id, optional title, creator and
joined count, not full rosters. PublicRoom is the bounded by-id read. huddle-view reads
neither list while a Leave of its own is on its way: read before it lands, each still counts the person in
the call they left.

Tests cover unchanged private admission, public direct joining without
rings/wildcard seats, End/Leave/rejoin cleanup, and cursor traversal past
empty pages to all later eligible rooms. These source tests do not establish
native device release, network-bandwidth adaptation or deployed UI behavior.

## Calls held at a place

StartIn starts a call held at a chat channel, or at a thread under one of
its messages; any account may send it that the channel lets post (open, its
owner, or seated in a members-only room, as chat's `ChannelRow::admits`
says), and the channel must not be archived. huddle asks chat's `Channel`
and `Seated` queries, so the place is chat's to say. One call is live at a
place at a time: StartIn there is refused while it is, and takes the place
once it has ended. Join takes, besides those asked and public joiners,
anyone the call's place lets post.

Who may post there is the room's to say, so huddle does not keep the answer
it had at Join. From the first call held in a room to the end of the last it
subscribes at the subscriptions role to the room's conversation
(`heard.rs`), where conversations announces (kind `access`) when
the room lets an account go, is archived or changes who may post; the role
hands that to huddle as Announced, which nobody else may send. Everyone
the change may concern who is in a call held there, its caller too, is then
judged again, and who may no longer post is out: their live row is revoked,
and the last one out ends the call. One who was asked in stays, since a
person in the call asked them, not the room. On a network that seats no
program at the role nobody is taken out this way, and a call that was held
before huddle subscribed hears nothing until the room's next call.

InPlace, InChannels and HeldAt read what is live where; LinkPreviews labels
`call/<id>` links for chat, and LinkProgress answers how each stands, in the
store crate's `progress` contract: a public room's title or Huddle, who
called, the names of who is in it, since when it runs and one stage, On the
call, whose icon and colour are a call's own, over the moment it ends, and, where
one call alone is asked, its look on a card (`queries::look`). As someone joins or leaves and as it ends, huddle announces kind
`progress` at the call's address, by nobody and settling nothing, so whoever
shows a call hears it move and a task that links it gains no step. Each seat also publishes `voice/{account}`, the
voice its holder called in, and `words/{account}`, that voice's transcript,
which everyone seated reads, and `point/{account}`, what its holder points at.

`contract/` holds what a call and its voice say to each other, so neither view
carries a copy: the program the room is lent to (`VOICE`, asked of programs for
the id it runs as), the place it is lent at (`Lent`, one writer and one reader
of the route), the tracks, and the transcript (`words`). It holds what people
point at too (`pointing`). Each only grows: a
field goes last on a `Fragment` or a `Pointed`, a part last on the route, and a reader built
earlier passes over it; a new kind of message gets a track of its own.

## Pointing on a shared screen

While someone shares a screen the others point at it: a pointer with a name
follows each of them over the picture, and a line drawn with it circles what
is meant and then fades. It is on `point/{account}` alone and never on the
chain, since nobody needs it a moment later. `pointing::Pointed` names the
screen by who shares it, because two may share at once, and a spot as a share
of the picture, because every window draws the picture at its own size. The
track is in stream mode: the end of a line and a pointer gone off the picture
come last and must not be lost, or a mark would stand on everyone's screen.
A group is read by itself, so a line, the first position after one and the
pointer gone each begin one. So does what stands, said whole again after a cut
or as someone listens anew, and every fiftieth position, or whoever came in
later would be sent a long walk of the pointer before they saw where it is. It goes out behind the voices and ahead of the
pictures, so a slow line still shows where. It shows over the picture in the
call and nowhere on the sharer's own desktop, which their system draws. Where
the app does not say how large the picture is (`MediaState::picture`, wire
level 102) no one can point from it or see a mark.

A person whose row was written before `point/` was in it hears `Waiting` at
their first pointing, and the view joins again, which writes the row anew.
When the way to the node is lost the list of who is there goes, and with it
what each one pointed at, until they point again.

## Looking closer at a shared screen

A shared screen is first drawn whole, which on a phone leaves its letters too
small to read. Two fingers spread, a wheel turned, two presses, or Plus with
the keys on the picture bring the part under them closer; two presses then, or
0, show it whole again. How close someone looks is their own window's and told
to no one: since a spot is a share of the picture, a line drawn closer stands
at the same place on every screen.

| What moves the picture about | Where |
|---|---|
| the two fingers that brought it closer | a phone, a trackpad where the system tells a pinch |
| one finger | a phone, only while closer, so that whole the swipe back stays the phone's |
| two fingers scrolling | a trackpad, where the system says a scroll began |
| the right or the middle button held | a mouse, whose left one draws |
| the arrow keys | the picture follows the pointer they move |

A scroll whose beginning no one told is a wheel's turn and zooms, which is every
scroll in a browser: it tells a trackpad's and a mouse's alike, and a pinch on
a trackpad as a scroll with Control held.

Closer, your thumbnail and the name of whose screen it is are not drawn: the
picture stops at its edges, so what they cover could not be moved clear of
them. Your camera and microphone are in the thumbnail and stay placed, with no
size, and go on being sent. What is wrong with the picture is said over it all
the same.

How close you look belongs to the screen shown (`closer::Watched`) and goes with
it, so a screen shared anew starts whole. While it is shared its letters stay
as large as you made them and where they were, though its picture comes in fewer
pixels on a slow connection and in more again later, and though your window is
resized or your phone turned: what is kept is how large the picture is drawn
and never how its pixels are scaled. One whose size the app does not say is
drawn whole.

## A device that did not start

A camera or a microphone that was refused, is missing, is in use or went away
is off, and its control draws it so, until a press of it, which starts that
device and asks nothing of the other. One that did not start on the check is
off as you join, so what a person said no to is not asked again by itself; in
the room its trouble can be let be, the device kept off. Answering a ring turns
on a microphone an earlier call left off, and asks for it again. In a call your
microphone's track is up all the same, muted: others know by it that you hear them.

A pick opens a device anew only where it is another camera or microphone than the one in use, and only
then is it heard of from the start. A speaker is no device a piece captures from: picking one ends the
live loop, which would howl on it, and leaves everything else as it was.

## Through which node

A person's app is connected to one node, which carries their voice to the
others and hears for them. Any node they signed in at before could claim the
same, so a call names the nodes that may (`live-nodes/<call>/<account>`):
with JoinFrom (and JoinThrough before it) the one their app is connected to, and each other one they
send it from while in the call. One asked in has no row in the call's room
until they join, so no node speaks or hears for them. An app that moves to
another node mid-call sends it from there, and neither speaks nor hears
across nodes until that op is in a block. Leave, Decline, End and TakeOut
take the row away, and so does a room that no longer lets the person post.

Join names no node: one who enters by it, or who was in the call before this
program named nodes, is carried by any node that shows their sign in, and by
no node older than that proof (core change 1108). The view sends JoinFrom
each time a person enters a call, one they were in already included. A view
replaced while a person is in a call puts them on its first screen, where
Return takes them back in. A node key the view cannot read is a join that did
not go through, and the screen says so. An op the node leaves in doubt is waited
out: the view goes on, or says why not, as the block that carried it says, and
what it says of a call goes with that call. Of two links opened one after the
other, the later is where the person goes, whichever is read first.

A linked network's guest is not covered: the word that carries them is their
own network's validator's, not a sign in. Where that validator's node is older
than the proof, a guest in a call that names nodes is heard at the node that
took them and at no other.

## What is asked, and how it runs out

Start, StartIn and Invite ask in everyone they name but whoever blocks the
sender (identity's Block): the call goes on without them. An account that is not there, and a program's
own account, are refused by name before anyone is rung, for nobody would ever hear that ring and the
sender would be told they rang (identity's `Faces`, one read for all of them). An agent is rung, and so
is a linked network's guest, who may be in a call as anyone is.

A ring (Start, StartIn, Invite), a knock (Knock) and a let in (Admit) each
stand as one row, ask/<call>/<account>, from the op that asks until
something ends it: a Join, a Decline, a Leave, an answer at the door, the
call's end, or its run-out. The op that asks books a RunOut with the
scheduler for the moment 45, 60 or 600 seconds on (`RING_MS`, `KNOCK_MS`,
`LET_IN_MS`; the same on a network of any block speed), and that run takes the row away if it is still the same ask, so every end of a
ring, a knock or a let in is a write its readers hear; none of them reads
the clock. CallsOf, DoorsOf, AtDoor and KnockOf read these rows, and so do
Ringing, Knocks, Doors and LetIn, which came before them: those four look
among an account's 32 newest calls or answer every knock kept, where the newer
ones go a page at a time or answer what stands now. RunOut is this program's
own scheduled run alone.

The call of an op that asks (Start, StartIn, Invite, Knock) ends once each one it asked joined,
declined, was let in or turned away, did not answer in time or can no longer, and says so of each. Of one who
joined it says too that the call goes on until everyone in it sends Leave: an agent told only that both had joined took
its call for over, and stayed in it.

## Who holds a place

A call has MAX_PEOPLE places. One is held by each account in `joined` and by
each whose ring or let in still stands, and by nobody else: a decline, a leave
and a ring that ran out each give the place back in the op that ends it. So
Start, Invite, Admit, Join and Knock count who is here or may still come, never
who was once asked (`invited` keeps them, so they may still join while there is
room).

## Who is in a call

Call.joined is who is in a call, and who is in it is who has a live row:
being asked in (Start, Invite, Admit) gives the right to Join and nothing to
hear before it. TakeOut is the caller's, as End is, since anyone joins a
public room or a room's call and could otherwise empty it: it takes one
person out, who joins again only once asked or let in again (`out/`). One who
leaves as they are taken out is out all the same, whichever lands first.

## Two who act at once

Everyone in a call may answer its door, and one person may hold a ring on two
devices, so the same thing is often asked twice. What is already so changes
nothing and is no refusal: a Leave, a Decline or an End once out of it or once
it is over, a second Admit of one let in, a second TurnAway. An Admit or a
TurnAway of one who is not at the door, never there or their knock taken back,
did nothing, so it is refused, naming who waits there. huddle-view shows no refusal of
that TurnAway: whoever pressed it wanted them gone, and they are. An answer that
differs from the first is refused in words a person reads, naming who gave the
first and what it was (`answered/<call>/<account>`, kept as long as the knock
is); one who invites somebody at the door has answered it. A Join of a call that
ended says so before anything else, and one the caller took out is told that.

A refusal that another op gets past names it: a Join nobody asked for says to
knock, an Admit of someone no longer at the door to invite them, and an End or
a TakeOut from anyone but the caller whom to ask to sign it
(`identity_contract::AsksAccount`).

Only ops write Call.joined: Start puts its
caller in, Join puts the sender in (sent again, it changes nothing), Leave
takes them out and the last Leave ends the call, and End ends it for
everyone. Leave answers who is still in the call, and that TakeOut takes
another out: a sender who meant somebody else reads there that they left it
themselves. Nothing reads the clock: a call is over once it has ended, and
CallsOf, Mine, LetIn, PublicRooms, PublicRoom, InPlace, InChannels,
LinkPreviews and LinkProgress count who joined. Leave is the person's, not a device's: it takes
them out on every device. A device that goes
without its person saying so, a window closed or an app quit or crashed, says
LeaveFrom, which is its own: `devices/<call>/<account>` holds the key of each
device that joined, and the last of them out is the person's leaving. A device
that never joined by its own key (an agent's, or one in the call before this
program kept them) is not known there.

One device may have the call in two windows, one after the other or for a moment both: a call's link pressed
in the chat over it, a window closed as another opens. Each window names itself, once, as it joins
(JoinFrom), and `windows/<call>/<account>` keeps, by device, the one that joined last. LeaveFrom takes a
window's joining back and nothing later: from any other window, and from a device not in the call, it
changes nothing, so a farewell that comes late or twice puts nobody out of a call they came back to. Of two
windows left open on one call the later one has it, as it has the device's microphone. LeaveHere names no
window and takes the device out whichever it is; views from before windows had names still send it, and
JoinThrough. One edge stays: a window that went before the next one's
JoinFrom is in a block is the last one out, and with nobody else in the call it ends there.

huddle-view leaves LeaveFrom with the
host (`op.farewell`) before the op that puts you in the call, for as long as you are in it, and code that replaces
the view's takes it over, so a call outlives huddle's Set. An app that died is
heard as it next starts; until then its person stays in, unless they hang up on
another device or the caller takes them out, and while such a call is held at a
place, the next StartIn there waits for that.

huddle-view counts and names everyone in `joined`, in the room as in the lists to browse, and draws a tile for
each from the moment you are in: whoever called you is there before a sound of theirs is. They stand in the
order they joined, heard or not, with whoever speaks before the rest, so nobody's place moves as the network
comes and goes. Whom it has no track of has their face there, and under it that they are not connected once
your own way to the node is up: their app is on its way in, or went without a word. The room and its window go
by the huddle's title, or by whose it is; one you started goes by Huddle. A ring is drawn once its caller's
name is read, so nobody answers without knowing whom.

## A lost way is no one's leaving

Only the node's word or a person's own act takes them out of a call. The
room's track list ending `not_granted` is your row gone: the view leaves the
room, reads the call and says whether it ended or goes on without you. A Join
the program refuses leaves the room too, with its reason, since there is none
you are in. Any other end of it,
and a track of yours that waits or ended, says that the way to the node broke:
the view keeps you in, muted or not as you were, says Reconnecting and sends no
Leave, and follows the list again once your microphone's track is heard of from
the node. An app asks for that track again by itself. Until the track was up
once, the line says Connecting, that the call can't be reached through your
node yet, or why your Join did not go out.

A track of someone else's that is up and does not reach you is said by their
name, and their face stands where the picture would. A voice the node opened to
you is through before it says a word: a muted person sends nothing.

## What the notifications role is told

Each ask is reported to the program seated at the `notifications` role, in
the interface `crates/app/attribution/contract` holds, as the object of kind
`ask` and id `<call>:<account>`: a ring to the account rung, for the reason
`ring` at strength ring; a let in to the account let in, for the reason `in`
at strength alert; a knock to every account joined in the call, for the
reason `knock` at strength alert, by the knocker, and reported again as
people join and leave. When the ask ends, the same object is reported with no
one, which withdraws the notice. huddle asks the role the object's revision
(`Relations`) and reports the next, once for an object in a frame. Asking is
refused if the role refuses its report, since an ask no one is told of is not
asked. A knock reported again as people join and leave, and an ask's end, are
already so: the op stands whatever the role answers, so nobody is kept in a
call by who is told of it. On a network that seats no program at the role
huddle reports nothing.

Each notice's words are here too (`told::words`, answered to the role as `Words { change }`): a ring
is `<caller> is calling`, with how many are asked in when more than two, and carries the call's link,
which answers it, and the link that leaves the call; a knock is `<knocker> is asking to join`; a let
in is `You were let into <caller>'s call`. huddle-view draws the same words from the same functions
and posts no notice: sidebar's notifier raises each on a desktop, and push wakes a phone for it.

Conversations' `Label` asks huddle `Label { kind, id }`: for an ask that stands, what is asked (a ring as
`Huddle with <n> people`, a knock as `Asking to join your Huddle`, a let in
as `You were let into the Huddle`) and the call's link path; null once the
ask ended. huddle registers that hook with conversations in its init and again
as its code is upgraded. `Discussable` always answers null: nothing of huddle's is a
place people post at.
