# hosting-view

The part of an app that runs on a node, for a view that offers it, as Software does: what it asks for there, where it runs, and running it on a node of the reader's or stopping it.

`read` asks halo, for one program:

- its grants row (`Grants`) and what a node's owner may add (`Optional`), beside what the code it
  runs states (`Program::REQUIRES`, its `ducktape.requires` section, read with `blob.section`). A
  founding seeds a row for every program it offers; a network founded before the code stated it has
  no row, or one that lacks something. The section shows the row as it is once completed, and where
  there is no row yet offers no node to run it on. What is missing, and the votes that add it, are the
  view's to show from `unvoted`, and `Row::standing` says how those votes stand: how many are in, and
  whether the reader's are. A program with neither a row nor a statement has no part on a node, and
  `read` answers `None`;
- the nodes it runs on (`SlotsOf`), and for each node the reader owns (`NodesOf`) whether it runs
  there (`SlotOf`), who may call it there (`Terms`) and which grants the node does not take
  (`Hosting`), each of those told apart: switched off by its owner on the network, or not accepted
  by the computer itself (`Mine::computer_lacks`), which told why it cannot (`Mine::cannot`, halo's
  `Lacks`) or whose `halo-node.toml` narrows it.

`computers` (`src/computer.rs`) answers an account's own computers and those that ask to be its: what
runs on each, for whom, and what each could run. Which programs that is comes from halo's `GrantsOf`
rows that the roster still runs, and their words from each one's code
(`Program::ON_A_COMPUTER`). One that states a switch has it on each computer, and what
it does there, for whom and why it cannot is halo's to say (`Does`); any other is `AtWork`, with how many
computers run it now (`SlotsOf`).
`switch_on` sends one `PlaceFor`, which allows what the program needs as it places it: for all the
owner's agents and whom they lend their computers to where the vote lets the program answer them
(`Does::for_owners`), else for the accounts named alone. `Computer::rules` is what the owner allows
there whatever program asks, read from `Hosting`, and `set_rule` switches each: `Attach`, and `ChangeAllowed` of
the shell. `answer` changes whom a slot answers, and
whom the owner's computers are lent to (`LendTo`), sending only what differs; `switch_off` takes a slot
away, `take` claims a computer that asks and `turn_away` takes it off the list instead. `take_out` takes one
of the owner's out of the network whole (halo's `TakeOut`), with the node on it (`Computer::node`). `starts`
says what the vote has start by itself on a computer that comes to the reader by a line, in each program's
own words, for a page to say before that happens; `Asking::starts` says of one that asks whether it does.

`door` answers where a halo answers this app and which halo that is: the one at the address the app
reaches the network by, or the one this computer runs for it, its node's or the app's (`HaloAt`). A
halo has a key of its own, which is not its node's (`chain.status`), so a view names "this app's
node" by comparing with `Door::halo` alone. The first may wait until that halo is listed, so a view
asks it in a slot of its own; the second is answered at once.

`send` does what the reader pressed. `Press::Run` places it. Where the node lets the chain place on it and the reader's voices alone pass a vote
(valset `Voices`, `Waiting`), it goes as valset `Vote(Role { halo, PlaceOn })`, as a founding places,
so any account may call it. Otherwise it goes as the owner's own `PlaceOn`, and halo's rule for an owner's
placement holds: only the owner may call it there, until the vote opens it. `Press::Stop` is the
owner's `Unplace`.

An app whose grants hold the shell (workspace) is never started from here, whatever the reader's
node takes: a slot placed by the vote answers every caller, and one that runs any command would hand
the computer to everyone. The section says so in place of the button; stopping it stays.

An app that asks for a grant halo learned after this page was built is listed with the grants the page
can name, and is neither allowed nor run from here: nobody can agree to what is not said to them.

Each node's button names its node by ear, since a reader with two hears the same verb twice.

On a node whose owner has not allowed a grant the app needs, `Press::Run` sends the owner's
`ChangeAllowed` first, which switches on what the app needs and nothing else, for every app on that node.
A halo that does not read it is sent `Allow` with all the node allows and what the app needs.
The section says so over the button, as connect-view does. Where the computer itself does not accept the
grant, which no op changes, there is no button: the section says what the computer told of why, or, where
it told nothing, what to add to its `halo-node.toml`.

`unvoted` answers the row of a program of whose code the vote has yet to say something, and nothing where
it said all: `Row::asks` says what that is in plain words. `Row::undecided` holds the vote that has it work for
owners and start by itself on the computers people add (halo `ForOwners`), where its code states a switch and
the network has not ruled; its work never waits on that one. `Row::lacks` is what it does wait on, and holds the
votes that add it, halo `ChangeGrants` and `ChangeOptional`, each only where
halo's row lacks something the code states, and naming what is missing alone: what another vote adds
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
