# settings-view

What every view shares is in [Writing a view](../../sdk/view/README.md). Its routes are `account`,
`agents`, `policies` and `invites`, each the section of that name (`Section::of_slug`).

Account also shows whom the reader blocks (identity's `Blocked`), and to an account that runs the
network (identity's `Operators`) how many reports nobody settled (conversations' `NewReports`)
with the way to them. A person deletes their own account there: one `RevokeMany` names the agents
they manage that still stand, then the person, and the dialog takes it only once their name is typed.
