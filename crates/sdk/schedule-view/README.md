# schedule-view

What a view asks before it changes what a network runs: whose a name is to change, what the node offers
to add, which roles are filled, which protocol the network runs, and the votes that wait. Software
(crates/app/software-view) reads all of it; other pages read the parts they show.

`held` says how programs judges what an account sends about a name, and is the one place where a view
works that out: Explorer asks it for every name, and `whose` measures one reader against it. Its
`holder` is the one the programs role names (`Names`), who also takes back a change to the name that an account made. Its
`changer` is whose word changes what runs under it: the holder's, and the validators' vote's alone in
three cases: the program fills a role that sends as other accounts (`the_votes_alone`); it may
itself put new code under every name that runs (`MayUpdate` of the program's own account); or its holder is a
key. The account of a key that holds a name is answered in the key's place, so a key that is
still answered has none and is nobody's: whom the key acts as now holds nothing by it.

`whose` is measured against `held`, and for a free name against who may make names in its namespace
(`UnderName::makes_names`):

- the reader's, where the name is the reader's account's to change (a group is asked of the ownership
  role, `GroupWith`), or nobody holds the name or its namespace, so the reader's change claims it; a change
  that publishes roles is never the reader's;
- else the validators' vote's, where the reader votes for a validator (the validators' role's `Voters`, read by
  `voices`);
- else neither (`NotYours`); and a free name without a namespace only at founding (`AtFounding`),
  since programs refuses a new id that names no owner, by vote too.

`holds_name` says only whether the reader holds a name, for a page that sends that program's own ops
rather than changing its code.

`motions` reads every vote that waits for more voices (vote-view `open::counted`), with how
many one needs and the `Waits` a vote is cast beside: a page keeps them with the list it shows, and
each vote it sends joins the motion that waited there or opens it (vote-view). `cast` sends one vote by
the reader's key, for the pages that place things on computers, and answers how it stands or why it did
not land (vote-view).

`offered` reads the connected node's whole catalog (`chain.ask` for `catalog`), a page at a time, and `adds`
is the change that adds an app as the catalog offers it: an app that takes a role is `Publish`ed with
it, a view-only app `SetView`, the rest `Set`.

A network may fill a role with a program of its own, and that stays: `takes` names only the roles of
an app that no program fills (`roles` reads who fills each), since programs gives a published role to
whom it was published for, over whoever filled it. `lacks` says whether an app that needs another has
to bring it: a need for an app that fills roles is met by whichever programs fill them.

`rules` reads the chain's tip, then the protocol version the validators' role says the network runs last
(`Settings` as of the end of time) and, while that one is still to begin, the one before it. Which rules are in
force changes as a block passes and writes nothing, so a height from elsewhere names the wrong ones on a network
whose rules began in between: a page asks the role as a standing question, which is answered again only once a
block writes what it read. Read in this order they hold every version from the one that runs at the tip on, since
each was taken before it began. `Rules::in_force` therefore takes no height and answers an `InForce`, which nothing else can make:
what goes by the rules of now holds one, and a height or a version read elsewhere does not fit there. A
page that also says times takes its clock from here (`Rules::clock`), so the two cannot disagree. A block
to come has a type of its own (`Rules::by`, `ByThen`), and `Rules::decided` is the newest decision, begun
or not. `Rules::settings` is the role's whole answer it was read from, for a page that shows more of it. `Rules::next_begin` names the block it is still to begin at: read them again as it passes.
