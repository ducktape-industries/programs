# view-wire

The wire between the host and a view: the nodes a view draws and the events it hears, every method
it may ask (`view_wire::methods`), and every code the host refuses one with (`methods::refusal`).
The runtime a view is written against is [`crates/sdk/view`](../view/README.md). The palette, and how
keys, bytes and accounts read to a person (`short_hex`, `fingerprint`, `preview`, an account's `badge`
and `note`), are [`crates/sdk/design`](../design/README.md)'s.

This file says first what may be added here, then what a view can ask of the app, group by group,
then what it can draw and hears. An app is installed on people's devices and a view comes from a
network, so the two are never of one age: `host.methods` names what the app at hand answers, and
where the shape depends on more than a name, its paragraph says from which wire level it holds.

The limits below on `perf.views`, `clipboard.read`, `clipboard.files`, `invite.create` and
`Node::Screen` start with the first build containing app change 1714. Neither `host.methods` nor
the wire level tells these builds apart. Earlier apps could return other panes' costs and the app's
memory, read the clipboard on an unrelated press, sign an invite without asking, or share the
whole display on a press where the system had no picker.

## What may enter

A name here is a promise to people we will not meet. Their views ask by it on networks that run
none of our programs, and every app installed so far has to be told apart by whether it knows it. So
nothing enters because one of our screens needs it: what a feature cannot do without a new name is left
out of the feature. One of Ducktape's owners is asked for a name only where it is worth having for views
that are not ours, and decides before it is added
([AGENTS.md](../../../AGENTS.md), "A feature uses the SDK, it does not edit it"). Whoever adds a method, a node, a field, an event
or a command answers five questions in the change, and its reviewer asks them again:

1. **Would a view on a network that runs none of our programs need it?** Name such a view and what
   its person does with it: a map, a music player, a shop. If the name or its fields fit that view
   badly, they are shaped to a screen of ours; shape them again.
2. **Is it only the app that can do it?** The app holds the device, its windows, the person's keys
   and their yes, and the connection to a node. What a view can do with what is here already belongs
   in the view, or in the SDK once an owner has decided so (`Host::fresh_id` is made of `host.random`). And
   the app does it without knowing a program, its items or its words: a thing that works only because
   the app knows a program belongs to that program's own ops, queries and view.
3. **Is it the only way to do this here?** Where something here does nearly the same, that one grows
   (how a name grows is in `src/codec.rs`, GROWING). Two different acts keep two names: nothing is
   merged to make the list short.
4. **Can someone who never saw it use it from its row below and its words in the code alone?** That
   someone is as often an agent as a person.
5. **What does a program that means harm do with it?** Every program is taken for one, ours too. The
   answer stands on the list of every road out of a program (`crates/testing/hostile/roads.toml`), closed or
   open with what is to close it, and a name the list lacks fails its test.

How many views of ours use a name says nothing either way. One that a single screen of ours uses
stays when the device alone can do it, one that ten use goes when it fails a question, and nothing
is kept or added because it may be wanted one day.

