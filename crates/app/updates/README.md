# updates

Whether changes to what a network runs, sent together, are scheduled together.

The Updates page (crates/app/updates-view, which rides this program) sends a set of apps as one
`$bulk`, which core keeps whole or not at all: one refused step undoes the rest. A change the
validators vote is a step that does not refuse, though. valset counts the vote and takes the refusal
of the op it passed (crates/system/valset), so where programs refuses one change of the set, the
others would stay scheduled without it.

`Whole` closes that. As the last step of the bulk it names every change the frame schedules or
cancels, by block, name and code, and reads programs `Scheduled` as those steps left it:

- all of them stand scheduled, or none does: it applies and writes nothing. None stands where every
  vote of the frame is still being counted, and once a set is cancelled whole;
- only some of them do: it refuses, naming the smaller part (those that stand, or those that do not),
  and core undoes the frame.

Only some stand where programs refused a change, and also where one vote of the frame passes while
another is still being counted. `Whole` reads what is scheduled, never the votes, so it cannot tell
the two apart and refuses both. Whoever sends the frame reads the votes (valset `Motions`) and puts
together only changes that will all pass or all still be counted, as the Updates page does. Why
programs refused a change is in its own step's receipt, which the refused frame keeps: the page reads
it there (crates/sdk/vote-view).

`Scheduled` answers which of the changes asked stand, for a reader about to send them.

Anyone calls both. The program keeps nothing and asks only programs, so a network of any age adds it
without replacing what it runs.
