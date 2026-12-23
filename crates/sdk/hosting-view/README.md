# hosting-view

The part of an app that runs on a node, for a view that offers it, as Apps does: what it asks for there, where it runs, and running it on a node of the reader's or stopping it.

`read` asks halo, for one program:

- its grants row (`Grants`) and what a node's owner may add (`Optional`), beside what the code it
  runs states (`Program::REQUIRES`, its `ducktape.requires` section, read with `blob.section`). A
  founding seeds a row for every program it offers; a network founded before the code stated it has
  no row, or one that lacks something. The section shows the row as it is once completed, and where
  there is no row yet offers no node to run it on. What is missing, and the votes that add it, are the
  view's to show from `lacks`. A program with neither a row nor a statement has no part on a node, and
  `read` answers `None`;
- the nodes it runs on (`SlotsOf`), and for each node the reader owns (`NodesOf`) whether it runs
  there (`SlotOf`), who may call it there (`Terms`) and which grants the node does not take
  (`Hosting`).

`send` does what the reader pressed. `Press::Run` places it. Where the node lets the chain place on it and the reader's voices alone pass a vote
(valset `Voices`, `Motions`), it goes as valset `Vote(Role { halo, PlaceOn })`, as a founding places,
so anyone may call it. Otherwise it goes as the owner's own `PlaceOn`, and halo's rule for an owner's
placement holds: only the owner may call it there, until the vote opens it. `Press::Stop` is the
owner's `Unplace`.

An app whose grants hold the shell (workspace) is never started from here, whatever the reader's
node takes: a slot placed by the vote answers every caller, and one that runs any command would hand
the computer to everyone. The section says so in place of the button; stopping it stays.

An app that asks for a grant halo learned after this page was built is listed with the grants the page
can name, and is neither allowed nor run from here: nobody can agree to what is not said to them.

A node that does not take a grant the app needs gets no button: the section names what it does not
take, which its owner's `Allow` changes.

`lacks` answers the row of a program whose code asks for more on a node than this network allows it
there, and nothing where none is missing: `Row::asks` says what is missing in plain words, and
`Row::lacks` holds the votes that add it, halo `Grants` and `Optional`, each only where halo's row
lacks something the code states, with what is missing added to what the row held. So a network
founded without the row gets it whole, one whose row is from before the code needed a grant gets that
grant, and one voted while the other still waited is sent on the next try. A halo older than
`Optional` keeps no such grants, so none is missing there. apps-view sends the votes before the
change that adds an app and in the frame of an update, and asks the same of the code that runs
already, since no Set completes a row. `Row::votes` is what a view may send of them: all, or none
where one grant among them is unknown to the build, for which `Row::unnamed` gives the words. A view
that shows what a running program's grants let a person do reads `row` (what halo keeps, and what
the code states and halo lacks) and
votes the missing part from there, as Nodes does for egress's `http`.
