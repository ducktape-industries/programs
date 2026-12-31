# settings-view

What every view shares is in [Writing a view](../../sdk/view/README.md). Its routes are `account`,
`notifications` and `agents`, each the section of that name (`Section::of_slug`); any other leaves the open
section as it is and is said over it. Each is a row the view puts in the app's account menu (`state::MENUS`), so a
section added here gets its row here too.

What is asked of one program's own ops stands on that program's screen: policies on the screen of whichever program
fills the `ownership` role (policies-view, where ownership does), invites and what is done as a person without asking
them on that of the `identity` role (members-view, where identity does). Each puts its own row in the account menu, and
links to them stand here after the sections (`state::ways`), out of the reach of the arrow keys, which pick a section
and would throw a person onto another screen. The routes `policies`, `approvals` and `invites`, which menus and messages
of before hold, go on there (`Settings::lead_on`). Those sections keep their place among the others though they have no
pane, since a view that is open through an update reads its section back by that place.

Account also shows whom the reader blocks (`Find`, `BlockedBy`), and to an account that runs the
network (one that ownership's `GroupWith` finds among its owners) the way to what was reported (`messaging_trait::link::REPORTS`), a
screen of whichever program keeps what is said. A person deletes their own account there: one `RevokeMany` names the agents
they manage that still stand, the computers' accounts they manage, whose votes they cast, then the
person. The dialog says how many of each and takes it only once their name is typed.

How many of an account's keys must agree before an older one goes is the rule of the program that keeps the accounts,
and the role doesn't say it. So Remove stands beside every key but the last. Where the key is older than this device's
and the account has three or more, the question says that another device may have to ask for it too, and after the
press the account is read again and the page says what came of it: that the key is gone, or that it waits
(`queries::still_holds`).

Notifications frames the screen of whichever program tells accounts what concerns them (the `notifications`
role), since what rings an account is that program's to offer and to keep. attribution's is
`attribution-view`: a switch for each program that has told somebody aloud, and three steps for messages.

My agents lists no computer's account (identity's `Sort`), since Nodes shows those. It opens the agent
picked beside the list, or under its own row where the window has no room for both
(`has_room_beside`), so a press always shows what it opened. One just made is not in the list yet, and
until it is its own steps stay in place of another agent.

To add somebody an agent will answer, the page looks up the name or number as the person types. Editing it drops
the previous lookup. Clearing the field clears its error too. Add waits while the person composes a character or a
lookup is out. The answer enables Add for that text and never sends an op. Add sends to the program the
page already follows for identity, without a read between the press and the app asking to sign.

Of the presses on whom an agent answers, the one that was made turns and the others wait
(`Answering::asked`). A choice on its way stands as picked, and one that landed is what the agent has from
then on, with no reading of it in between; one refused gives way to what is read again.

What is typed, sent and refused is the seated account's (`view::Whose`): it waits while the session
tells no account, and goes with another account or network. Each form holds its own write, so a write
whose form is gone lands nowhere, and an op is offered again only once it is known not to have run
(`Host::ended`).

An edit sends what it changed and never the list it started from, so what changed elsewhere
meanwhile stands. Each is a change of identity's `SetAccount`: whom an agent answers `One` party at a time, a person
named for one that answers anyone `NarrowedTo` them, `Whole` where Only me or Anyone was picked anew, a picture by
itself. A name, the reader's own or an agent's, saved as it was opened sends nothing.

The agent's actions and short forms fit their contents. Who it answers uses `design::changing_sheet`
so the choices stay in place when the list of people appears or goes away.
