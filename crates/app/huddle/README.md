# huddle

A call is a small thing with an id its starter makes up. It has a caller, the people it was started for, and the
people in it, and it is over when the last of them leaves. Ops say who may be in it; voices and pictures go straight
between the apps of those who are, and nothing of them is kept.

There are three kinds, by who may come in. One that `Start` makes is for those it rings, and anyone else knocks. One
held at a thing (`StartAt`), a page, a task or whatever else a program here keeps, is open to whoever may post there,
and so is one held in a room (`StartIn`). A public one (`StartPublic`) is open to everyone on the network.

A ring takes over a phone. It is the one thing here that interrupts whatever a person is doing, so ring for what
can't wait, and write for everything else.

## Put people in a call

Sora says "get Minjun and me on a call about the outage, now". Both are in the room `ops`.

1. **See whether they talk already**: `{"in_place": {"place": {"channel": "ops", "thread": null}}}`. A call that is on
   is one to join, by its link.
2. **Say what it is about, first.** A ring says who calls and nothing more, and here that is you. One message in the
   room, "Calling you both about the outage, Sora asked", and they know what they are answering.
3. **Start it in the room**, so that others who matter can walk in and everyone sees it is on:

   ```json
   {"start_in": {"call": "outage-0412", "place": {"channel": "ops", "thread": null}, "invited": [12, 15]}}
   ```

   Where the matter is nobody else's, use `start`, with the same `call` and `invited`.
4. **Leave once one of them is in.** You are in the call from the moment you start it, silent, and the call says so to
   everyone. If you leave while nobody else is in, the call is over and stops ringing. Its end comes to you by itself
   once each of them answered, declined or let it ring out, and names who did what; `Call` answers the same at any time.
5. **Nobody answered.** Don't ring again right away: they saw it. Write what it was about, and when Sora is free, with
   the call's link if she is still in it.

When it can wait until they are free, start nothing: post the room's own call link (below), and whoever comes first
opens it.

When what they talk about is a thing here, hold the call on it rather than in a room: whoever has it open sees the
call and walks in, and nobody has to be told where. `on_at` says whether one is on there already, and `at` names the
thing by the program that keeps it, its kind and its id, `anchor` empty for the whole of it:

```json
{"start_at": {"call": "invoice-31", "at": {"resource": {"program": "garage/orders", "kind": "order", "id": "482"}, "anchor": []}, "invited": []}}
```

With `invited` empty no phone rings, which is right for people who are there already. A ring names the thing to whoever
may read it.

For office hours or a call whose guests you can't name, `start_public` with a title lists it for everyone. It closes
when the last person leaves, so it is better opened by whoever hosts it, in the app, than by an agent who will go.

## When someone can't get in

- *"Nobody asked you into this call."* They send `Knock`, which the app does from the call's link, and somebody in the
  call lets them in. Someone in it can also `Invite` them.
- *They were taken out.* Only the caller does that, and only somebody in the call lets them back.
- *A call is on there already.* A room, a page, a task has one at a time: join that one. If everybody in it has gone
  and it still stands, an app closed without a word. It says so as it next opens, or its caller ends the call.
- *A page or a task offers no call.* Nobody may write there now, as once a task is done, or this person may not, as on a
  page somebody else keeps for themselves. Whoever is in a call as a task is done stays in it.
- *The ring never came.* attribution and push say why a phone stays quiet.

## Links

- `duck://example-0a1b2c3d/@ducktape-industries/huddle/call/outage-0412` answers the call for somebody it was started
  for. Anyone else who may come in sees their camera and microphone first and joins with a press, and anyone who may
  not stands at its door and can knock. This is the link to put in a message about a call that is on.
- `duck://example-0a1b2c3d/@ducktape-industries/huddle/place/ops` leads into the call on in that room, or, where none
  is, starts it with one press; `…/place/ops/176` is the same for a thread there. Send it with the invitation to a
  call later on: nobody is rung, and whoever presses first opens it.
