# hosting-view

The part of an app that runs on a node, for a view that offers it, as Software does: what it asks for there, where it runs, and running it on a node of the reader's or stopping it.

`read` asks halo, for one program:

- its grants row (`Grants`) and what a node's owner may add (`Optional`), beside what the code it
  runs states (`Program::REQUIRES`, its `ducktape.requires` section, read with `blob.section`). A
  founding seeds a row for every program it offers; a network founded before the code stated it has
  no row, or one that lacks something. The section shows the row as it is once completed, the programs it
  writes to beside its own (`Hosted::targets`) among what it asks for, and where
  there is no row yet offers no node to run it on. What is missing, and the votes that add it, are the
  view's to show from `unvoted`, and `Row::standing` says how those votes stand: how many are in, and
  whether the reader's are. A program with neither a row nor a statement has no part on a node, and
  `read` answers `None`;
- the nodes it runs on (`SlotsOf`), and for each node the reader owns (`NodesOf`) whether it runs
  there (`SlotOf`), who may call it there (`Terms`), what its owner has not said yes to (`May`, and
  `Hosting` for what only speaks to the network), which is `Mine::refuses`, and what the computer itself
  cannot do (`Machine`), which is `Mine::computer_lacks`: it told why it cannot (`Mine::cannot`, halo's
  `Lacks`), or its `halo-node.toml` narrows it.

`computers` (`src/computer.rs`) answers an account's own computers and those that ask to be its: what
runs on each, for whom, and what each could run. Which programs that is comes from halo's `GrantsOf`
rows that the roster still runs, and their words from each one's code
(`Program::ON_A_COMPUTER`). One that states a switch has it on each computer, and what
it does there, for whom and why it cannot is halo's to say (`Does`); any other is `AtWork`, with how many
computers run it now (`SlotsOf`).
Each says what it asks for there and has no yes to, and what its owner lets it do (`Does::asks` and `may`, and
`May` for a program with no switch): `lets` says yes to the first and `takes_back` ends the second, both halo's
`AllowProgram`. What a program's code needs over a computer and halo's rows do not let it ask for, as after an
update, halo hands to nobody and so tells no owner of. `computers` reads that off the code, asks the owner for it
with the rest, and once they said yes holds it as `waits`: the network has yet to let the program ask. Where
each other computer that runs the program has its owner's yes too, `Asks::for_the_vote` names it.
Where the reader's votes pass a motion alone, which the view knows and hands in, `lets`
and `switch_on` cast that vote in the same act as the yes, and as one vote with the placement where that is the vote's too,
so a network of one person asks once. Else the yes stands
by itself and Software offers the vote. A computer where the program stands idle is not among those read
(`SlotsOf`): halo then leaves out what the vote carries, the yes stands all the same, and what the press says is
halo's own answer, which names whom to ask. A halo older than a yes for each program has nowhere to keep one said ahead
of the vote, so nothing of this is asked there, nor where the code asks for what this build cannot name.
Nor is what only the owner's own placement has, where somebody else placed the slot (`PlacedSlot`): halo leaves it
out of `Does` in the same way, since the yes would end that slot or never be let.
`Does::would_answer` says whom a program that is off answers once it is switched on, for the view to say beside the
switch, and `switch_on` does that: everyone by the vote (below), else with the yes and one `PlaceFor` as one act
(`in_one_act`) for all the owner's agents and whom they
lend their computers to where the vote lets the program answer them (`Does::for_owners`), else for the accounts
named alone. Neither it nor `lets` reads anything first: a press lets the app ask its person for a few seconds only,
and what a slow computer reads in between would spend it. `Computer::network_places` is whether the network may run programs there too, which
`let_network_place` switches (`Attach`), and `Computer::limits` how much of the computer the network may use and
the most it can be held to (`Lent`), which `limit_use` sets whole (`LimitUse`). `answer` changes whom a slot
answers, and whom the owner's computers are lent to (`LendTo`), sending only what differs; `switch_off` takes a
slot away, `take` claims a computer that asks and `turn_away` takes it off the list instead. `take_out` takes
one of the owner's out of the network whole (halo's `TakeOut`), with the node on it (`Computer::node`). Each
answers what was not kept as `Undone`, as `send` does below. A computer that has just come runs nothing until
its owner switched something on.

