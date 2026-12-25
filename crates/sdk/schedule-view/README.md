# schedule-view

How a view changes what a network runs, for the pages that do it: Apps (apps-view), which adds an app,
updates what runs and takes a change back, and Network settings (network-view), which votes the core
and takes back any change. Whose a name is to change, and sending changes that way.

`whose` asks programs `Owner` for the name's holder, then `Namespace` for a free name's namespace:

- the reader's, where the reader's account holds the name (a group holder is asked of ownership
  `InGroup`), or nobody holds the name or its namespace, so the reader's change claims it; a change
  that publishes roles is never the reader's. programs answers the account of a key that holds a
  name, so a key it still answers has none and is nobody's: whom the key acts as now holds nothing
  by it. Nor is a program the reader holds while it may put new code under every name that runs
  (programs `MayUpdate` of the account identity `OfProgram` names), which programs leaves to the vote;
- else the validators' vote's, where the reader's key has a voice (valset `Voices`, read by
  `voices`);
- else neither (`NotYours`); and a free name without a namespace only at founding (`AtFounding`),
  since programs refuses a new id that names no owner, by vote too.

`holds_name` says only whether the reader holds a name, for a page that sends that program's own ops
rather than changing its code. `known` turns the refusal of a program older than a question into none.

`motions` reads every vote that waits for more voices, a page at a time (valset `Waiting`), with how
many one needs and the `Waits` a vote is cast beside: a page keeps them with the list it shows, and
each vote it sends joins the motion that waited there or opens it (vote-view). A valset from before
`Waiting` is asked `Ballots`, which tells every kind of vote that valset knows, so the Apps page opens
on a network that has yet to update it.

`offered` reads the connected node's whole catalog (`chain.catalog`), a page at a time, and `adds`
is the change that adds an app as the catalog offers it: an app that takes a role is `Publish`ed with
it, a view-only app `SetView`, the rest `Set`.

A network may fill a role with a program of its own, and that stays: `takes` names only the roles of
an app that no program fills (`roles` reads who fills each), since programs gives a published role to
whom it was published for, over whoever filled it. `lacks` says whether an app that needs another has
to bring it: a need for an app that fills roles is met by whichever programs fill them.

`send` sends one programs op by the reader's account, or as the reader's vote for
`Role { programs, op }`, and answers how the vote stands or why the op did not land (vote-view). Which block a change lands
at is the caller's.

Several ops go out by `send_as_one`, one `op.bulk` the person confirms once and the network takes
whole or not at all: the changes, the votes the caller sends with them (what an update newly needs
halo to allow), and the steps that follow. `send_whole` does the same for steps that are no change
to what runs, each the reader's own op or their vote (`Step`), and `cast` sends one vote alone. A
vote is taken as a step once valset counts it, even where programs then refuses the change it passed
(vote-view), so the caller gives the steps that follow the ops, of which the last ends the bulk and
refuses it then (crates/app/updates `Whole`). A set that was not kept answers `Undone`: the frame's
refusal, and each change or vote not taken, by its place in the set, with its own reason. A network
runs a bulk from protocol `abi::version::Version::Bulk`; `protocol` reads the versions a network
recorded from valset (`ProtocolStart`, `Upgrades`), and `Protocol::bulks` says it of one height.