What moves is named by when it does, never by how it looks on one screen ([Movement](#movement)): a
new look is a pose, a curve or a field of the when it plays at.

A method enters with the wire level it came at, right after its kind in `methods!`. An app of a lower
level is then said to be old where a view asks for the kind, and an app of that level or a later one
that does not list it never is: its device has none, or the place the view stands in
([view](../view/README.md), "A host built at another commit"). The level stands with its method
(`Method::SINCE`), and only the goldens read all of them at once: a deploy takes a view to ask every
kind whose name its code holds, so a view that linked such a list would wait for an app that answers
the newest kind of all. `tools/check-view-abi.py` refuses one that does. A variant appended to a request enters
with what `Hosted` says of it (`Hosted::takes_in`), which a view asks before it sends one: a host that
does not know it refuses the request `malformed_request`, and nothing there says the app is old.

The tables under "What a view asks" hold every name of `methods::ALL`, the one under "Names that went"
every name of `methods::former::ALL`, and the one under "Names nothing took over" every name of
`methods::GONE`; a test refuses a name in the code without its row, and a row without its name.

## What a view asks

### The network

Only the app holds a connection to a node, so whatever a view reads of a network it reads through
the app, and it reads only what the node would tell anyone at that node.

| Name | What it does |
|---|---|
| `program.query` | One query to a program, answered with what the program answers. |
| `program.watch` | The same query, answered again each time its answer moves. |
| `program.changes` | Which keys of a program each block wrote. |
| `program.describe` | An op in the words its program gives it, for a person to read. |
| `chain.status` | The connected node: its chain, when that was founded, its height and what it runs. When the newest block came is `chain.facts`'s to say. |
| `chain.ask` | One thing that node tells whoever may read of it, by its name, in the shapes of the node's own contract. |
| `chain.heads` | Each finalized block's head as it comes. |
| `chain.blocks` | A page of finalized blocks, newest first. |
| `chain.block` | One finalized block. |
| `chain.tx` | One transaction, by where it stands or by its id. |
| `chain.txs` | A page of transactions, of every program or of one. |
| `chain.facts` | A page of blocks without their transactions, each with how many it holds. |
| `chain.door` | Where a halo answers plain HTTP from this computer. |
| `blob.get` | A blob the node holds, by its id. |
| `blob.manifest` | What the view in a code blob declares, without fetching the code. |
| `blob.section` | One custom section of a blob, without fetching the rest. |
| `blob.unseal` | The blobs of a sealed file opened for this view's program, wherever a view of it names one of them. |
| `lane.call` | One request to a node on a lane of the view's own program. |
| `lane.follow` | What a node goes on saying on such a lane, or on one another program's view shares. |
| `live.publish` | A track in a live room of the view's program, up while the subscription stands. |
| `live.send` | One object on a track this view publishes. |
| `live.subscribe` | What someone else's track carries. |
| `live.tracks` | Which tracks a room has. |
| `session.watch` | A session of a room of the view's program, tick by tick. |
| `session.send` | One input of this person's to it. |

`chain.ask` carries what a node tells as `program.query` carries what a program answers: a `Call`, the
name of the thing and its ask in borsh, answered with what the node said. The app reads neither, so
what a node learns to tell is on a screen as soon as a view links the shape of it from core's
`node_wire::tells` (`Tells<tells::Storage>`), and on no newer app. That module lists what may be asked,
and core's README says what each means ("What a node tells by name"): a node tells it to anyone who may
read of the network there, and no ask makes it do anything. A node without such a name refuses
`unknown_request`. For a node from before it told by name, the app has the answers of the eight things
views asked before `chain.ask` came ("Names that went"), and it learns no more of them.

### What the person writes

Only the app holds the person's keys, and it asks them before it signs what they have to read
first.

| Name | What it does |
|---|---|
| `op.submit` | One op, signed by the person. |
| `op.bulk` | Several ops kept all or none, confirmed at once. |
| `op.submit_each` | Several acts confirmed at once, each kept and answered by itself. |
| `op.put` | Blobs put on the network: bytes the view has, a file the person picked, as it is or sealed, or one the node offers. |
| `op.allow` | The person's one yes to this view's ops on a role's program while it is open. |
| `op.held` | What was sent and has no outcome yet, what waits for the network to come back included. |
| `op.out` | Whether an op this view asked is on its way, or the person is still being asked. |
| `op.farewell` | The one op the app sends for the view once it is gone. |
| `invite.create` | A validator signs one full node invite. Ask on a press of its own, never on opening a page. The app then asks the person, who can refuse. |
| `invite.device` | Prepare a secret and link. Only a separate press to keep the key with identity lets anyone in. |
| `host.key` | This device's key for the network, and whether it can sign. |
| `host.guard` | Which key of this device signs only once its person was checked, so that a view can say whether this device approves. How it checks them is here for views from before. |
| `op.guard` | For views from before the app had its own page for it: the op that gives the person's account such a key of this device. |
| `key.sign` | The person's signature on a message of the view's, under the purpose it names. |
| `key.mls` | One call on this device's member of a program's encrypted groups. |
| `key.mls_turn` | This view's turn on that member, against every other view of the device. |
| `key.keep` | Signs an op that keeps the person's devices together for the view's own program, with nobody looking. |
| `device.sign` | Signs an op of the view's own program with nobody looking, for the program that hands keys out on this network. |

Both invite methods are for the view of a program in an office (`undeclared_capability` otherwise).
`invite.create` spends the press (`needs_gesture` without one). The app shows the local validator's
key, the network and the invite's lifetime, then asks for this one signature. Declining gives
`consent_refused`; `not_asked` means another question was pending or the app could not ask. Without
a signer the answer is `invite_unsupported`. Never retry on your own. Recording whose computer it is
with `InviteNode` takes a separate press. `invite.device` needs no validator signature.

The node's pack names every blob it holds with its kind (`node_wire::tells::Pack`), and `op.put` puts
one under the kind the view hands back with it (`NewBlob::kind`), so a press asks the node nothing it
said before.

`op.bulk` sends several ops as one frame of the seated key (the kernel's `$bulk`, from
protocol 3): they run in order and land all or none, a step's `fills` writing an earlier
step's whole output into its body first, and the person confirms every step on one card
where any needs one. It answers `Bulked`: every output, the refused step, or in doubt.
`bulk_fill` finds a fill's slot from the body encoded with the filled value as all 0x00
and all 0xFF bytes. A view sends one `op.bulk` for each act of a person's that takes more
than one op, never a chain of `op.submit`s that a refusal could leave half done. A network at an
earlier protocol runs no `$bulk` and refuses the frame whole, as the ask's own error and not a
`Bulked`: `unknown_program`, naming `$bulk`.

At wire level 94 a view can leave the host one op to send as it goes: `op.farewell` (`Option<Call>`,
`None` to take it back). A view's code does not run as its pane closes or the app quits, so what it
would have said then (leave this call, close this session) it says while it runs, and the host sends
it once, whichever way the view goes. Replacing a view's code sends nothing: the new code stands in
the old one's place and takes its farewell over. It starts from the snapshot, holding none of the old
one's calls or tracks, so it goes back into what the old one was in, ends that and takes the farewell
back, or leaves it for when it goes itself. The host judges a farewell when it is left, as it judges
`op.submit`, and refuses one the person would have to confirm (`not_asked`). An app that crashed or was killed says
it as it next runs, late, so a farewell is an op that takes back only what this view did; a device that
never runs again says nothing, and the program still ends what nobody said goodbye to by its own rule.
Before level 94 a host answers
`unknown_request`, and a view closed without a word stays in what it was in, as before.

A view learns when an op it asked is on its way from `op.out`, asked with that request's id. Only the app
knows whether it put a card up for the op and what the person answered, so a view that
says at the press that something is being done says it over the question itself, and says it of an op
they then decline. `true` comes once nothing is left to ask, at once for an op the app asks nothing
about, and `false` where the op ended before that. The runtime asks it for a view
(`Host::under_way`), and takes the op to be out where a host does not list it. On a host that lists it
`consent_refused` is the person's own no on the card and nothing else. An op they were never asked about, because
another confirmation of the view still waits or there is nowhere to ask, is refused `not_asked`, which a
view tells them; a host from before says `consent_refused` of that too. Where the check of their face, finger or passkey
ended without them, after their yes on the card or as `op.guard` makes this device's key, the answer is `no_check`,
which a view tells them as well: their press would seem to have done nothing otherwise.

At wire level 92 a host signs identity's `SealToRecoveryKey` for the program that submits it
without asking the person, as it signs that program's other device group ops. A host before
`RECOVERY_SEAL_LEVEL` cannot read the op and asks the person to approve it, so a view seals to
recovery keys only where `Hosted::signs_recovery_seals` says so.

At wire level 133 a host signs what keeps a person's devices together with nobody looking: `key.keep` takes the bytes of
one op of identity's. It signs one that says how this device stands among the account's others for the view's own
program (`PublishDeviceEntry`, `PublishDeviceKeyPackages`, `FoundDeviceGroup`, `CommitDeviceGroup`, `SetAccountMlsKey`,
`ShareSecret`, `SealToRecoveryKey`), refuses every other `unauthorized`, `RetireDeviceEntry` included, and answers as
`op.submit` does. What a person sealed opens on their new device only once an older one lets it in and hands it the
keys, and only the app holds the key that signs that. A notifier may not declare `op`, since nobody sees what it signs.
These ops change nothing but which of the person's own devices open what is theirs, so it asks them here, and an older
device lets the new one in while its program is closed. A host before level 133 refuses it `unknown_request`: there a
view sends the same ops by `op.submit`, and an older device does its part only while the program is open on it.

At wire level 134 a host signs an op of the view's own program with nobody looking (`device.sign`), where that program
fills the network's role `mls` or `encryption`: it takes one op's bytes, answers as `op.submit` does, and refuses any
other program `unauthorized`. Those two hand keys from one device to another, which a device does while its person is
elsewhere, and their ops do nothing else. Which code fills the roles is the network's to say, and the app signs for no
program because of its name.

At wire level 136 an op that counts is signed by a key that checks its person first. Which ops count each program says in
its warning module (`describe::Told`), and which keys of an account sign only after a face, a fingerprint, a passkey or
words on paper identity says (`Guards`). Where the account has such keys, the host signs what counts by one of them that
is on this device, whichever of `op.submit`, `op.bulk` and `op.submit_each` asked: its own card says first what is signed
and for which program, `op.allow` doesn't stand in for it, and the frame is signed once and not held for later (`op.held`).
Where none of them is here, the host offers to ask for one op on the device that has one. Taken, the answer is
`asked_elsewhere`: a request waits there, and the view shows the message as it stands. Otherwise it is `guard_elsewhere`,
which names those devices, and nothing was asked of any. A view does nothing else for any of this.

What a view does ask: `op.submit_each` where one press answers several things that don't depend on each other, so that
one card says them all, a device's own key checks the person once for them, and one refusal leaves the rest alone. A
passkey checks the person once for each act, since a browser signs one thing at a time. Its answers come together, one
for each act in the order asked; an end that a later app says and the view doesn't know is `None` there, and costs none
of the others. A network's program refuses one act as it would refuse it sent alone. `host.guard` says
which key of this device signs so, for a view that says whether this device approves. A host before level 136 refuses both
`unknown_request` and signs with the everyday key, so there an account with a guard is told by the program where to do it.

How a device checks its person, and changing that, is between the two of them: the app has a page for it (`check` among
`host.pages`), no method sets it, and no program works differently by it (identity's README, `## Guards`). `op.guard`, which
makes this device's key and answers identity's `AddGuard` for the view to send, is for views from before that page.

### Links

Only the app can open a window, a pane, the browser or the mail app, and it does so for a person's
press.

| Name | What it does |
|---|---|
| `link.visit` | Opens a link: here, in a pane beside, in a window or in a card. A press with ⌘ held (Ctrl off a Mac) says more than the place named: the link opens to the right of the view, which stays and keeps the keys. Wherever it was asked to open, a program whose view is in a live room (it sends a track or plays one) is handed it there, since a second view of the program would take the call from the first. It needs a press or key (`needs_gesture`), but from the sidebar's own view while the app greets a new account ("The program in the `sidebar` role"); a host from before that refuses this one too. |
| `link.press` | What a view built to preview the links in its text asks at a press on one: opened to the right of the view with ⌘ held, else left for that view to preview. A new view opens it with `link.visit`. |
| `link.read` | The bytes a `duck://` link names, from the node that serves them. |
| `link.catch` | Opens a page in the browser and answers the address on this computer it came back to. |
| `link.page` | What a web page the person linked says of itself: its title, what it is about, its picture. |

At level 140 (`CARD_LEVEL`), `LinkPlace::Card` on `link.visit` asks to open a local view over the
current screen, without replacing it or adding a visit to its history. A menu row can say the same
with `"card":true`. A card is a new instance. The app sends it `Event::InCard` before it draws, so
it can show the body alone. It tells no embedded view. There is no event in an ordinary pane.
The app draws the surrounding frame and identifies the destination outside the area the view can paint.
Close, Back or `host.navigate` with `Done` dismisses it. A real request for consent always takes
precedence. A card neither reads the view underneath nor gives a result to whoever opened it.
Links elsewhere and live rooms keep their ordinary opening. Only send `Card` to a host at level 140
or later; earlier apps ignore the menu field. `Host::visit` in the view SDK uses `Here` when the
host's level isn't known yet or is too low.

From wire level 131 (`MAIL_LEVEL`) `link.visit` also opens an email address, `mailto:` and the address
alone (`methods::mail_address`): the device's own mail app comes up with an empty letter to it. A link
that brings a subject, words or a file for the letter is refused, so nothing a view read goes into
what a person sends. A host below that level refuses every `mailto:` link, and the SDK then says that
the app is older than the view.

At wire level 107 a view can ask what a web page says of itself: `link.page` (its `https://` address)
answers the title, description and picture its Open Graph tags name, or `None` where it says nothing
or cannot be read. The host reads the page and its picture from the person's own device, so nothing
between them and the site learns more than their opening it would tell, and it sends no cookie and no
word of who asks. A view that could have any address read could send what it reads on the network out in
one, so the host reads only an address the person's own hand gave that view: typed or pasted into one of
its fields, as the field stands at a click or Enter, or on the clipboard as the view reads it at the
paste key; and each one once, until the person puts it there again. It is asked for whole, cut as
`ducklink::bare_end` cuts a link in prose: from `https://` to the whitespace after it, less the
sentence's punctuation. The host lists the method in `host.methods` where it reads pages (not on the
web, where a page may read no other site's).

At wire level 91 a view can open a page whose answer comes back to this computer: `link.catch`
(`CatchAsk { url, back }`) hands `url` to the system browser as `link.visit` does, listens for the
one request the browser then makes to `back`, a loopback address with a port
(`http://127.0.0.1:<port>/…` or `http://localhost:<port>/…`), and answers the whole address it came
back to, telling the tab it may be closed. It needs a press or key (`needs_gesture`), so a view
sends it inside the press; dropping the request stops the listening. The host reads nothing past
the scheme, host and port: which page, which port and what the answer means are the view's (an
OAuth sign-in's code and state, read by model-view from model-wire's catalog). It is in the app
only because only the app runs on the person's computer, where `127.0.0.1` is theirs. A host that
cannot listen there (a phone, the web) and a host before level 91 answer `unknown_request`, and a
view opens the page with `link.visit` and takes what the person pastes.

### Where the view stands

Only the app knows its windows, who is signed in, and what the person came from.

| Name | What it does |
|---|---|
| `host.methods` | What this app answers, so a view offers only what works. |
| `host.session` | Who is signed in, which network this is, and the programs it runs under another id than a view asks for them by (`Session::runs_as`). Also what leads any device to this network, for its person to hand on: its own link, else a web address of it (`Session::lead`). |
| `host.locale` | The languages the person reads the app in, for a notifier, which hears no `Locale` event (level 118). |
| `host.visible` | Whether a person has the view before them. |
| `host.route` | Each link opened into this view. |
| `host.showing` | The view says which of its places it shows. |
| `host.items` | The app asks which item of the view's a link belongs to. |
| `host.item` | The view's answer. |
| `host.title` | The name of the view's window. |
| `host.badge` | How much is unread in it, on its tab. |
| `host.navigate` | Name a visit, replace a place, go Back or finish the visit (`Done`). |
| `host.return` | The places Back or Forward returns the view to. |
| `host.before` | Whether there is a visit to go back to. |
| `host.float` | The view's pane in a window of its own, over others, but never over a question the app waits on. |
| `host.unfloat` | The pane back where it was. |
| `host.placement` | Where the pane is now. |
| `host.over_all` | Whether this is the view that stays over every screen, and each time the person calls for it. |
| `host.pages` | The app's own pages a person may look for by name, such as those of its settings. `notifications` is the one where they choose what may notify them. |
| `host.show` | One of the app's own places, or a page `host.pages` named. A host whose `host.guard` checks a face or a finger also has the page `approve-here`, which `host.pages` leaves out: recovery words typed there let this device approve. The account's place takes a reader who has none to where one is made, from level 127. |
| `host.widget` | A command to a part of the drawn tree: scroll here, take the keyboard. |

At wire level 84 the host keeps one history for each window, across every view in it, and a
view takes part with two methods. `host.navigate` says the view's step: `Visit(place)` when it
shows a place, `Replace(place)` when the place it showed is gone or it stepped up from it, and
`Back` to return to the visit before this one, in whichever view that was. On a `Replace` the
host looks through the view's unbroken run of visits in the window: where the view named
`place` earlier there, the host returns to that visit, past every visit made after it, however
many; otherwise it rewrites the current visit. Either way Back never returns to the place left.
On a phone the history holds each screen once, where it was seen last, by the bytes alone: a view
there names a page the same way whatever on it a link led to.
A window may have a Forward of its own, which leads to what Back or such a return left until the
reader goes somewhere new. A place is bytes only the view that names it reads, and the empty
place is the view's root, where a view that has named no place stands; the host never reads one.
`host.return` is the subscription the host answers `Back` and Forward on, both alike: each item
is a place this view named, to show again. `Back` needs a press or key (`needs_gesture`), as
`link.visit` does. With the place, and on a `Replace` that returns to an earlier visit, a host may
stand the page's scrollers where they stood as that visit was left, unless the reader or the view's
own command scrolls them first; a view draws the same page either way. A host before this level answers both `unknown_request`: there a view steps
back inside itself only.

At wire level 139 (`DONE_LEVEL`) a view can ask `host.navigate` for `Done` when the person finishes
what they opened it for. Like `Back`, it needs a press or key (`needs_gesture`). It names no target.
Where a link opened a window of its own, the host dismisses that pane alone, even if it has since
moved onto the desk. A pane the person opened themselves stays: one that floats goes back to its desk,
behind what the person reads there, where `host.unfloat` brings it in front. On a phone, the visit a
link led to gives way to the screen the link was followed on. There is nothing to dismiss in a tab the
browser itself owns. Ask only where `Hosted::takes_done()` says so: a host may know `host.navigate`
but not this step.

At wire level 128 one view of a network may stay over every screen, such as what plays while the person
reads elsewhere, or whom they are asking. The network's `sidebar` view names it (`over_all`, "What a view
declares"), and the app keeps it in place over whatever the window shows, across every pane, tab and
page, until the window closes or shows another network. It is laid out over the whole window under its
title bar, and on a phone over the screen inside its safe edges, so where in it anything stands is the
view's own. Only what the view draws with a ground or a listener of its own is there for the pointer: a press
elsewhere reaches the screen beneath. It never has the keys until the person presses into it or calls for
it. As it lets them go they return to what had them, or on a phone to the screen beneath and no field of it,
which would bring the keyboard up.

`host.over_all` tells a view of that program which of them it is. The one over the screens is told `Here`,
with how many times the person called for it by the app's key for asking (⌘E, Ctrl E): the app hands it that
key while it follows this, and opens its own asking for a view that does not. A view of the same program in a
pane is told `Elsewhere`, and `Nowhere` where none stands, as in a window of one pane. A link to an item the
program shows opens in the one over the screens, on its `host.route`, unless a pane shows that item already or the
person asked for a pane or a window (`link.visit`'s place, a press with ⌘ or Ctrl); a link to the program itself
opens its page in a pane. A host before this level answers `unknown_request` and opens each of them in a pane.

At wire level 101 the host tells a view whether the window holds a visit before the one the view
stands in, `host.before`: an item at subscribe and one per change. The history is the host's, and
which page lies under which is the view's, so each says its own half of what Back does: with a
visit before, Back returns there, and on a phone the tab a link was followed on is one; with none
(the program opened by its icon, or by a link from outside the app), there is nowhere to return to
and the view leaves each page for the one under it, down to its root. A host before this level answers `unknown_request`, and a view that asked `Back`
with no visit before is returned to its root.

### A view inside a view

Only the app stands between the two, which may be of different programs.

| Name | What it does |
|---|---|
| `host.framing` | What the view that embeds this one hands it. |
| `host.frame_ask` | An ask of that view, answered by it. |
| `host.frame_tell` | A notice to it, which wants no answer. |
| `host.frame_answer` | The embedding view's answer to an ask of the one it embeds. |

At wire level 83 an embedder can mark a `Node::Embed` as `body`: this frame
is part of its own screen, not a link preview. A preview can show its body
at the link nesting limit; that does not let it unfold more links. A chain
of body frames cannot return to a program already composing that screen.
Older hosts ignore the hint and older frames default to previews. A phone's
Back goes to a body frame in sight before its embedder, where the frame's root
hears `on_back`: a sheet open in the frame shuts and the screen stays. While
the embedder has a sheet or dialog of its own over the frame, Back is the
embedder's; a frame inside that sheet is still asked first. An older host hands
Back to the embedder alone.

At wire level 80 a `Node::Embed` can set `shares_layer`. Its frame then draws
what floats in it (deferred draws, an overlay's modal, a sheet, a tooltip) in
its embedder's layer, over the embedder's pane, instead of inside the frame's
box. The embedder decides it frame by frame: a frame that is a column of its
own screen shares; content it places in a document does not, so an embedded
program never draws over its embedder. Hosts before level 80 skip the field
and keep the frame's floating draws in its box.

### Another program's code on this device

A program's rows are open to every program, but what its code makes out on a device (a text it decrypted, a key it
holds) is there alone. Only the app runs both, so one program's code asks another's through it, and the app says who
asks.

| Name | What it does |
|---|---|
| `device.ask` | Asks another program's code here, by its name or the role it fills, and answers what that code gives. |
| `device.wait` | The same for an answer that may be long in coming, such as once another device has sent a key: its one item is the answer. |
| `device.asks` | For the part of a module that answers: each ask as it comes, with the program that asks, and each its asker let go of. |
| `device.answer` | That part's one answer to an ask, or its refusal. One for an ask that ended already is let go. |
| `device.confirm` | That part asks the person, on the app's card, whether the asking program may have what it asked for. |

All five came at wire level 134, and an app before refuses them `unknown_request`. The body is the two programs' own to
agree on, and the app reads none of it. It passes an ask on for any program and names the asker from what it knows
itself, so what may be had is the asked program's to decide: by who asks, or by the person. A refusal reaches the asker
as the program wrote it.

A view asks what is answered at once with `device.ask`: like every request it holds the view back, where new code of it
came, until it is answered, and a new connection refuses it `stale_connection`. What it waits for goes by `device.wait`,
a subscription, which holds nothing back and goes on over a new connection. The asked program answers both alike, and
hears one it did not answer again where its part started anew meanwhile, so that part answers the same ask twice
without harm.

The person's card says who asks and `DeviceConfirm::what`, what they get. It rests on the press the ask came with, once:
an ask no press made, or one with no screen in front of the person, is answered `false` and shows nothing, so no program
brings a card up while a person does something else.

What answers is a part of the program's view module of its own (`view::export_answers!`), a
[notifier](src/notifier.rs) in every way but three. Its two exports are `answers_init()` and
`answers_tick(ptr: u32, len: u32) -> u64`; its manifest is the custom section `ducktape.answers.manifest`; and the app
starts it at the first ask, not as the network connects, and again after it stopped, at a new deployment, a new
connection or another key of the person's. It alone hears `device.asks`, answers and confirms: to any other part those
are `unknown_request`. A module without it refuses every ask `unheard`.

### Telling the person

Only the app reaches the system's notices, its lock screen, and what lists things over every view.

| Name | What it does |
|---|---|
| `notify.post` | A notice of the view's own. |
| `notify.seen` | The person saw what this view posted under a tag. |
| `notify.seen_all` | The person saw all of it. |
| `host.acts` | What can be run on what the view shows now, for Spotlight and the person's agents. |
| `host.act_runs` | Each run of one of them. |
| `host.act_ran` | What came of a run. |
| `host.card` | A thing of the view's on the lock screen, with how far along it is. |
| `host.card_lower` | That card taken down. |
| `host.cards` | Which of the view's cards are up. |
| `host.share_text` | Offer one string in the system share sheet on a press or key. The person chooses where it goes. |
| `host.network_away` | How the app says that this network is away, while it is. |
| `host.network_mark` | The picture the app draws for this network. |
| `host.words_wanted` | Which languages the app wants its network's words in, and for which of its crates. |
| `host.network_words` | What this network says for the app's own sentences and for its programs' names. |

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

At wire level 97 a view can put one thing of its program on the device's lock screen: `host.card` (`CardAsk`: the
thing's own link path and how the program is asked its progress), `host.card_lower`, and `host.cards`,
which tells the view which of its things are up. The view names nothing the card says: the app asks the
program its `link_progress` as anyone may, shows the card as that program drew it, and has the network's
push program move it while the app is closed, so how a card looks is its program's to change and a view's
update changes none that is up. The person puts one up, by a press, and nothing else does. A device without such cards
and a host before level 97 list none of the three in `host.methods` and answer them `unknown_request`;
a view looks there first, and where they are missing asks for none and offers no card.

From wire level 141 a view with the `host` capability can offer text to share. Show the action only
where `host.methods` lists `host.share_text`: an older app or a device without the sheet leaves it out
and answers `unknown_request`. On a press or key, ask `ShareText` with one `String`, such as a receipt.
Even a file address stays plain text. The request spends that input in the open view (`needs_gesture`
without a fresh one, `request_closed` after the pane closes). The answer `()` means the app handed the
text to the presenter. The view cannot choose a destination or learn whether the person sent anything.

At wire level 132 a view hears from the app that its network is away: `host.network_away`, a title and a note in the
reader's language, or none while the network's node answers, and an item follows each change. The app is what tries to
reach the network, so it alone knows why it cannot: that its computer does not answer, that the network here blocks the
way, that this device is offline, or no more than that it does not answer. A view that has nothing else to show says
those words as they are. What a person sends meanwhile the app keeps on the device, over a quit too, and sends once the
network is back; `op.held` lists it to the view that opens in between. A host before level 132 refuses the method
`unknown_request`, and the view says only that it cannot connect.

`host.network_mark` (wire level 75) sets the picture the shell draws for the
view's own network. It takes the SHA-256 digest of one held image blob, as
returned by `op.put`, or `None` to remove the picture. No network, account,
path or URL is supplied. The host uses its own connection and the program
bound to the network's `profile` role, not a network chosen by a view. The
last picture can remain visible when the network is not connected. A host
without this method keeps drawing initials. Views discover it through
`host.methods`; its absence does not prevent reading or changing a profile.

At wire level 122 a network words what the app says: the app's own sentences, its menus and Settings, and the names,
groups and menu labels of the network's own programs. `host.words_wanted` tells the view in which languages, the
reader's most wanted first down to the one the app brings itself, for which crates, and which languages the app brings
(`own`): in one of these a single line of the network's is worth handing over, since the app says the rest itself. An
item follows each change. An app from before `own` leaves it empty and wants none of the languages it brings. The view
answers with `host.network_words`: every language the network has for the app, by its own name, which Settings offers
beside those the app brings, and, where one is wanted, how it writes a number and its lines, each with the sentence's
name and the English it was put for. The app knows no program by it. What it is handed it checks itself: it says a line
only for a sentence it has in that English, that no network is kept from wording, and whose values the line fits. It
keeps the lines with the network, and forgets them with it.

### Files and the clipboard

Only the app reaches the device's files, and only those the person picks, drops or pastes.

| Name | What it does |
|---|---|
| `file.pick` | The person picks files; the view gets a handle to each. |
| `file.read` | Bytes of a file the view holds a handle to. |
| `file.release` | Handles the view is done with. |
| `file.save` | A file on the network saved on the device. |
| `file.save_bytes` | Bytes the view holds saved on the device. |
| `file.preview` | Files on the network in the system's own viewer. |
| `file.shrink` | A picture on the network as a small grid of its colours. |
| `clipboard.read` | The text pasted into this view. |
| `clipboard.write` | Text onto the clipboard. |
| `clipboard.files` | The pasted text and handles to the pasted files and pictures. |
| `clipboard.image` | A picture on the network onto the clipboard. |

When the person pastes into the focused view, ask once in the turn that handles the paste. Choose
`clipboard.read` for text alone or `clipboard.files` for both `Pasted.text` and `Pasted.files`.
The app reads at the paste, even if the answer comes later. A button press, a second request for the
same paste or a request in a later turn gets `needs_gesture`. `clipboard.write` and `clipboard.image`
only write. Each needs an unspent press or key, not a paste.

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
under [A phone's screen](#a-phones-screen)).

At wire level 97 `file.shrink` answers the picture the blobs it names hold, in order, made as
small as the view asks: a grid of `columns` by `rows` is laid over it as the host decodes it to draw
it, and each cell comes back as its mean colour, row by row from the top, as red, green, blue and how
much of it shows. A pixel counts in the colour by how much of it shows. What the cells are for is
the view's own: one that sets a picture on a ground of its colours asks for one by two.
`malformed_request` says the blobs hold no picture the host can decode, or that the grid has no cell
or more of them, one way or the other, than the picture has pixels.

At wire level 114 `file.save_bytes` saves what the view holds itself, a file name and its bytes, for a
file no blob of the network holds in the clear and the view opened in its own memory.
It needs a user press or key, its answer is `file.save`'s, and it asks nothing of the node. A host
before level 114 answers `unknown_request`.

At wire level 124 a file goes up sealed and is drawn, played and saved as any other, with none of its
bytes passing through the view. `op.put` takes a `BlobBody::Sealed`: a segment of a picked file by its
index, which the app seals under the key the view names (`crates/lib/encryption/seal`, `segments`) before it
leaves the device. `blob.unseal` names that key and the file's blobs in order: from its answer on, and
while the view runs, the app opens each of them wherever a view of that program on that network names one,
for a picture, a video, a sound, `blob.get`, `file.save`, `file.preview`, `file.shrink` and
`clipboard.image`, and a length the view names there (`VideoFile::lengths`) is of the opened bytes. The
key is the view's to draw (`host.random`), a new one for each file, and to keep: the app holds it in
memory for that program's views alone, and its disk keeps the blobs sealed. A blob may be named with
several keys, and opens under whichever of them seals it; one that opens under none reads as one that
cannot be read, and is tried again once another key is named. An app answers both or neither
(`Hosted::seals_files`), so ask before sealing: one before level 124 refuses an `op.put` that holds such a
body whole.

### The device

Only the app is on the device.

| Name | What it does |
|---|---|
| `camera.devices` | The cameras. |
| `microphone.devices` | The microphones and speakers. |
| `microphone.chime` | A short sound on a speaker, to test it. |
| `host.haptic` | The device under the hand answers a moment. |
| `host.felt` | Whether the person would feel that one here. |
| `clock.ticks` | An item every so many milliseconds. |
| `host.random` | Random bytes from the system. |
| `text.measure` | How large runs of text draw here. |
| `code.open` | A long text the app keeps parsed, for its lines to be drawn in colour. |
| `code.close` | That text let go. |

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

A view that shows a long text a line per row hands it to the host once with
`code.open` (`CodeSource { text, language }`, the `code` capability), which
answers a handle the host keeps for that view, and lets it go with
`code.close`; the host drops a view's handles when the view goes. A
`Node::RichText`'s `code_line { source, line }` says the row is that line of
that source: the host colours it from the source's own parse, so a comment or
a string that spans lines keeps its colour. A row naming a handle the host
does not hold is drawn plain (wire level 44).

### Voice calls

Only the app touches the microphone and the speaker.

| Name | What it does |
|---|---|
| `voice.open` | A call to a peer the view's program finds, up while the subscription stands. |
| `voice.join` | The same call, hearing and speaking in a room another view lent it. |
| `voice.lend` | This view's room lent to such a call. |
| `voice.seal` | The call's offer, sealed to the node that is to answer it. |
| `voice.accept` | The peer's sealed answer. |
| `voice.send` | One text message to the peer. |
| `voice.mute` | The microphone stopped or started. |
| `voice.output` | The speaker the call plays on. |
| `voice.farewell` | The message the app sends as it hangs up. |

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

### What the view keeps

Only the app writes on the device. What a view keeps is its program's alone, apart for each network
and each person.

| Name | What it does |
|---|---|
| `store.get` | The value under a key. |
| `store.set` | A value under a key, or none. |
| `store.list` | The keys under a prefix. |
| `store.changes` | Which keys another view of the program changed. |
| `store.turn` | This view's turn on a key, against every other view of the program. |
| `store.secret_get` | A secret under a key. |
| `store.secret_set` | A secret under a key, or none. |

The host carries no preference of any view: a view that shares settings across its account's devices
seals them into its program's personal Files folder itself, with files-sealed's `settings`, over the
generic `store`, `store.secret`, `program.query`, `program.watch`, `op.put` and `op.submit` methods.

### Looking at the app itself

Only the app can say what it spends.

| Name | What it does |
|---|---|
| `host.log` | One line in the app's log. |
| `host.debug` | Whether the person asked for what only a developer reads. |
| `perf.views` | What the calling pane alone costs the app. |
| `perf.record` | The app's counters held on while they are shown. |

`perf.views` returns at most one row. A shared instance or a pane with no readings gets none.
`PerfAsk.after` can skip that row, never select another. `PerfPage.app_memory` and `PerfPage.next`
are both `None`. Holding the counters on with `perf.record` does not widen what the view can read.

`chain.door` is an optional Chain method, discoverable through `host.methods`. It answers where a
halo's lanes take plain HTTP from this computer and the halo's key, for the halo at the address the
app reaches the network by (`HaloAt::Node`) or the one this computer runs for the network
(`HaloAt::Computer`): its own node's, or the one the app runs where no node of it is here. The
second is answered at once, the first once the network lists that halo. `ends_with_app` says which
of them stops as the app is closed. An older app says nothing there and answers the second of its
own halo alone, which does. A node's key is not its halo's: `chain.status` names the node, and only
this method names the halo a person's `halo` placements stand on. An address is this computer's to
use; `127.0.0.1` in it reaches nothing from another. There is none where nothing answers as that
node at the address the app knows it by, so that only its coordinators reach it: no plain HTTP
arrives that way.

### The sidebar's place

The app has one place beside every view, and the view of the program in the network's `sidebar` role
stands in it. Only the app knows which windows and panes there are.

| Name | What it does |
|---|---|
| `slot.windows` | Every window and what each of its panes shows, and which of them this view is the sidebar of: none, 0, in an empty tab ("What a view declares"). |
| `slot.showing_from` | Each item a pane comes to show, what it showed before, and which visit opened it. |
| `slot.close` | Every pane that shows an item, closed. |
| `slot.trails` | What items sit within, for the app to draw after the title of one a pane shows. The rows replace the ones handed before. |
| `slot.choices` | What the person chose about the app on this device, to be kept for their others. |
| `slot.choices_taken` | What they chose on those. |

At wire level 98 what the person chose about the app itself, such as its language and its colours,
is the same on each of their devices. The app owns the choices and counts them: a `Choice` is a
thing's name, how many choices of it came before, and what was chosen, in words the app alone reads.
`slot.choices` says this device's to the sidebar's view, an item at subscribe and one per change;
the view keeps them where the person's other devices read them, and hands back what those chose
(`slot.choices_taken`). Of one thing the later choice stands (`Choice::is_later_than`), by the same
rule in the view and in the app, so neither clocks nor which device spoke last decide it, and a
person's networks agree through the app they all share. The host leaves a thing it does not know.
Older hosts omit these methods from `host.methods` and refuse them with `unknown_request`.

### The person's search window

Spotlight, the window a person searches everything in, is one for the whole app, whichever networks
it knows, so no network can say how it looks: the person picks the view that lays it out. The app
keeps the field, finds, draws each row and runs it; the view says which row goes where and what
stands around them. The field does one of two things, as the person turns it: it searches, or it asks
an agent, and the same view lays out both.

| Name | What it does |
|---|---|
| `spotlight.found` | What the person typed there, and the rows each network and the app itself found for it. Until a network answers that text, its messages and pages are those it found for an earlier one (`SpotlightSource::earlier`). |
| `spotlight.ask` | Whom the person can ask, network by network, whether they are picking one now, and where their question stands. `None` while they search. |

At wire level 108 a view with the `spotlight` capability is one a person can pick for this. The items
of these two are all it is told, and it places a row with a `Node::SpotlightRow`, by number:
it can neither draw another title over a row nor run one. Since it sees what every network found, it
has no way to pass any of it on. It asks for that capability and no other, and the app stops one that
draws what could carry a word out (a picture or a page read from a network, a link, a place that
takes typing) or could stand over a row or hide it (an overlay, a scroller of its own). An app before level 108 leaves the capability out and shows the view no door.

Asking came at level 120. What the person types to an agent goes to no view that lays this out: the
app keeps it, names between the field and the view whom it goes to, so that no view can say it goes
to another, and hands it to the notifier of the network asked (`slot.questions`). An agent is a row
like any other, and a press of it picks whom the question goes to. The keys stay the app's, so it
says when the person is picking (`SpotlightAsk::choosing`): a view may show the agents then alone,
or always, and the arrows walk them in the order it placed them. A view that lays asking out follows
`spotlight.ask` as it opens, once `host.methods` lists it: an app before level 120 draws asking
itself, and a view that follows it there without looking tells the person that their app is old. For
one that does not follow it, picked by someone who asks, the app lays asking out with the view it
carries, and searching stays the picked one's.

What a network holds is looked for by the program in its `sidebar` role (below), which hears each
text the person looks for on `slot.typed` and answers with `slot.found`, as often as more comes:
whole each time, with whether more may come and whether part of the network could not be looked
through, since the app says nothing matches only once all of it was. A row carries the `duck://`
link a press opens, and is either called what the person typed or says it; those that say it stand
under the label of the program they are in. A session outside the app that searches is no person at
the field, so its text is an ask of its own, under a number no other ever has: it stands in `asks`
while the session waits, and one `slot.found` with that number answers it, once every program has
answered. The app draws the rows beside its own and beside those `slot.findable` holds.

A row found by a name it isn't drawn with, such as an app's English name for a person who reads
Korean, carries that name in `SpotlightRow::also` from level 123, so a view ranks it by the name the
person typed.

### The person's notices

The device holds the notices: its banners, its badge and its waking come from them, the words of a sealed
room are read on it alone, and they stand with no node in reach. Which of them are listed, in what order
and how the list looks is the network's to say.

| Name | What it does |
|---|---|
| `notify.held` | Every notice this device holds for the person on this network, then what came, changed or went. |
| `notify.open` | One opened, as a press on its banner opens it, and read. |
| `notify.read` | Some, or all, read without opening them. |
| `notify.clear` | Some let go of. |
| `notify.menu` | What the app's item in the computer's menu bar lists of them. |

At wire level 119 the list under the app's bell and in a phone's Notifications tab is a view's. The app
seats the one the network's `sidebar` view names (`notices`, "What a view declares"), and the copy it
carries, built from `crates/app/notices/view`, where a network names none or lists none by that name. It
keeps the view running behind a closed bell, so a view follows nothing while the host does not draw it
(`Event::Drawn`); `host.visible` would stop an open one as well, once its window is behind another.
Under the bell the view stands at its own height up to the room there is (`FrameLayout::Fit`); in a
phone's tab it fills its place, its own head row included.

These words are of every program, so the seated view and the notifier of the program in the `sidebar`
role are the only two answered: `unknown_request` to any other view, that program's own among them, and
to the listing view itself in a pane or an embed. A notice about another network, or about the device's
keys there, is told to that network's list alone. `HeldNotice` names no tag, since a view's own tags may
hold what only that view should read. The app keeps doing what only it can: it raises and takes down a
notice's banner, counts the badge, folds a notice into the one it takes over, and lets go of what was
read a week ago.

The three acts are heard at a press and at no other time. `notify.read` with `HeldRead::All` also marks
what the person's other devices show and this one has not taken in yet.

### The program in the `sidebar` role

The app works for networks whose programs it never heard of, so whatever takes knowing one is done
by a program of that network. Which one is the network's to say: the one in its `sidebar` role. Its
view stands in the app's place above, and its notifier runs on every connected network, whichever is
in front, and does seven things for the app. A network may seat any program there, and one that leaves
a thing out has an app without it and nothing broken: the app offers only what is answered.

| Name | What it does |
|---|---|
| `notify.filed` | A finished notice, filed: its words, the link it opens, the program and item it is filed under, and when what it tells happened. |
| `notify.unfiled` | What was filed under a tag, taken back. |
| `notify.unseal` | What a notice says sealed, opened on this device for its words. |
| `slot.typed` | What the person looks for, and what is asked beside it (`SlotAsk`). |
| `slot.found` | What was found for either on this network. |
| `slot.askable` | Whom the person can ask here. |
| `slot.questions` | The questions they asked that have no answer yet. |
| `slot.send` | The one op a question takes. |
| `slot.done` | How one ended. |

- **It files notices** (level 118). The app keeps no program's notices apart from another's: it shows
  what `notify.filed` hands it, opens its link as it is, and reads nothing of the network for it. Only
  this notifier files, since it names any program as the one a notice is about. It says each change
  once: the app keeps no record of which it has seen. From level 125 it says when what it tells
  happened (`FiledNotice::at`), the time the app keeps it under; told none, the app keeps when it heard
  of it. An app from level 95 to 117 takes `notify.told` instead, and one before that `notify.change`,
  and both find the link and the tag themselves. What was said sealed the network can't word, so from level
  130 the notifier asks for it (`notify.unseal`): the app opens it with what the view that reads there lent
  this device (`key.mls`), as it does for a push with no view running, and hands no key on. It opens nothing
  on a device that has not read there yet, and `host.methods` leaves the name out where a device keeps none
  of what it is lent; the notice then stands in the network's words.
- **It finds** (level 115): the person's search window, above, says how.
- **Its view may name what a new window opens behind the app's welcome** (level 118), in its manifest
  (`starts`, "What a view declares"): a window can open before anything has run. One that names nothing,
  as `ducktape-industries/sidebar` does, leaves the welcome alone. What only a read can tell, a
  `link.visit` says: an app that greets a new account waits for this view to have read what it shows
  (it marks nothing `busy`), takes until then a `duck://` link to a page of its own network that it opens
  `Here` with no press, as long as nothing else is open, and shows its welcome where none came.
- **It says whom the person can ask, and asks them** (level 118). `slot.askable` is whole each time,
  and until it comes, or while it says `Nobody`, the search window offers no Ask. A question on
  `slot.questions` ends in a `duck://` link the app opens.
- **Its view names the list of the person's notices** (level 119), in its manifest (`notices`): "The
  person's notices", above.
- **Its view names what stays over every screen** (level 128), in its manifest (`over_all`): "Where the
  view stands", above.
- **Its view says what stands in an empty tab** (level 142), in its manifest (`spots`), as a route of its own
  page: "What a view declares", below.
- **It says what the computer's menu bar lists** (level 119). It hears `notify.held` as that list does
  and answers with `notify.menu`: rows under headings, in the order they stand, each naming the notice a
  press opens. The app draws them, tells how long ago one came as the menu opens, and ends them with a
  row of its own that opens the whole list, which is all there is until something is said. An app on a
  device with no menu bar leaves `notify.menu` out of `host.methods`, and a notifier that finds it
  missing follows nothing for it.

A question is an errand: the person pressed for it, and the app holds it, under a `key` of its own
making. It ends in one of three ways, and no time ends it:

- `slot.done` answers its key.
- Whoever waits for it in the app lets go of it, and the list comes without it.
- The notifier that heard it ends. The app tells the person it is in doubt, as it does for one sent
  while no notifier listens. A notifier that starts again hears none of these. One that listens
  before the older one ended is handed what still stands.

What ended in doubt comes back only as the person sends it again, under the same key. So the notifier
names what it posts by the key and looks for it there before it posts; one it cannot look for is in
doubt too. It may declare no `op`, since it runs with nobody in front of it: for an errand it sends
one op with `slot.send`, which the app judges as it does `op.submit`, the person's card included, and
only while that errand is open. A second op for it is refused `needs_gesture`, which says nothing of
how the first went. An errand is the account's that pressed it: one that is out as another account
takes the seat is answered in doubt. `SlotEnd::InDoubt` says it may have gone through, in the app's
words.

An app before the level each came at refuses it `unknown_request`.

### What the app holds of its own

What the app can open, which notices this device holds and how far the person read on it are the app's
own facts, whatever programs a network runs. The sidebar's view and the views that show them read them here.

| Name | What it does |
|---|---|
| `slot.rail` | The programs with a view. |
| `slot.doorless` | Those of them with no door of their own. |
| `slot.creatables` | What each program's view can make. |
| `slot.create` | One of those, made. |
| `host.create_asks` | A view hears such an ask. |
| `host.created` | Its answer. |
| `slot.unread` | The items with notices that show as new. |
| `slot.oldest_unread` | The link of an item's oldest notice that shows as new. |
| `slot.findable` | The rows the app's search matches by itself: what the sidebar lists and no program can be asked for. |
| `host.read_places` | How far the person read each conversation of a program. |
| `host.read_parts` | The same for some conversations and threads, with their unread. |
| `host.start_read_display` | Where what is new begins in a conversation. |
| `host.shown` | How far the person read one now. |
| `host.notice_counts` | How many notices of each conversation show as new. |
| `host.reads_owed` | What this device read that the person's record does not hold. |
| `host.reads_taken` | What that record holds. |
| `host.reads_told` | Read marks, sealed, for the app to write there. |

At level 79 `host.read_parts` watches just the requested conversation paths
and thread roots (`None` for the timeline). The first snapshot and each
changed snapshot match the request in length and order. Each part has its
own optional read position and two counts of its notices: `unread_notices`
are those past the position, which show as new, and `unseen_notices` every
unread one, 0 from an app that does not know it. `display_after` is
instead the optional starting boundary for new-content marks across that
conversation. Only `host.start_read_display` establishes a new boundary,
once per conversation, without reading anything. Subscribing never writes.
`host.shown` still advances read positions, not the display boundary.
`slot.oldest_unread` asks for the link of the oldest notice of one slot item
that shows as new. It returns `None` if none does and does not mark it read.
Older hosts omit these methods from `host.methods` and refuse them with
`unknown_request`; the earlier methods and their replies are unchanged.

How far a person read a conversation says what shows as new in it, on every surface; it does not say
that they looked at what it passed. `ReadPlace::unseen` says that: the posts at or below the positions
that nobody looked at. A view says so of what it moves a position past without showing it, as a press on a
conversation's row does (`Unseen::through`), and tells a post again as it comes into view, which takes
it out. A notice of a message stays unread, listed and on the badge, until its message was looked at on
any device or the notice was opened or cleared. Two devices join by the furthest position and by what
either looked at. A device that keeps the field short names more posts than those, never fewer, so a
notice may stay listed for it and none goes. `host.read_places` says positions alone. An app or a
notifier that does not know the field drops it, and every post it passes reads as looked at.

So a notice is counted in one of two ways. `slot.unread`, `slot.oldest_unread`, `host.notice_counts` and
`unread_notices` count what shows as new: an unread notice of a message past where its conversation is
read, and an unread one linked to no conversation. The list of notices, the badge and `unseen_notices`
count every unread one.

How far a person read is one record for all of their devices. The host keeps this device's copy
and hands the notifier that carries reads what the record does not hold yet (`host.reads_owed`, a
`ReadMark` for each conversation, item, opened notice, or everything at once). Any program's
notifier carries them by following that, one at a time on a network, a later one taking the seat;
which program does is the network's choice, and the host names none. The notifier seals
each for the person's devices alone and hands it back (`host.reads_told`), and the host writes and
signs the one op that keeps it, the notifications role's `Read`: beside `key.keep` a notifier sends no op nobody
pressed for, and nothing is written that the person did not read here. What the other devices told comes in through
`host.reads_taken`, which the host joins with its copy, so every surface that asks it what is
read (`host.read_places`, `host.read_parts`, `host.notice_counts`, `slot.unread`) follows.
`notify.told` is `notify.change` with what the notice is to the person (`NoticeNews`): one another
device received stays unread until some device reads it, where `fresh: false` filed it read. A
host lists what it answers in `host.methods` and refuses the rest `unknown_request`.

### What the app still does for an older sidebar

A network takes a new sidebar when its owner chooses, and one from before may ask the app for what a
newer one does itself. These names fail the second question: through them the app carries what one program
says of its things to another's view, and reads a notice's change for it. A newer sidebar asks any program
of its things itself, by `link_things` and `links_listed` (the contract `store::things`), and hands the
app each notice finished (`notify.filed`). No view here asks by these names. The notifiers of the programs
still answer them, since a network takes each app by itself and may run a new program beside an older
sidebar. Names and answers go together once no sidebar on a network asks by them ("Names nothing took
over", below), so build nothing on them, and add none.

| Name | What it does |
|---|---|
| `slot.listed` | The programs whose notifier lists its items. |
| `slot.list` | The first rows of a program's list. |
| `slot.folder_listed` | The programs whose list has folders. |
| `slot.folder_list` | The first rows of one folder. |
| `slot.titled` | The programs whose notifier tells titles. |
| `slot.titles` | The titles of some items. |
| `slot.itemed` | The programs whose notifier tells which item an address is. |
| `slot.items_of` | The items some addresses belong to. |
| `slot.endings` | Which of some items have ended. |
| `notify.lists` | A notifier hears an ask of its list. |
| `notify.list` | Its rows. |
| `notify.folder_lists` | A notifier hears an ask of a folder. |
| `notify.folder_list` | Its rows. |
| `notify.titles` | A notifier hears an ask of titles. |
| `notify.title` | Those titles: all of them once each is read, then each that moves. |
| `notify.items_of` | A notifier hears an ask of addresses. |
| `notify.item_of` | Their items; an empty one says the address is none of the program's. |
| `notify.endings` | A notifier hears an ask of what has ended. |
| `notify.ended` | All that have, once each is read and again as they move. |
| `notify.change` | A notice about one attribution change, for an app before `notify.filed`. |
| `notify.told` | The same, saying what it is to the person. |

### Names that went

A view built before one name took another over still asks by the old one, and an app installed before
that knows only it. So a host answers these names, each through the one in its place
(`methods::former::now`), and lists them in `host.methods`, where such a view looks before it offers
something; and the SDK asks an older app by them (`Method::former`). A new view uses none.
Under `# former` the golden's `schema.txt` says which name the SDK asks by in place of which, so that a
deploy knows an app without the newer name answers the view all the same.
They go once no view on a network asks by them.

| Former name | Now |
|---|---|
| `link.open` | `link.visit`, `Here` |
| `link.open_from` | `link.visit`, `Here` with its `origin` |
| `link.pane` | `link.visit`, `Beside` |
| `link.window` | `link.visit`, `Window` |
| `op.catalog_put` | `op.put` of `BlobBody::Offered` |
| `op.core_put` | `op.put` of `BlobBody::Offered`, of the kind `core` |
| `host.id` | `Host::fresh_id`, of `host.random` |
| `host.framed` | `host.framing` |
| `slot.showing` | `slot.showing_from` |
| `chain.network` | `chain.ask` of `tells::Network` |
| `chain.slow_blocks` | `chain.ask` of `tells::SlowBlocks` |
| `chain.storage` | `chain.ask` of `tells::Storage` |
| `chain.traffic` | `chain.ask` of `tells::Traffic` |
| `chain.catalog` | `chain.ask` of `tells::Catalog` |
| `chain.packed` | `chain.ask` of `tells::Pack` |
| `chain.core` | `chain.ask` of `tells::Core` |
| `chain.core_source` | `chain.ask` of `tells::CoreSource` |
| `sound.play` | a `Node::Sound` in the tree, which nothing can turn an ask into: a host plays it as it did |

### Names nothing took over

Such a name went with what it did, and no host answers it (`methods::GONE`). A network takes a new view
when its owner chooses, so a view that asks by the name still runs somewhere long after none here does,
and the app cannot tell where. That no view of ours asks is therefore no reason to end one. A name ends
this way only when the person in front of such a view can still do what they came for. One that is their
only way to it is answered until no view on a network asks by it, as a former name is. `op.model_seal`
was ended against this: Model on other networks had no other way to add an account, and no update of the
app brought it back.

Each row says what a view that still asks is left without, and whoever ends a name writes its row.

| Name | What a view that still asks is left without |
|---|---|
| `chain.pack` | The node's whole pack in one answer; `chain.ask` of `tells::Pack` gives it by pages. |
| `host.act_asks` | Being asked to act on an item its person picked in another view. |
| `host.acted` | Answering such an ask. |
| `host.screen` | What is on screen, for a notifier: it may tell its person of what they are looking at. |
| `link.shows` | How a link would open, before it is pressed. |
| `notify.about` | The item a notice of its own is about; `notify.post` posts one without it. |
| `notify.answered` | The answer its person picked on a notice; opening the notice stays. |
| `notify.needs` | The list of what waits for its person, handed to the app whole. |
| `notify.opened` | Its words for a sealed notice. |
| `notify.opening` | Hearing that a sealed notice came to be worded. |
| `notify.sealed` | A notice only a device of its person can word. |
| `op.model_seal` | Adding a model account and signing one in again, until the network takes a newer Model. |
| `recipient.call` | Asking in the name of one of many accounts; a notifier runs for the one signed in. |
| `recipient.list` | Which accounts those are. |
| `slot.act` | An act on an item, asked of the view that does it. |
| `slot.actables` | Which acts there are to offer on an item. |
| `slot.opened` | Each item a pane comes to show; `slot.showing_from` tells it. |
| `slot.reports` | Posting a report of a stopped view on its own network. The app sends one to whoever makes it, once the person presses for that. |
| `socket.open` | A socket of the view's own to the outside. |
| `socket.send` | A message on that socket. |
| `voice.answer` | A peer's answer to a call as plain text; `voice.accept` takes it sealed. |

## What a view draws, and what it hears

### Movement

A container says how it moves in `Interactivity.motion` (a host skips the motion of an image, an svg
or a list, which moves in a container around it). `Motion` has eight fields, and each is a when:

| When | What plays |
|---|---|
| `enter` | The node comes into the tree: from a pose to its own look. |
| `exit` | It goes out of the tree: from its own look to a pose, or as dust. |
| `change` | Its look differs from the frame before. |
| `height` | What it holds makes it taller or shorter. |
| `press` | It is pressed. |
| `repeat` | It shows: a round over and over. |
| `moves` | It stands elsewhere than in the frame before. |
| `follows` | A scroller, a voice or a film moves, and the node with it. |

A pose is a style entry the node starts from or goes to, a scale, a turn, and an offset in pixels. A
timing is a duration, a delay, and a curve, which is a cubic Bezier, a spring's damping ratio over the
duration, or a number of steps, and linear when it names none. The host plays it with its toolkit's
native animation, and the view never waits on it: the view's state is already the new one when the
motion starts. Every value of a style that has an in-between is interpolated, and one that has none
switches at the end, which a spring passes more than once: a length told as a share has none with one
told in pixels or rems. A motion that begins before another of its node has ended starts from where the
node is drawn, and `moves` goes on beside the others, each in its own time.

No `enter` plays in a view's first drawing, whose nodes were not awaited, but on a node that says
`busy` (`Aria`): that one stands for what is still being read. Its delay holds where motion is reduced
too, so a view that enters its reading signs from no opacity after 200 ms, as long as the host holds
back its own, shows none of a read that is over by then. A host from before this draws such a node at
once in the first drawing. A node that repeats plays no `enter`: what waits holds what pulses.

`enter` with `joining` plays only where what holds the node was drawn before it, so a mark that turns
as it changes stands still when a screen first shows it or a list scrolls to it.

`exit` draws the node as a ghost that takes no input and that the view never hears of, unless it stood
hidden or out of sight: what nobody saw leaves nothing. Of the containers with an id that held it, the
nearest that the frame leaves standing draws it, over all it holds, so the ghost goes where that
container goes, is cut as it cuts, and is gone once it is. Only the frame of the container's own
`height` on its way does not cut the ghost, so dust rises past a place that closes behind it. Where
none stands, the ghost goes out where it stood in the window, and so does one that was laid over that
container, as a menu is, or that a name took out of sight. An app from before this draws each where it
stood in the window. With `dust` the node is wiped away from its left edge in the timing, and what it
was drawn with rises off it as dots, which fade about as long again after the wipe. Dust rises only
where what held the node stays, so a row scrolled out of a list and a screen that is left go without it.

`height` eases how tall a container stands when what it holds changes. The host draws it in a frame of
the height reached so far and cuts what is past the frame, so nothing in it is squeezed and what
stands below it moves with it, a node with `moves` too: while a height is on its way none slides by
itself, and one that a frame lays elsewhere then is there at once. One that also has an `enter` opens
from nothing the first time it is drawn. One that holds nothing has no height, and shows what it held,
inert, until it has closed; filled again it opens from where it is, however wide it is by then. The
node has an id, and is as tall as its content and never as its parent. One that holds another on its
way goes with it. A `height` with no duration is applied at once and remembered, so the node can later
close from it.

`press` brings the node's `active` look and takes it away in its timing, or as `change` does where it
names none. Its `ripple` is the mark of the press: the background of the ripple's style spreads over
the node from where it was pressed, within the node's corners and under what it holds, and fades; its
timing is the whole mark. It plays only on a node that takes a click. Of the nodes a press falls on,
the innermost that takes a click has the press, with a ripple or without one, so a plain button, a
link or an embedded view in a row that ripples leaves the row still.

`repeat` stands for as long as what it tells of, so it costs no render of the pane: a host draws the
node alone, in its place on the pane it last drew, and never lays the pane out for it. So a repeat's pose
changes only what paints: opacity, a solid colour the node itself sets (its background, border or
text), a scale, a turn, an offset, and a left or top in fractions of the parent on a node whose own
side is one too. What moves is that colour, wherever the node and what it holds paint it: words that
inherit it, and a child that sets the same one. So a colour the node leaves unset or fully transparent
gives the host nothing to move, and two of the node's own colours that start alike must end alike. A
repeat outside this, a gradient or a left or top in pixels among them (an offset says that), rests:
the node is drawn still, in its own style. Every repeat goes round on one clock of the host's, so
marks that repeat alike move together whenever each appeared, one that appears joins the round under
way, and a repeat's delay is not a wait before its first round but how far behind that clock it
stands. With `alternate` a round goes to the pose and back.

`repeat.light` plays in place of the pose: a light goes over the words the node holds itself (its
`Text` children, not what stands deeper), from before their start to past their end, once each round,
over all their lines at once. The words are drawn at `rest` of their opacity where the light is not
and whole at its middle, and it has faded out `reach` pixels from there. The curve's `steps` say how
many places a round has, evenly apart, and between two of them the window sleeps. It draws nothing at
all while the words are out of sight. A host that does not know the light plays the pose, so a view
gives one that says the same.

`moves` takes the node from the box it had to the one it has. A node is followed from frame to frame
by its place in the tree, and only one with an id moves so. One that leaves one place in the tree and
stands in another is followed by a `name` of the view's own: the host takes the node carrying the name
now for the one that carried it in the frame it drew last, wherever the two stand (another row of a
list, a layer over the pane). A node with a name moves with what holds it when it is laid elsewhere in
the same place, as the name in a row does when the row moves down its list; with `slides` it goes
there itself, as a node with no name always does. In no time it goes at once, and what it holds keeps
what was on its way in it. What plays is what the view changed: a page, a sheet
or a pane the host moves or resizes whole takes along what stands in it. What the node holds goes with
it: a node in it with an id neither enters nor leaves nor slides by itself, and a change of look on
its way goes on. It grows with its box, all of it as one picture, corners and words with it, and is
cut to the box where the two shapes differ, never stretched. Turned back on its way it goes on from
where it is drawn.

A list draws, of the rows a frame holds, those in sight alone. So a named node that goes to a row the
frame holds out of sight in the same list leaves past the edge that row lies beyond, and one that
comes from such a row comes in over that edge, both in the timing of its `moves`. A row the view does
not send is in no frame and gives no edge. Without one, a node that goes out of sight leaves by its
own `exit` and one that comes from there enters. A name two nodes carry in one frame names neither:
each enters, leaves and moves as itself. A node that leaves with an `exit` of its own is drawn leaving
without the named node it held, where that one goes on elsewhere, and keeps its room.

A named node that holds one line of words says so with `line`: it grows as its box grows tall and
starts where the box starts, so a name cut short in one place and whole in the other keeps its letters
where they are read. With `above` nothing covers or cuts it on its way: it is drawn over the whole
window, past the edges of what holds it, until it has come, and then stands where it is laid, cut as
that cuts it. A name that two pages of one view hold (a row, and the head of the page it opens) goes
from the one to the other over both, and the pages fade instead of sliding, for as long as the name
takes by the `timing` the page that comes gives it, or the slowest of them where they hold several. The
host has no time of its own for it. A page drawn off by a finger slides with everything it holds.

`follows` is no animation: it takes no time, and the node stands as far between its own look and the
pose as what it follows says, with no render. It follows one of three things. A host that knows none of
them draws the node in its own look.

- `scroll` is a scroller's place. At its top the node has its own look, `distance` pixels further it
  has the pose, and between the two it stands where the finger holds it. `of` names the scroller by its
  id, the nearest to the node of those that carry it, or none for the scroller the node stands in; no
  `distance` is the scroller's whole way. Where that scroller is not on the screen, or not laid yet, it
  counts as standing at its top, so a page with nothing to scroll looks as one that has not been
  scrolled. With `from_pose` it is the other way round: the pose is the look at the top and the node's
  own is the one it comes to, so a host that does not follow rests on the end that is right without it.
  The node has an id and gives the look it eases no `change`. It is the same under Reduce Motion.
- `voice` is how loud a voice is: a live track that a microphone or a remote voice of the same frame
  publishes or plays. While `MediaState::speaking` would say the person speaks, the node stands as far
  toward the pose as the voice is loud, from nothing at the level where speech is heard to all of it at
  full scale; else it stands in its own look, and so it does under Reduce Motion and for a track no
  piece of the frame carries. It is drawn as a `repeat` is, the node alone, so its pose changes
  only what a repeat's may. A node that follows a voice plays no `enter`, `change`, `press`, `repeat`
  or `moves`; `height` and `press.ripple` play beside it, and it leaves by its `exit`.
- `plays` (level 135) is how far a video or a picture that moves has played: it names the piece by its id,
  the nearest to the node of those that carry it. At the piece's beginning the node has its own look, at
  its end the pose, so a bar fills and a grip goes along it with no turn of the view. While the piece goes
  somewhere it was told to go, that place counts. It is drawn as a `repeat` is, with the bounds a `voice`
  has, and rests while the piece is held. Under Reduce Motion it goes on once a second: how far a film is
  says something, which a movement for its own sake does not.

Under the system's Reduce Motion a host draws where each motion ends at once, a repeating node still
and a light's words whole; the delay of an `exit` is still waited out, since it is how long what left
is there to be read. Every struct under `Motion` is sparse: a host before level 88 skips it and draws
the node as it always did, and what a later build adds is skipped the same way. An app from before
these eight plays `enter`, `exit`, `change`, `height`, `press` and `repeat` from a view that says them,
and not what they gained since (`joining`, `dust`, `ripple`, `light`) nor `moves` and `follows`; what a
view built before them says is read into them (`motion/crossing.rs`).

### Text and fields

At wire level 96 (`DRAWN_TOKEN_LEVEL`) a `Node::Field` can have children: the child at the place of
an id in `drawn_tokens` is drawn wherever a token of that id stands in the text, in place of its
words, as gpui-kit's own `Textarea::token` draws one. The text, the caret and every edit stay the
host's; what is drawn gives the line its width and takes no press. A field with more ids than
children, or fewer, is refused. A host below it holds no children of a field, and a patch to one
would be lost, so a view gives them only to a host at that level (`Hosted::draws_field_tokens`).

At wire level 110 (`DRAWN_RANGE_LEVEL`) a `Node::RichText` can have children: the child at the place
of a range in `drawn_ranges` is drawn over the words that range covers. The paragraph stays one text:
the child takes its own width on the line and wraps whole, and what is pressed, selected, copied and
read aloud is still the words, so the child itself takes no press and is not named again. It stands in
the middle of its line and does not make it taller; one wider than the line is laid out at the line's
width. The ranges cover words of one line each, in order and none over another; any other, or a text
with more ranges than children, or fewer, is refused. A text whose style cuts it short with an
ellipsis draws its words. A host below it holds no children of a text, so a view gives them only to a
host at that level (`Hosted::draws_text_ranges`).

At wire level 138 (`READ_SELECT_LEVEL`) a finger selects in a `Node::Field` that is `read_only` as in one
that is written: with the OS's own handles, loupe and menu where it has them, and with no keyboard up. What
is selected comes to the view as in any field, by the `cursor` of its `Event::Text`. A host below it lays
nothing over such a field on an iPhone, so a view that has a person choose words in one asks first
(`Hosted::selects_where_only_read`).

At wire level 137 (`AUX_RANGE_LEVEL`) the words at a range in a `Node::RichText`'s `aux_ranges` hear
what a node hears by `on_aux_click`: the range's route gets `Event::AuxClick`. It comes as the second
button goes down on them, for that is when a menu opens, as a finger held on them is recognized, and,
where the range is also in `clickable_ranges`, as the Menu key or Shift+F10 is pressed or a screen
reader asks for the menu while the keys or the reader are on it (`ClickEvent::Keyboard`, which says
where the words stand). The press is then the text's: no node around it hears it, and the finger that
lifts clicks nothing. A press on other words is what it was. A range that doesn't fall on the text's
letters is left out. A host below this level skips the ranges and gives the nodes around the text every
press, so a view needs not ask: it hears there what it heard before.

A `Node::Field` carries `marks` (styles, comments and a find's matches over
byte ranges of its text) and `edge_claims` (keys the view takes only with the caret on the field's
first or last row), and a `TextChange` carries the marks where the host's edits
left them (wire level 21). A host below 21 sends no marks: `TextChange.marks` is
`None`, and the view carries its own across the change's edit.
The marks and the hidden markup are the view's word on the text at the field's `revision`: the host moves
them with what is typed, where a bold, italic or struck-through mark goes on with what is typed at its end,
and takes the view's again once the view has read that, whether they changed or not.
Its `claims` are the keys the view takes wherever the caret is, but for those the text engine owns
(`KeyClaim::engine_owned`). From wire level 111 (`TAB_CLAIM_LEVEL`) they may name Tab and Shift+Tab,
as a list does that moves a line in and out. Where nothing claims it, Tab writes an indent in a field
that grows and leaves a field of one line. A host below that level refuses the frame that claims it, so
a view asks first (`Hosted::gives_up_tab`). Tab right after Escape leaves the field though it is claimed,
so nobody is kept in one.
A find's match is `Mark::Found { current }` (wire level 62): the host draws it
over the words, the current one stronger, and never reports it back in a
`TextChange`, since it is the view's find and not the text's own. A view sends
it only to a host at level 62 or above (`Hosted::draws_found_marks`).
Lines of code in a field of words are `Mark::CodeBlock { language }` (wire level 105,
`CODE_BLOCK_LEVEL`): the host draws one box round every line the range touches, its ends
included, and colours the range as `language`, by a fence's name, or leaves it plain when that is
empty. A range from the end of the fence that opens the code to the start of the one that closes it
so takes both fences' lines into the box, and an empty block is a box too. A host below that level
does not know the mark, so a view sends it a `Code` over the code instead
(`Hosted::draws_code_blocks`). From that level a `TextChange` also says who made it (`by`, a
`ChangedBy`): the writer's hand, the history an undo or a redo replays, or the view itself. Two texts
do not say it, since an undone deletion reads as typing, so a view that goes on from what the writer
did (closes a block he opened) does so only on `Hand`. It is `None` from a host below that level.

A view edits a field's text with one of two `host.widget` commands, each read at a `revision` of the
document `generation` and carried by the host over what was typed since. `WidgetCommand::Replace` is
an edit of the writer's: his undo takes it back. `WidgetCommand::TakeIn` (wire level 103,
`TAKE_IN_LEVEL`) puts in what somebody else wrote, and is no step of his undo:

- its `edits` are places of the text as it stood at `revision`, in order and none over another, each
  with the words now there and the id of the atomic span they are, if they are one;
- his undo then takes out what he wrote and his redo puts it back, wherever his words stand by now.
  What he wrote comes apart where others wrote inside it; what he took out comes back whole, ahead of
  what others wrote there; and an edit of his that others have wholly undone is no step any more;
- his selection stays where it is in the text, a caret where others wrote staying ahead of their words;
- at a place where he typed since `revision`, others' words go ahead of his, and inside a range of theirs
  what he typed stays, after their words;
- the host answers all of it with one `Event::Text`, whose `edit` covers every place, and with none
  where nothing of it is left to do;
- a host still composing the writer's next letter holds it until the composition ends, as it does a
  `Replace`.

`WidgetCommand::comes_to` is what either comes to in a text edited since, for a view that must know its
own edit when the host tells it. An ask that leaves the text as it reads, as one that only makes some
words of it an atomic span, is answered with no edit. A host below level 103 refuses `TakeIn` whole, so a
view sends it only where `Hosted::takes_in` says so, and a `Replace` elsewhere.

A `Node::Field` also carries `conceal` (wire level 29): markup spans whose hidden
ranges the host lays out as their `shown` text while no end of the selection lies
in the span, and as themselves while one does, drawn faint either way. The host
carries them across its own edits as it carries marks.

A `Node::Field` and a `Node::RichText` name a `language` when their whole text is
code (wire level 44): the host colours it by that language, a fence's name or a
file name, and an unknown one stays plain. A `Node::RichText` also carries
`marks` as a field does; the host draws a `Code` mark as inline code. A host
below 44 draws the text plain.

`InputOptions.caret_only` (wire level 22) asks the host to show a focused
field by its caret alone, with no ring around it, as a document's blocks are.

`InputOptions.walks` (wire level 104) names the list whose rows the field's own arrows walk:
the id of a composite of the same view, drawn or not. The field keeps the keyboard, and while it
holds it the row of that list that claims `aria_active_descendant` is what a screen reader is told
the field is on, as it is told of a list that holds the keyboard itself. Whether the list is drawn
is whether the field is open: a one-line field is an editable combo box, expanded while its list
is there, and a field of many lines keeps the role of its text. A host below 104 reads the field
as one that walks nothing.

`Interactivity.focus_within` (wire level 60) is a node's look while the focused
node is the node itself or one inside it, as CSS's `:focus-within`: a box drawn
around a field lights while the field holds the keyboard. It needs the node's
`focus_handle`. `in_focus` is the other way round, gpui's: the look while the
node sits inside the focused one. A host below 60 skips the key and draws the
node without it.

`Interactivity.on_focus_within` (wire level 104) hears the same fact: `Event::FocusWithin` as the
keyboard comes to the node or into it (`within: true`), and as it leaves both. It is told on
change alone, moves inside the node say nothing, and a node that goes with the keyboard in it is
told nothing. A window that goes to the back takes the keyboard with it, and brings it back. It
makes the node no place for the keyboard to stop at and needs no `focus_handle`.
What opens under the pointer by `on_hover` closes by this for whoever has no pointer. A host below
104 never tells it.

What floats in a node (a deferred draw, an overlay's modal, a sheet) is inside it for both of these
and for every key: a host draws it over the view, and the keyboard in it is still in the node, whose
listeners hear the keys it lets go up.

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

`KeyDown.typing` and `Interactivity.consumes_keys_at_rest` (wire level 112) say whether the person
types. `typing` is true while a text field of the view holds the keyboard, as the host knows it at the
press itself: a view that watched its own focus would hear of it a tick late and could eat a letter.
`consumes_keys_at_rest` stops its keys as `consumes_keys` does, save while the person types, when they
go to the field: what a shortcut that is a bare letter, a pen's D, is written in. A host below 112
sends no `typing`, which reads false, and skips the keys, so their listeners hear them as ever.

### Presses, drags and scrolling

`Interactivity.resource` (wire level 106) is the `duck://` address of what a node stands for: a row of
a file says the file, a card of a page the page, a song in a music player the song. A host that shows
more than one thing at once lets the person take hold of the node and let it go where that thing should
open, and shows by itself where it may land. The view hears none of it. A node with a press of its own
inside this one keeps it, and an address this network cannot open is not taken hold of. Words inside a
paragraph or a field say theirs with `Mark::Link`, which a host reads the same way.

A press that does not move is the view's, save one with the secondary key held (⌘ on a Mac, Ctrl
elsewhere). Where the node pressed says its address and hears the click, or the words pressed are a link
that `on_click` of their text hears, such a host opens the address by itself, to the right of what the
person reads, and the view hears no press. So one click means one thing in every view, and a view reads
the key for none of its own. An address on a node that hears no click is only taken hold of: put it on
the press that opens it. A host without this rule hands the view the press with the key in it, whose
`link.visit` it opens in a pane of its own.

A node that follows the pointer itself, hearing both
`on_mouse_move` and `on_mouse_up`, goes on carrying its own rows while the pointer is over it. A host
below 106 skips the field.

At wire level 78 a node handling a long press can supply `Interactivity.on_press_cancel`.
A platform cancellation then ends that press with `Event::PressCancel` instead of a release.
A real release, even at the original point, is still `MouseUp`. Without the listener the
original release path is unchanged. A host before `PRESS_CANCEL_LEVEL` cannot distinguish
these outcomes for a view: do not start a gesture that requires the distinction there.

A `Node::ResizeHandle` is taken hold of by a pointer, or by a finger that lands in its box, and tells each
move of the hand from there. From wire level 135 its `on_mouse_down` hears where that was, by either hand, so a
line can go to where it was pressed and from there with the hand.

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
At wire level 117 a node's one way may be `Down`: a page pulled down from its start. A finger alone
pulls it, never a wheel or a trackpad, and only where the scroller inside it stands at its start as
the finger sets off, so a scroll that reaches the start on its way pulls nothing. The gesture is then
the node's to its end, back up as well, and `on_scroll_wheel` hears its part up and down. A host
before `PULL_DOWN_LEVEL` reads no way there and sends every scroll: put the listener on where
`Hosted::pulls_down` allows it.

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

`Interactivity.scrolls` (wire level 109) names, by its id, a scroller that a wheel or a finger's pan over
this node moves: the field under a list, the bar under a music player's songs, a cart's sum under what
is in it. The node stands in a place of its own beside the scroller, so what changes its height moves
both in one drawing, and the wheel over it is not lost. The name is read as `Follow`'s `of` is: the
nearest scroller with that id, a list, a uniform list or a container. A gesture still belongs to one
scroller. One inside the node that has room the way the gesture goes takes it first, then the named one,
then what stands around the node. Where no scroller has that name, and on a host below 109, which skips
the field, what stands around the node takes it.

`Interactivity.leads` (wire level 113) names, by its id, a scroller inside this node that the node leads,
as a post leads the thread open under it. A wheel or a trackpad that goes up over that scroller moves what
is around the node first, until the node's start is in sight or the scroller would go from under the
pointer, and then the scroller, in one gesture. The host moves by what the gesture gives and sets nothing
to a place. Going down, a finger's pan, a scroller with no room up and one that names nothing are as
without it. The name is read as `scrolls`' is. A host below 113 skips the field: there the scroller goes
to its own start first.

### Pictures, sound and web pages

From wire level 73 (`Hosted::draws_svg_pictures`) a host draws an SVG's bytes
(`ImageData::Encoded`) or blobs (`ImageData::Blobs`) in a `Node::Image` as a
picture in its own colours, and hands an SVG item of `file.preview` to its
native viewer as the picture it drew. Views give a host below it no SVG
picture: they show such a file as any other file.

From wire level 143 (`SVG_LETTERS_LEVEL`) the letters of such an SVG, its `<text>`, are set in the faces
the app carries, as the words of a view are: in the family the SVG names, and where that lacks a letter in
the face the app itself would take for it. So they look alike on every computer, and a face the app carries
later counts too. A letter none of them has is set in a face of the reader's computer, and is left out where
there is none, as in a web page. Ask `cx.host().is_at_level(SVG_LETTERS_LEVEL)` while drawing before you put
words in a picture that has to have them: a host below it has only what its computer has for them, and a web
page nothing.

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

From wire level 135 a person can see how far a film is and take it elsewhere. A view asks for no level: a
host before it tells no `length_ms`, and a view draws no line for what has none. A `Node::Video` tells
`at_ms` as a sound does, and with it `MediaState.length_ms`, how long the film is, once its file says so;
`PlayCommand::GoTo` in its `commands` has it go on from there, or stand there while it is held, and one that
has ended plays on from there. A picture that moves plays by itself, round after
round, with no word to its view. `Node::Image`'s `plays` changes that: its `on_state` hears the same two
numbers, and its `commands` take it elsewhere, have it stand (`Hold`) and have it go on (`GoOn`). A picture is
at one moment wherever it is drawn (its rasters are held once for all), so the host keeps whether it stands,
and the last word counts for every place and window that shows it, and for one that shows it later. A view
keeps no choice of its own: it draws what it hears, `Playback::Idle` for one that stands and
`Playback::Playing` for one that goes. Before anybody said a word it does as the device has pictures do, so it
stands under Reduce Motion; `GoOn` has it move there too, since the person asked for that very one. A video
plays in one place. The view holds it by `paused`, not `Hold` or `GoOn`. The device too may hold it:
when a live film reports `Idle` the view sets `paused` and leaves it set until the person plays it again.
On a resume, `Idle` may still answer the pause or a seek while paused. It says nothing of the new play
until the player starts again (`Starting` as it opens, or `Playing` directly).
An older app that reports no length may send `Idle` even for a playing film. Of a picture
that does not move, a GIF of one frame among them, nothing is told, and a view draws no bar for it.

Opening a `Node::Screen` spends a fresh press. The person picks what to share in the system picker
or, where there is none, confirms this capture in the app. Camera and microphone permissions do not
cover a screen. Without a press the view hears `MediaStatus::Failed`; declining the app's question
gives `MediaStatus::Gone`. A system picker need not report dismissal. Redrawing the same capture
does not ask again. Remove the node to stop sharing and open it again only on another press.

A `Node::Voices` (level 129) has the host hear a live room by itself: it follows the room's tracks and
plays each one whose name starts with one of `hears` and is not in `except`, from when the track comes
up until it goes down. `Node::Remote` names one track, so a view places it for somebody new in a turn
of its own, and a phone whose screen is locked gives its views none: without a `Voices` in the tree,
whoever comes in meanwhile is silent until the screen is on again. The two go together. A `Remote`
voice of a track the host already plays is that same voice, told to the view from then on, and not a
second one. The speaker stays open while the node is placed, with nobody to hear too, which is also
what keeps a phone's call up while it is locked and muted. A host before level 129 reads the node as
one it does not know and draws nothing, so a view places it without asking and goes on placing each
`Remote`.

At wire level 102 `MediaState::picture` says how large a picture a camera, a screen or a remote picture drew last,
in the picture's own pixels, so a view can lay something over a place in a picture that is fitted
into its box, and knows that a camera which runs has drawn its first picture
(`Hosted::tells_pictures`).

A web pane takes `WebCommand::Find` (its text, forward or back; an empty text ends the find and
unmarks what it found) and `Zoom` (the page's zoom in percent) from wire level 30, and its `WebState`
tells `icon`, the site's icon as the host drew it into a PNG (empty while the page has none), and
`found`, the last find's matches and the active one, from 1. A host below 30 takes neither command and
tells neither.

### A phone's screen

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
keeps its place across. The bar may keep words of its own small under the title, and a press on the
title up there is the shell's to take: what the row has before the title, a Back, and after it hears
its own presses as before. All of it follows how far the scroller stands from its start and nothing
else, and a scroll a finger lets go of with the row between the two goes on to one of them. A sheet
or a modal of the view stands below the bar, and holds the row in it while it is open. A view whose
pages move over one another gives each of them such a row, or none: the host lays the bar out by the
page on top. A host that keeps no bar over the view, and one before this level, scrolls the row away
with the page.

At wire level 97 the modal of a `Node::Overlay` that fills it can say it is the whole screen
(`Interactivity.full_bleed`): a phone takes the node on to the edges of its screen, under the
clock and the bar at the bottom, and pads it by what it went over, so what it holds in its flow
stands where it did and only its ground, and what it places absolutely, reaches the edges. The
clock is white over it while `dark` says so. It covers the title row, and the phone's controls in
it, so the view draws its own way out and hears `on_back`. Where the view's pane is not the screen
(a desktop, the web, the view a phone keeps between its header and its tabs) and on a host before
this level the modal fills the view's layer, as any other. Everywhere its ground is its own: the host
draws neither the surface nor the shade it draws under other modals, so where the node draws nothing
the view is seen through it. An older host draws them under this one too.

A page that ends in a scroller goes on under the bar at the bottom of the screen, and the view does
nothing for it. The host takes the last thing down the view's height, past what floats over it: a
container with an id that scrolls down, or a list, that takes all the room it is given is drawn to
the end of the screen, and the last of what it holds still ends above the bar. A page that ends in
anything else, as in a composer, or that keeps room under its scroller, ends above the bar, and so
does what floats over a page. It is that bar alone: under a keyboard no page goes on. An older app
ends every page above the bar.

### What the app tells a view unasked

At wire level 87 the host tells a view the reader's languages, `Event::Locale`: BCP 47 tags,
most wanted first, ahead of the first tick and on every change, as it tells the UTC offset. The
host owns the fact (the OS's languages, or the one its reader chose); a view says which languages it
speaks (those its pack brings, the SDK's `View::PACK`, and those its network puts), and the SDK matches the tags against those in one place,
`locale::pick` (core's `abi::locale`), which a host's own words, a node's, a program's and a page a
node serves to a browser pick by too: the same tag first, else the same language, in the reader's
order. A view a host never told, a host before this level, or a reader's languages the
view does not offer: the view reads as it was written. A view before this level is never sent it.

At wire level 100 the host tells a view whether it draws the view's pane, `Event::Drawn`: ahead of
the tick's other events, and with the first tick of a view that opens in a pane the host does not
draw. A pane drawn again is ticked for it. One drawn no more is not: `false` waits for the next tick
there is, and a pane drawn again before any came is told neither. The host owns the fact. It says
`false` only where nothing of the pane is painted, and it goes on ticking the view, sending it every
answer and doing what it asks. An undrawn view sends its first tree, and its tree whole on `Resync`;
its other frames carry no tree and no patch, and the first frame after `drawn: true` carries what
moved meanwhile. A command to a part of the tree (a scroll, a selection) goes out with that frame;
one that gives the keys to something the last tree has goes out at once, since the host judges it by
who holds them now, and one that gives them to something only that frame brings goes with it, unless
the keys were asked for again before it. The fact is not `host.visible`, which says whether a person
has the view before them and is `false` for a pane painted in a window behind. A view never told is
drawn, and a view before this level is never sent it and draws always.

At wire level 27 the host tells a view how it reads the keyboard, `Event::Keys`, ahead of the first
tick: whether `secondary` is ⌘ (`command`) or Ctrl. From wire level 112 it carries two facts more. `mac`
says that people read the keys as a Mac's, which a browser on a Mac is though it hands ⌘ on as Ctrl;
`shortcuts::Signs` is the one place either side writes a key for people. `shortcuts` holds, for every
shortcut the view's manifest says, the keys in force: those the person gave it on the app's page of
shortcuts or those it came with, and an empty list where another took its key or the person left it
none. The host settles them alone, since only it sees all that could meet, and tells the view again as
they change. What it leaves out, as every host before 112 leaves out all of them, is heard by the keys
the view declares.

## What a view declares

At wire level 142 the view of the program in the network's `sidebar` role may fill more of the app's screens
than the sidebar: its manifest's `spots` line lists the places it does, each as the place's word, a space and
the route of a page of its own, followed by a comma (`new_tab new-tab,`; `manifest::spot`). Never another
program's, since such a page is drawn of `slot.*`, which the role's view alone is answered. A host reads past
a place it does not know. The one place there is, `new_tab`, is an empty tab: in each one of a computer the
app seats the view once more and tells that seat the route as it comes (`host.route`). The tab stays empty for
everyone else: its seat is told `here` 0 by `slot.windows`, so it is no window's sidebar, writes nothing a
sidebar writes and is in no list, and the title and the place it reports go on no tab. A link it opens `Here`
opens in that tab, in its place. What the link names may show in another tab already; that one comes forward,
and the empty tab closes. Where the line names no page for it, and before level 142, the app draws one of its
own there, the network's programs by name.

At wire level 128 the view of the program in the network's `sidebar` role names the view that stays over
every screen of that network: its manifest's `over_all` line is a listed view's `@owner/name`
(`manifest::over_all`; "Where the view stands" above says how it stands). A manifest without the line, or
naming a view the network does not list, has nothing stand there, as a host before level 128 has, which reads
the line past.

At wire level 126 a view says which rows it puts in the app's menus and what the app's help says of it,
so the app names no program's page. Its manifest's `menus` line (`manifest::menus`) is one JSON list of
`{"menu":"account","route":"policies","icon":"icons/lock.svg","name":"Policies","about":"Who may write what you own."}`:
`menu` is `account`, `network`, `node` or `computer` (`menus::Menu`), `route` what the view hears on `host.route`,
left out for its front, and `about` may be left out. Its `help` line (`manifest::help`) is one of
`{"title":"Sidebar","says":["…","…"]}`, a paragraph an entry of `says`. Each text is English and stands in the
other languages where the manifest's others do, on its `says` line (below). An entry that does not read is
left out alone, so a menu a later level adds costs an older host that row and no other; of two rows with one
menu and route the first is read. A host before level 126 reads both lines past.

At wire level 119 the view of the program in the network's `sidebar` role names the view that lists the
person's notices on that network: its manifest's `notices` line is a listed view's `@owner/name`
(`manifest::notices`; "The person's notices" above says how it is seated). A manifest without the line,
or naming a view the network does not list, has the app seat the one it carries, and a host before level
119 reads the line past and draws a list of its own.

At wire level 118 the view of the program in the network's `sidebar` role can say what a new window on
that network opens first: its manifest's `starts` line is a link path without `duck://` and the
network (`manifest::starts`), and the app opens its own page of help in front of it. A manifest without
the line, or with one that does not read, has the app open that page alone, and a host before level 118
reads the line past.

At wire level 90 a view can say it has no door of its own: its manifest's `doorless` line is `1`
(`manifest::doorless`). Such a view shows what a link names, such as one conversation of any
place, so opened bare it has nothing to show. The app leaves it out of every list of doors it
draws (its rail, Home, Spotlight, its Settings) and names it to the sidebar's view on
`slot.doorless`, which leaves it out of Resources; a link to what it shows still opens it. A
manifest without the line, every view's before level 90, has a door, and a host before level 90
reads the line past and lists the view as it did.

At wire level 96 a view can name places inside it that a phone offers in its dock: its manifest's
`places` line lists each as a route, an icon and a label (`manifest::places`). A phone draws the
view of the program in the network's `sidebar` role as its main screen, one dock cell per place
before its own Notifications and Settings. A pressed cell hands its route to the view on
`host.route`, and the cell whose route the view names on `host.showing` is lit, so which place
shows is the view's alone. A manifest without the line, or with one that does not read, names no
place, and the phone keeps its own dock; a host before level 96 reads the line past. A desktop from
before level 126 opens two places from its own Settings by their route: `settings` in the view of the
validators' program, and `this-computer` in the view of the program in the network's `halo` role.

At wire level 112 a view says the shortcuts it hears for itself, so the app's page of shortcuts lists
them and a person gives them other keys, with no view named in the app: its manifest's `shortcuts`
line (`manifest::shortcuts`) is one JSON list, since a name is free text in several languages and a
comma is a key. An entry is an act every view shares, `{"act":"bold"}`, whose words, keys and time are
this crate's (`shortcuts::Act`), so one choice holds in every view that has it; or the view's own:
`{"id":"tool/pen","name":[["en","Pen"],["ko","펜"]],"keys":["d"],"typing":false}`, with `mac` for the
keys it comes with on a Mac where they are others and `part` where only a part of the view hears it.
`typing` says it is heard only while the person types, or only while they do not; a key that types (a
bare one, or one with Shift alone) is only for the latter. An `id` is lowercase letters, digits, `-` and
`/`, and is kept for good: the person's choice is filed under it. Two shortcuts of a view meet, so that
no key is both, unless they are heard at different times or in different parts. An entry that does not
read is left out alone, of two with one `id` the first is read, and a host before level 112 reads the
line past.

At wire level 123 a manifest says what it shows a reader in every language its view brings: its `says` line is
one JSON object (`manifest::says`), written where the view has a pack.

`{"of":"chat-view/manifest","texts":[{"name":"chat","lines":[["en","Chat"],["ko","채팅"]]}]}`

Each text is a sentence, by its name in the pack `of` and its line in each language, English among them. A host finds
the reader's text by the English that another line of the manifest writes (`Says::text`): the view's name, its
description, its group, the labels of what it makes and of its places, and from level 126 the texts of its rows in the
app's menus and of its help. The view's own network may word each of them, in a language the view brings as in one it
does not, so a host asks for `of` with the packs of its own words (`host.words_wanted`), and the line that network put
for `of`, `name` and that English comes before the view's own.

The other lines stay English and stay what a thing is known by. So a host before this level, which reads the line past,
shows English, as does one whose reader's language nobody has a line in. What the host tells the sidebar's view is in
the reader's language too, and told again when that changes. A `SlotRow`'s `label` and a `SlotPlace`'s `name` are, each
with its English in `also` where that is another, so a person finds a thing by either name. A row's `group` and a
`Creatable`'s `label` stay English, since folds are kept and things are asked for by them, with the reader's beside them
(`group_said`, one for the whole group, and `said`), none where it is the English one.

## The tree a host holds

A host keeps each view's tree as a `Held`. A tree that comes whole goes in by `Held::new`, and a frame's
patches fall into it where they lie (`Held::apply`), judged as they do: a frame it refuses takes the tree
with it, so a host that wants the one before keeps that. The `Moved` that comes back names what they
moved, and a host asks nothing of the rest, so a letter costs its line in a page of any length.

A node is filed under its path: the ids down to it, and for a row without an id its place in the list
(`identity`). `Held::find` answers by the path, and `Held::at` says where that node stands, by which
two of them compare in the order of the document. A path two nodes claim names neither.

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
answers each one. Each recorded kind is one a host of this wire answers,
under its name or a former one: the change that takes a kind out with nothing in its
place (`methods::GONE`) drops it from every recording, and view-wire's own tests
refuse a recording that names such a kind. A line starting `#` is a note. Then, in order:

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
an item of a feed that carries each happening (`slot.showing`, the former
name of `slot.showing_from`) is the next one it hears. A behaviour change adds a scenario at its new level and leaves the
old one as it is. The app pins merged programs, so a scenario changed on one
side breaks the other side's replay at the app's next pin bump, not at the
edit.
