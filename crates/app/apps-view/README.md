# apps-view

The Apps page: the first-party apps the connected node's catalog offers (`chain.catalog`), beside
what this network runs now (programs `Roster`) and what is about to land (programs `Scheduled`).
On a desktop the shelf (search, a Running / To add filter, the apps grouped) sits beside the picked
app; on a phone the shelf is a page and each app opens one of its own.

Adding an app adds it with each need it names that does not run yet, in catalog order. The view
first asks the host to put their code, as the catalog offered it, from the node's archive
(`op.catalog_put`, answered once the blobs program holds it), then schedules each name:

- not after founding, where nobody holds the name and it has no namespace: programs refuses a new
  id that names no owner, by vote too;
- by the reader's account, as programs `ScheduleOverIn` 60 blocks out (`programs_contract::NOTICE`), where
  the app fills no role and the reader holds its name, or the namespace a new name falls under, or
  nobody holds that namespace, so the reader's change claims it (programs `Owner`, then `Namespace`; a
  group holder is asked of ownership `InGroup`, and a key programs still answers holds nothing);
- else by the validators' vote, as valset `Vote(Role { programs, ScheduleOverIn })` one block out,
  where the reader's key has a voice (valset `Voices`);
- else not at all: the page says whose it is to add.

Each name the page would add stands beside the code ID it would run, before anything is sent. An app
that runs already is updated from the Updates page (crates/app/updates-view/README.md).

If a role vote is still gathering votes, the operation was refused or its result cannot be
confirmed, the page says so and stops before scheduling the next app.

## An app's part on a node

An app whose code runs partly on nodes states what it asks for there (`Program::REQUIRES`, packed as
`ducktape.requires`). The picked app shows that in plain words, where it runs, and one button for
each node of the reader's that takes it (`crates/sdk/hosting-view`). A running app halo has a grants
row for and that runs on no node reads "Needs a node" on the shelf. A founding seeds halo's grants
for every app its catalog offers. On a network founded before that the row is missing, so adding the
app first sends halo's `Grants` and `Optional` to the validators' vote, read from the code just put,
and only then schedules the app. An app that runs already with no row, or with one that lacks what
its code states, says so, and a reader who votes allows it there with one button.

A holder read the node refuses (a programs without `Namespace`) shows under Adding, not over the
shelf.

A role app is `Publish`ed with its roles, a view-only app `SetView`, the rest `Set`. The view
ships alone (no `rides`): the founding lists it under `[[views]]` as `ducktape-industries/apps`, and the catalog offers
it as a view.