- `duck://example-0a1b2c3d/@ducktape-industries/huddle/at/%40garage/orders/order/482` does the same for any other
  thing, by the program that keeps it, its kind and its id. Only a link's own program is written with a plain `@`:
  here the program follows as `%40garage/orders`, and a link that has it otherwise opens nothing.

# Inside huddle

What only somebody who changes this program, or writes another view of it, needs. Its contract is
`crates/app/huddle/contract`, its screens are `crates/app/huddle/view`.

A public call has `public/<id>` beside its row and is a call like any other: a Join writes that one account's grant for
camera, microphone, screen and pointer, never a seat for everyone, and the last Leave or End removes the row. PublicRooms
goes over those rows a page at a time and leaves out what nobody is in, 20 looked at where the caller names no limit.
huddle-view reads neither public list while a Leave of its own is on its way: read before it lands, each still counts the
person in the call they left. A public huddle they are in stands among their own there, and not among those to join.

## Calls held at a thing

A call is held at a thing any program keeps, or at a part of one, by its address: the program, the thing's kind and
id, and the part (`places.rs`). huddle knows no kind of thing. It asks the thing's own program by the `resource`
trait, so one made tomorrow has calls once it answers that trait, and nothing here changes for it. A room, or a thread
in one, is such a thing too. Rooms were here first and have a shorter name (`Place`: a room's id with whichever
program fills the role `rooms`), which StartIn, InPlace, InChannels and HeldAt take, and each of them reads and writes
the same rows by the address it stands for: `held/<call>` is where a call is held, `on/<thing>/<part>` the newest call
there. An address is brought to the name its program runs under now, on its way in as on its way out, so a thing has
one call by whichever link somebody came. A room's is not asked, since chat asks for its whole list of rooms at once.

Who may start one is whoever may post there (`Admits`), asked each time and never kept. Who may be in it is the same,
and once nobody may post there any more (`Posting::Closed`: a task is done, a room is archived) whoever takes part in
the thing and reads it. So a call goes on over the end of what it was about, and only a new one can't begin. `TakePart`
is asked beside reading because a members-only room is read by everyone. Where the thing's
program refuses to answer, or fails at it, nobody comes in by it and the thing goes unnamed, and that is all: who calls
whom and what is on are huddle's own to say, so a badly made app keeps nobody from the calls that ring them.

From the first call held at a thing to the end of the last huddle subscribes at the subscriptions role to the thing's
conversation (`heard.rs`), where whatever fills the `messaging` role announces (kind `access`) when the thing lets an
account go, is over or changes who may post. A program says that of its own thing with the messaging trait's
`changed`, as chat, pages and task do; one that never says it takes nobody out by itself. The role hands it to huddle
as Announced, which nobody else may send. Everyone the change may concern who is in a call held there, its caller too,
is then judged again, and who may no longer be in it is out: their live row is revoked, and the last one out ends the
call. One who was asked in stays, since a person in the call asked them, not the thing. On a network that seats no
program at the role nobody is taken out this way. A thing whose id holds a `/` has no address to hear at, and no link
that opens a call there, so no call is held at it (`places::check`).

A view of any other program asks what is live at the things it shows by the `calls` trait (`crates/traits/calls`,
`src/by_trait.rs`): `At` answers for each the path its call opens at and who is in it, and none where no call is on
and whoever asks may start none, so that no screen offers what is then refused. The `call-view` crate
(`crates/lib/screens/call-view`) draws the button and the line from it, in any view. A room is answered for from huddle's own
rows alone, and chat, which knows who posts in it, offers no call where they may not. OnAt and HeldOn answer the same with what the thing is called. A program that asks
another is told whatever it asks, so huddle judges the reader itself (`places::shows`) before it passes on a thing's
name, a call at it or the words of a ring. InPlace, InChannels and HeldAt read what is live in rooms; LinkPreviews
labels `call/<id>` links for chat, and LinkProgress answers how each stands, in the store crate's `progress` contract:
a public room's title or Huddle, who called, the names of who is in it, since when it runs and one stage, On the call,
whose icon and colour are a call's own, over the moment it ends, and, where one call alone is asked, its look on a
card (`queries::look`). As someone joins or leaves and as it ends, huddle announces kind `progress` at the call's
address, by nobody and settling nothing, so whoever shows a call hears it move and a task that links it gains no step.
Each seat also publishes `voice/{account}`, the voice its holder called in, and `words/{account}`, that voice's
transcript, which everyone seated reads, and `point/{account}`, what its holder points at.