`seen` (`src/seen.rs`) answers any one computer as anybody may read it, by its halo's key or its node's: the keys halo
lists it by (`listed`: the one asked, and the other where both said that they are one computer's, `Beside`), with
the owner of each, and every program that stands there (`Does`), by the words its code states, with the accounts
it answers, those the owner lends the computer to (`LentTo`) among them, and why it does not run. What an owner
allows is not among it: that is for `computers`.

halo's `lacks` says what a computer cannot do and also what it does in part, without which a program runs. So both
reads hold it against what the computer can do (`Machine`): `Able::No` is the first, `Able::Partly` the second.

`door` answers where a halo answers this app and which halo that is: the one at the address the app
reaches the network by, or the one this computer runs for it, its node's or the app's (`HaloAt`). A
halo has a key of its own, which is not its node's (`chain.status`), so a view names "this app's
node" by comparing with `Door::halo` alone. The first may wait until that halo is listed, so a view
asks it in a slot of its own; the second is answered at once.

`send` does what the reader pressed. `Press::Run` places it. Where a vote may place it there and the reader's voices alone pass one
(valset `Voices`, `Waiting`), it goes as valset `Vote(Role { halo, PlaceOn })`, as a founding places,
so any account may call it. Otherwise the owner places it: with `PlaceFor` for themselves, all their agents and
whom they lend to, where the vote has the app work for owners (halo `ForOwners`), and else with their own
`PlaceOn`, which only they may call, until the vote opens it. `Press::Stop` is the
owner's `Unplace`. What was not kept it answers as `vote` does (`vote_view::Undone`), so its caller tells
what the reader declined on the app's card from what was refused.

A vote may place an app on a node that lets the chain place on it, where the app would be handed nothing that only
the owner's own placement has (`takes_a_vote`): halo refuses any other. `switch_on` casts the same vote in place of
its `PlaceFor` (`Does::takes_a_vote`), so a press in Nodes and one in Software open the app to the same people.
What the app asks for and has only where the owner placed it (`Does::asks_its_owner_alone`) it does without there,
until `answer` keeps it to the owner's own accounts: the slot is theirs from that `PlaceFor` on.

An app whose grants hold the shell (workspace) is never started from here, whatever the reader's
node takes: a slot placed by the vote answers every caller, and one that runs any command would hand
the computer to everyone. The section says so in place of the button; stopping it stays.

An app that asks for a grant halo learned after this page was built is listed with the grants the page
can name, and is neither allowed nor run from here: nobody can agree to what is not said to them.

A node of the reader's is called by the fingerprint of its key (`called`), the name the app's own card asks about
it by and Nodes shows on its page, so whoever is asked can tell which computer it is. Anybody else's, which no card
asks about, is called by its key as Nodes shortens it. Each node's button names its node by ear, since a reader with
two hears the same verb twice, and the name stands over the button too. Only the node an app runs on is not named
again over the press that stops it there where the reader has no other: the line that says where the app runs does.

On a node whose owner has not said yes to all the app asks for there, `Press::Run` sends that yes and the place
as one act (`in_one_act`): `AllowProgram` names this app and those powers, and the app shows the owner one card for
both, of which neither stands without the other. `yes_where_it_runs` answers the same yes for each computer
of the reader's that runs the app, for a vote that has it do more there. A halo
from before it kept a yes for each program is sent `ChangeAllowed`, which lets every program on that node.
The section says over the button what will be asked, as connect-view does. Where the computer itself cannot do
what the app needs, which no op changes, there is no button: the section says what the computer told of why, or,
where it told nothing, what to add to its `halo-node.toml`.

`unvoted` answers the row of a program of whose code the vote has yet to say something, and nothing where
it said all: `Row::asks` says what that is in plain words. `Row::undecided` holds the vote that has it work for
each computer's owner and all their agents (halo `ForOwners`), where its code states a switch and
the network has not ruled; its work never waits on that one. `Row::lacks` holds the votes that add what halo's
row lacks of what the code states: halo `ChangeGrants` for what it needs, on which its work waits
(`Row::lacks_a_need`), and `ChangeOptional` for what it does its work without (`Row::offers`), each only where
something is missing, and naming what is missing alone: what another vote adds
to the row meanwhile stays. A halo older than those two is sent `Grants` and `Optional` instead, the
row whole as it then stands, since a vote passes whatever it carries and halo refuses what it cannot
read: `program.describe` says which of them the halo that runs reads, and nothing else about its age is
asked. So a network
founded without the row gets it whole, one whose row is from before the code needed a grant gets that
grant, and one voted while the other still waited is sent on the next try. `allow` sends them one by one
and answers the votes still being counted, for Nodes, whose page asks no one since halo fills a role. A
halo older than `Optional` keeps no such grants, so none is missing there. software-view asks for them as
parts of the vote that brings the code, and asks the same of the code that runs already, since no Set
completes a row. `vote` sends one and `allow` several, beside the motions the
page read (`Waits`, vote-view): one that waits there is joined, any other opened. `Row::votes` is what
a view may send of both: all, or none
where one grant among them is unknown to the build, for which `Row::unnamed` gives the words. A view
that shows what a running program's grants let a person do reads `row` (what halo keeps, and what
the code states and halo lacks) and
asks for the missing part from there, as Network settings does for egress's `http`.
