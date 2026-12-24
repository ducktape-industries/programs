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
