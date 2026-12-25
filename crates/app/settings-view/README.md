# settings-view

What every view shares is in [Writing a view](../../sdk/view/README.md). Its routes are `account`,
`agents`, `policies` and `invites`, each the section of that name (`Section::of_slug`).

Invites makes two kinds, the one people need first. A device's (the host's `invite.device`, stood
on chain by identity's `Invite`) is a link: it is shown as a QR code (`design::Qr`) for a phone's
camera and copied for a message, until identity's `Invite` query names no maker, which is a device
having come in with it or a withdraw elsewhere. A host whose text is no link shows the text alone.
A node's (the host's `invite.create`) lets one computer join as a node, and only the computer that
runs this one makes it.

Account also shows whom the reader blocks (identity's `Blocked`), and to an account that runs the
network (identity's `Operators`) how many reports nobody settled (conversations' `NewReports`)
with the way to them. A person deletes their own account there: one `RevokeMany` names the agents
they manage that still stand, then the person, and the dialog takes it only once their name is typed.

What is typed, sent and refused is the seated account's (`view::Whose`): it waits while the session
tells no account, and goes with another account or network. Each form holds its own write, so a write
whose form is gone lands nowhere, and an op is offered again only once it is known not to have run
(`Host::ended`).

An edit sends what it changed and never the list it started from, so what changed elsewhere meanwhile
stands: whom an agent answers by identity's `AnswerParty`, a picture by `SetAvatar`, a policy's name
and people by ownership's `Amend`. Where who may was picked anew (Only me, Anyone, or people in place
of either) an agent sends `SetOwnership`, and a policy `Regrant`, which carries the pick and whom the
sheet added, never the name it read. An open policy sheet holds what the reader added, took
off and typed; the rest of it is drawn from the policy as it stands. A policy's save holds its sheet
until it is answered, and the sheet waits in its section where the reader left it.

Invites lists the device invites that still stand, read while the section is open.
