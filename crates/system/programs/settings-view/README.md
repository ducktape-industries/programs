# settings-view

What every view shares is in [Writing a view](../../../sdk/view/README.md). The account menu opens two
sections here, `account` and `notifications` (`state::MENUS`). The arrow keys move between sections,
not to the links after them: Policies and Approvals open other programs.

A link someone kept still opens what it named. `Settings::lead_on` opens `policies` with the program
that fills the ownership role, `approvals` and `invites` with the one that fills identity, and `agents`
with the one that runs agents. None has a pane here. The account menu opens the invite card directly;
an agent's manager works on the agent's page in Agents. An unknown route leaves the current section in
place and shows the reader what couldn't be opened.

Account also shows whom the reader blocks (`Find`, `BlockedBy`), and to an account that runs the
network (one that ownership's `GroupWith` finds among its owners) the way to what was reported (`messaging_trait::link::REPORTS`), a
screen of whichever program keeps what is said. A person deletes their own account there: one `RevokeMany` names the live agent and
resource accounts they manage, the computers' accounts they manage, whose votes they cast, then the
person. The dialog says how many of each and takes it only once their name is typed.

How many of an account's keys must agree before an older one goes is the rule of the program that keeps the accounts,
and the role doesn't say it. So Remove stands beside every key but the last. Where the key is older than this device's
and the account has three or more, the question says that another device may have to ask for it too, and after the
press the account is read again and the page says what came of it: that the key is gone, or that it waits
(`queries::still_holds`).

Notifications frames the screen of whichever program tells accounts what concerns them (the `notifications`
role), since what rings an account is that program's to offer and to keep. attribution's is
`attribution-view`: a switch for each program that has told somebody aloud, and three steps for messages.

What is typed, sent and refused is the seated account's (`view::Whose`): it waits while the session
tells no account, and goes with another account or network. Each form holds its own write, so a write
whose form is gone lands nowhere, and an op is offered again only once it is known not to have run
(`Host::ended`).

`photo/<number>` opens a photo editor alone, without an agent list. `Get` must name a live agent
managed by the reader. The editor follows that answer and drops the cut on a change of target, reader
or authority. The link opens no file. Only Change photo… asks the host to pick one. The app frames
this editor over Agents when it supports cards; otherwise Done returns to Account here.

Saving the name as it was when the form opened sends nothing. A new name changes the name alone,
and a picture changes the avatar alone, so neither takes back what changed elsewhere in the meantime.