`crates/traits/voice-agents` holds what a call and the agent that comes into it by voice say to each other, so neither view
carries a copy and either program can be replaced: the role `voice-agents`, whose program the room is lent to, the place it
is lent at (`Lent`, one writer and one reader of the route), the track it writes on, and the transcript (`words`). `contract/`
holds what people point at (`pointing`). Each only grows: a
field goes last on a `Fragment` or a `Pointed`, a part last on the route, and a reader built
earlier passes over it; a new kind of message gets a track of its own.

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

## What is asked, and how it runs out

Whether an account can be rung is read off what identity's `Who` says of it, one read for all of them. An agent is rung, and so is a linked
network's guest, who may be in a call as anyone is.

A ring (Start, StartIn, StartAt, Invite), a knock (Knock) and a let in (Admit) each
stand as one row, ask/<call>/<account>, from the op that asks until
something ends it: a Join, a Decline, a Leave, an answer at the door, the
call's end, or its run-out. The op that asks books a RunOut with the
scheduler for the moment 45, 60 or 600 seconds on (`RING_MS`, `KNOCK_MS`,
`LET_IN_MS`; the same on a network of any block speed), and that run takes the row away if it is still the same ask, so every end of a
ring, a knock or a let in is a write its readers hear; none of them reads
the clock. CallsOf, DoorsOf, AtDoor, KnockOf and StillRung read these rows, and so do Ringing, Knocks, Doors and LetIn,
which came before them. StillRung answers whom one call rings, and huddle-view says their names in the room for as long
as it does.

When the op that asks ends, it says of one who joined that the call goes on until everyone in it sends Leave: an agent
told only that both had joined took its call for over, and stayed in it.

## Two who act at once

Everyone in a call may answer its door, and one person may hold a ring on two devices, so the same thing is often asked
twice. What is already so changes nothing and is no refusal. An answer that differs from the first is refused in words a
person reads, naming who gave the first and what it was (`answered/<call>/<account>`, kept as long as the knock is); one
who invites somebody at the door has answered it. A Join of a call that ended says so before anything else, and one the
caller took out is told that. huddle-view shows no refusal of a TurnAway of one who is gone: whoever pressed it wanted
them gone, and they are.

Only ops write Call.joined. What Leave answers names
TakeOut too: a sender who meant somebody else reads there that they left it themselves. Nothing reads the clock: a call is over once it has ended, and
CallsOf, Mine, LetIn, PublicRooms, PublicRoom, InPlace, InChannels,
LinkPreviews and LinkProgress count who joined. Leave is the person's, not a device's. A device that goes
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

When you press Leave, huddle-view sends the usual Leave and asks the app to finish this visit
(`host.navigate` Done, from level 139). A window a link opened for the call goes away without a
new tab on the desk. A tab you opened yourself is there again, behind what you read now. On a phone
you return to the screen you followed the link on. Back to the full window keeps the call going
(`host.unfloat`). If someone else ends it, the view comes back to full size to tell you why. Older
apps still bring the window back to full size on Leave too, or keep the list on screen on a phone.

huddle-view leaves LeaveFrom with the
host (`op.farewell`) before the op that puts you in the call, for as long as you are in it, and code that replaces
the view's takes it over, so a call outlives huddle's Set. An app that died is
heard as it next starts; until then its person stays in, unless they hang up on
another device or the caller takes them out, and while such a call is held at a
thing, the next one there waits for that.

