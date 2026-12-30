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
  there, whom it answers and what its owner lets it do (`DoesThere`), so what running it there lets it do
  beside that, which is `Mine::refuses`, and what the computer itself cannot do (`Machine`), which is `Mine::computer_lacks`: it told why it cannot (`Mine::cannot`, halo's
  `Lacks`), or its `halo-node.toml` narrows it.

`computers` (`src/computer.rs`) answers the reader's own computers and those that ask to be theirs. A computer
holds every program halo lists there (`Does`), in the words its code states (`Program::ON_A_COMPUTER`), and each
program one placement: whether it stands, what it may do there and whom it answers (`Slot`). What a program does
once it is switched on is halo's to say (`Does.placing`), so a page can tell it beside the switch.

`WorksFor`, which a program's code states, decides how it is put on a computer, there and in Software alike (`Put`):

- one that works for `Named` accounts answers its owner alone at first. Its switch stands on every computer's page;
- one that works for the `Network` is placed for everyone, and the network is asked for its work;
- one that is `Unasked` reads no terms, so nothing here says whom it answers.

The last two have no switch: `Computers::others` names them with how many computers run each, and a page shows one
on a computer only where it stands.

Two things are the network's to say, and go in one act with what the owner does, so that they are asked with one
card and neither stands without the other (`in_one_act`):

- whether a computer gets the work that names none (halo's `SendWork`). It is asked for as a computer or a program
  there is opened to everyone. Until the network agreed, `Computer::unsent` holds the programs that answer everyone
  there and get no such work, with the vote on it where one is open; `ask_for_work` asks again;
- whether a program may ask for a power its new code needs and halo's row of it lacks. halo hands that to nobody, so
  `computers` reads it off the code, asks the owner for it with the rest (`Does::asks`), and holds it as `waits` once
  they said yes. halo takes that vote only when the owner of every computer that runs the program said yes, which
  `Asks::for_the_vote` minds.

`Says` is how the reader has the network agree: their votes pass a motion alone (`Votes`), the voters are asked
(`Asks`, valset's `Ask`), or nobody can be, as where every validator votes with its node's own key. A vote for powers
goes along only in the first case, since Software asks for it with the rest of an update.

`switch_on` places a program, `lets` lets it do what it asks for, `answer` changes whom it answers, sending only what
differs, `open_to_everyone` opens a whole computer or closes it, and `switch_off` takes a program off. A program
that gains an account is placed anew with that account named, since that card says what the account may have done
there; one that loses an account has its terms changed, which asks nothing. None of these reads anything first: a
press lets the app ask its person for a few seconds only, and what a slow computer reads in between would spend it.
`limit_use` sets how much of the computer the network may use, whole (`LimitUse`), of what it can be held to
(`Limits`, from `Lent`). `take` claims a computer that asks, `turn_away` takes it off the list instead, and
`take_out` takes one of the owner's out of the network whole (`TakeOut`), with the node on it (`Computer::node`).
Each answers what was not kept as `Undone`, as `send` does below.

`seen` (`src/seen.rs`) answers any one computer as anybody may read it, by its halo's key or its node's: the keys halo
lists it by (`listed`: the one asked, and the other where both said that they are one computer's, `Beside`), with
the owner of each, and every program that stands there (`Does`), by the words its code states, with the accounts
it answers and why it does not run. What an owner lets it do is not among it: that is for `computers`.

halo's `lacks` says what a computer cannot do and also what it does in part, without which a program runs. So both
reads hold it against what the computer can do (`Machine`): `Able::No` is the first, `Able::Partly` the second.

`door` answers where a halo answers this app and which halo that is: the one at the address the app
reaches the network by, or the one this computer runs for it, its node's or the app's (`HaloAt`). A
halo has a key of its own, which is not its node's (`chain.status`), so a view names "this app's
node" by comparing with `Door::halo` alone. The first may wait until that halo is listed, so a view
asks it in a slot of its own; the second is answered at once.

`send` does what the reader pressed. `Press::Run` is the owner's `Place`, as `switch_on` sends it, and `Press::Stop`
their `Unplace`. What was not kept it answers as `vote` does (`vote_view::Undone`), so its caller tells what the
reader declined on the app's card from what was refused.

An app that asks for a grant halo learned after this page was built is listed with the grants the page
can name, and is neither allowed nor run from here: nobody can agree to what is not said to them.

A node of the reader's is called by the fingerprint of its key (`called`), the name the app's own card asks about
it by and Nodes shows on its page, so whoever is asked can tell which computer it is. Anybody else's, which no card
asks about, is called by its key as Nodes shortens it. Each node's button names its node by ear, since a reader with
two hears the same verb twice, and the name stands over the button too. Only the node an app runs on is not named
again over the press that stops it there where the reader has no other: the line that says where the app runs does.

The app's card for that `Place` names the app, whom it answers and what it may do there, so nothing asks to allow it
apart from that; the section says over the button what will be asked, as connect-view does. `yes_where_it_runs`
answers the same op for each computer of the reader's that runs the app already, for a vote that has it do more
there. Where the computer itself cannot do
what the app needs, which no op changes, there is no button: the section says what the computer told of why, or,
where it told nothing, what to add to its `halo-node.toml`.

`unvoted` answers the row of a program of whose code the vote has yet to say something, and nothing where
it said all: `Row::asks` says what that is in plain words. `Row::lacks` holds the votes that add what halo's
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
