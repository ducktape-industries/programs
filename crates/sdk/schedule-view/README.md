# schedule-view

What a view asks before it changes what a network runs: whose a name is to change, what the node offers
to add, which roles are filled, which protocol the network runs, and the votes that wait. Software
(crates/app/software-view) reads all of it; other pages read the parts they show.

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
`Waiting` is asked `Ballots`, which tells every kind of vote that valset knows. `cast` sends one vote by
the reader's key, for the pages that place things on computers, and answers how it stands or why it did
not land (vote-view).

`offered` reads the connected node's whole catalog (`chain.catalog`), a page at a time, and `adds`
is the change that adds an app as the catalog offers it: an app that takes a role is `Publish`ed with
it, a view-only app `SetView`, the rest `Set`.

A network may fill a role with a program of its own, and that stays: `takes` names only the roles of
an app that no program fills (`roles` reads who fills each), since programs gives a published role to
whom it was published for, over whoever filled it. `lacks` says whether an app that needs another has
to bring it: a need for an app that fills roles is met by whichever programs fill them.

A network runs several ops as one, whole or not at all, from protocol `abi::version::Version::Bulk`:
`protocol` reads the versions a network recorded from valset (`ProtocolStart`, `Upgrades`), and
`Protocol::bulks` says it of one height.