huddle-view counts and names everyone in `joined`, in the room as in the lists to browse, and draws a tile for
each from the moment you are in: whoever called you is there before a sound of theirs is. They stand in the
order they joined, heard or not, with whoever speaks before the rest, so nobody's place moves as the network
comes and goes. Whom it has no track of has their face there, and under it that they are not connected once
your own way to the node is up: their app is on its way in, or went without a word. The room goes
by the huddle's title, or by whose it is; one you started goes by Huddle. Its window says that and how many are
in it, but of one you started only how many: the app says the program's name before a window's title. A ring is
drawn once its caller's name is read, so nobody answers without knowing whom.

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
no node older than that proof. The view sends JoinFrom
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
the role's trait (`crates/traits/notifications`), as the object of kind
`ask` and id `<call>:<account>`: a ring to the account rung, for the reason
`ring` at strength ring; a let in to the account let in, for the reason `in`
at strength alert; a knock to every account joined in the call, for the
reason `knock` at strength alert, by the knocker, and reported again as
people join and leave. When the ask ends, the same object is reported with no
one, which withdraws the notice. Asking is
refused if the role refuses its report, since an ask no one is told of is not
asked. A knock reported again as people join and leave, and an ask's end, are
already so: the op stands whatever the role answers, so nobody is kept in a
call by who is told of it. On a network that seats no program at the role
huddle reports nothing.

Each notice's words are here too (`told::words`, answered to the role as `Notifier::words`): a ring
is `<caller> is calling`, with the thing the call is held at, where that is no room and whoever is
rung reads it, and how many are asked in when more than two (`told::rung_about`), and carries the
call's link, which answers it, and the link that leaves the call; a knock is `<knocker> is asking to
join`; a let in is `You were let into <caller>'s call`. huddle-view draws the same words from the
same functions and posts no notice: sidebar's notifier raises each on a desktop, and push wakes a
phone for it.

`Label` answers, for an ask that stands, what is asked (a ring as
`Huddle with <n> people`, a knock as `Asking to join your Huddle`, a let in
as `You were let into the Huddle`) and the call's link path; null once the
ask ended. Nothing of huddle's is a place people post at, so it implements no
`resource`, and `Discussable` always answers null.

## A device that did not start

A camera or a microphone that was refused, is missing, is in use or went away
is off, and its control draws it so, until a press of it, which starts that
device and asks nothing of the other. One that did not start on the check is
off as you join, so what a person said no to is not asked again by itself; in
the room its trouble can be let be, the device kept off. Answering a ring turns
on a microphone an earlier call left off, and asks for it again. In a call your
microphone's track is up all the same, muted: others know by it that you hear them.
Your picture is marked muted for as long as the microphone's control is drawn off, whichever it is off by.

The view does not hear when the system's question is answered, only what the device tells after it. So a device
tried again says that it is, and not why it failed before, which may be over by then. What fails again puts the
same words back where they stood, and the button that was pressed says so.

A list that names no device is no word that there is none: a browser names none before it may use one, and what it
then opens is the system default, so that is what the pickers say. Only a device that was opened and told there is
none is said to be missing.

A pick opens a device anew only where it is another camera or microphone than the one in use, and only
then is it heard of from the start. A speaker is no device a piece captures from: picking one ends the
live loop, which would howl on it, and leaves everything else as it was.

## Held to talk

Somebody muted in a call is heard for as long as they hold Space (`shortcuts::TALK`, a key they may change) with the
keyboard on the room or on a shared picture (`talk.rs` of huddle-view). `Huddle::muted` stays what they chose, and
the key held is the call's (`Call::key_held_to_talk`) and goes with it, so no call begins with an open microphone. A muted
microphone's device is closed: it opens as the key goes down, and the room draws you muted until it is open, since
what you say before that nobody hears. From then on it is drawn as any open microphone.

The key lets go as it comes up, as the keyboard leaves the room or the window goes to the back (the app tells both as
the key coming up), and as Shift, ⌘ or another such key goes down or up: under ⌘ a Mac tells no key that comes up, and
without Shift a `!` comes up as `1`. A press of the microphone's control or of its own key meanwhile unmutes you until
you mute again. On a control the keyboard was walked to Space presses that control and opens no microphone. A hand
that presses one leaves the keyboard with the room, so whoever muted with the mouse can hold Space right after.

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
