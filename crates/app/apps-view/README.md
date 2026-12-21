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
- by the reader's account, as programs `ScheduleOverIn` 60 blocks out (`programs::NOTICE`), where
  the app fills no role and the reader holds its name, or the namespace a new name falls under, or
  nobody holds that namespace, so the reader's change claims it (programs `Owner`, then `Namespace`; a
  group holder is asked of ownership `InGroup`, a key holder of identity `OfKey`);
- else by the validators' vote, as valset `Vote(Role { programs, ScheduleOverIn })` one block out,
  where the reader's key has a voice (valset `Voices`);
- else not at all: the page says whose it is to add.

If a role vote is still gathering votes, the operation was refused or its result cannot be
confirmed, the page says so and stops before scheduling the next app.

A holder read the node refuses (a programs without `Namespace`) shows under Adding, not over the
shelf.

## Updates

Where the network runs the release program, the page also shows what release holds for what runs:
each subject's newest arrival (release `Latest`) whose code is not the live code (programs
`Roster`) marks its app Update, Updating, Update ready, Update failed, Update refused or In review,
and the picked app says which release it is, its note and where it stands. Which update is newer
is release's to know, since it takes only a followed channel's newest release, and so is whether
it breaks what runs: release compares the two codes' interfaces and holds a breaking one for
review (its README). The view decides neither.

Update all sends release `GoLatest` a page of subjects at a time until it answers no next subject.
release says go to each newest arrival that waits for one and whose go the reader may give, and
passes over the rest, so an update held for review stays with the agent its channel rings. The
button shows when one update waits for the reader's go, as release's `Latest` answers asked with
the reader's account (`waits_for_go`, `gives_go`); who gives a go is release's rule, not the view's.
Otherwise the page says whose updates they are. On a network that runs no release program (one that publishes its
own code, like the network its programs are built on) the page reads no updates and shows none.

A role app is `Publish`ed with its roles, a view-only app `SetView`, the rest `Set`. The view
ships alone (no `rides`): the founding lists it under `[[views]]` as `ducktape-industries/apps`, and the catalog offers
it as a view.
