# settings-view

What every view shares is in [Writing a view](../../sdk/view/README.md). Its routes are `account`,
`approvals`, `notifications`, `agents`, `policies` and `invites`, each the section of that name (`Section::of_slug`);
any other leaves the open section as it is and is said over it.
Each is a row the view puts in the app's account menu (`state::MENUS`), so a section added here gets its
row here too.

Invites makes a device's invite (the host's `invite.device`, stood on chain by identity's `Invite`). It
is a link: it is shown as a QR code (`design::Qr`) for a phone's camera and copied for a message, until
identity's `Invite` query names no maker, which is a device having come in with it or a withdraw
elsewhere. A host whose text is no link shows the text alone.
Where the network names no server that leads a device in, an invite brings in only one on the same Wi-Fi
or a private network with a computer of it (meeting-view): the row that makes one says so, and below it
stands what brings in one from anywhere else, with the vote that names a server. An invite that stands from
before that vote says it on its own card, since it still brings in no other. An invite made on such a
network that says nowhere where a computer is, as an app or a node from before makes it, would bring nobody:
it is not kept, and the page says what to update. Which of the unused invites are such ones from before
cannot be told, since identity keeps no more of an invite than its key.
A computer that runs with no app on it joins by a line of its own, which Nodes makes for whoever has an
account: Invites links there (`duck://<chain>/halo/add`).

Account also shows whom the reader blocks (identity's `Blocked`), and to an account that runs the
network (identity's `Operators`) how many reports nobody settled (the `messaging` trait's `Reported`)
with the way to them. A person deletes their own account there: one `RevokeMany` names the agents
they manage that still stand, the computers' accounts they manage, whose votes they cast, then the
person. The dialog says how many of each and takes it only once their name is typed.

Approvals is how a person says yes, and what is done as them without it, so an agent's account has none. Its first part
is whether approving takes their face, finger or passkey (`src/guarding.rs`): which keys of their account ask for them
is identity's `Guards`, and how this device checks them is the app's `host.guard`. Turning it on wants recovery words or
a passkey first. A device that can check them and isn't one of those keys asks another to let it in, a request like any
other, or takes the recovery words, where they are a guard, on the app's own page (`Place::APPROVE_HERE`).

Auto approvals, below it, is identity's `AgreeAhead`: whatever those on its list ask of the person is done at once, as
them. The person adds people and agents one at a time, found by name, and each counts by itself, their own agents too:
an agent under somebody listed is covered only once it is added. Adding one sends `AgreeAheadTo` with that account
alone, which the app says by name before they sign; whoever is listed stays as they are, so that no press for another
brings back one that stopped counting. A request of an agent the person knows offers the same (approvals-view). The
switch says whether anybody is listed. Off, it opens the list to add from; on, it sends `AskMeAgain`. "Ask me again"
beside one sends `TakeBack` with no ops: they are off the list, and what was entrusted to them ends too. Either is one
press and asks nothing.

Under "Always allowed" stands whom they entrusted single ops to (`Entrusted`): an account a row, with the ops it
may send as them and one press that takes them all back, sent with no question asked, since taking back
harms nothing. Nobody is entrusted here: an agent asked to do something as its person from now on sends them a
request for identity's `Entrust`, and the app says what it allows before they sign. What was done without asking
them comes last, newest first (`DoneFor`), entrusted or agreed ahead.

Notifications is what rings the account beside what calls it, one of three steps: nothing more, the
answers in threads it is in too, or every message of the rooms it listens to and every `@here` as
well. Each step is a set of the `messaging` trait's `reasons` the notifications role alerts it
of. That role keeps it (the `notifications` trait's `AlertMeOf`, read back by `Alerts`), so it holds on every
device, and one sent any other way is seen here. A step picked stands while its write is out, and
gives way to what is kept where that is refused. Where an account asked for reasons that make no
step, none is picked.

My agents lists no computer's account (identity's `Sort`), since Nodes shows those. It opens the agent
picked beside the list, or under its own row where the window has no room for both
(`has_room_beside`), so a press always shows what it opened. One just made is not in the list yet, and
until it is its own steps stay in place of another agent.

Of the presses on whom an agent answers, the one that was made turns and the others wait
(`Answering::asked`). A choice on its way stands as picked, and one that landed is what the agent has from
then on, with no reading of it in between; one refused gives way to what is read again.

What is typed, sent and refused is the seated account's (`view::Whose`): it waits while the session
tells no account, and goes with another account or network. Each form holds its own write, so a write
whose form is gone lands nowhere, and an op is offered again only once it is known not to have run
(`Host::ended`).

An edit sends what it changed and never the list it started from, so what changed elsewhere
meanwhile stands: whom an agent answers by identity's `AnswerParty`, a person named for one that
answers anyone by `NarrowTo`, a picture by `SetAvatar`, a policy's name and people by ownership's
`Amend`. A name, the reader's own or an agent's, saved as it was opened sends nothing. Where who may was picked anew, an
agent sends `SetOwnership` for Only me or Anyone, and a policy sends `Regrant` for any pick, which
carries the pick and whom the sheet added, never the name it read. An open policy sheet holds what
the reader added, took off and typed; the rest of it is drawn from the policy as it stands. A
policy's save holds its sheet until it is answered, and the sheet waits in its section where the
reader left it.

The sheets use `design::changing_sheet`: a list of people, an answer to a save or an action that
leaves with a picture can change the contents, but not the height of the docked sheet.

Invites lists the device invites that still stand, read while the section is open and drawn last,
since they come after the page stands. The one shown as a code is no row of theirs. One write is out
at a time: the button that sent it turns, the others wait, and a refusal is said where it was pressed.
