# updates

Whether changes to what a network runs, sent together, are scheduled together.

The Apps page (crates/app/apps-view, which rides this program) sends a set of apps as one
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

Only some stand where one of the set waits already with the same code for another block, as after
someone else updated it a moment before. programs takes the very same change sent again as done and
leaves it at the block it was first given (crates/system/programs), so no step refused anything, and
the set would not land at the one block it was judged for. `Whole` reads that change in the same rows
and says who scheduled it and for which block.

Only some stand, too, where programs refused a change, and where one vote of the frame passes while
another is still being counted. `Whole` reads what is scheduled, never the votes, so it cannot tell
these two apart, and says both. Whoever sends the frame reads the votes (valset `Waiting`) and puts
together only changes that will all pass or all still be counted, as the Apps page does. Why
programs refused a change is in its own step's receipt, which the refused frame keeps: the page reads
it there (crates/sdk/vote-view).

An agent sends no `$bulk`: its `network_call` carries one op to one program. It asks a person for the
changes and `Whole`, in that order, as one request of approvals (`AskFrom` with `Target::Ops`), which
the person's app sends as one `$bulk` when they approve it. `Whole` names heights, so the request does
too (programs `ScheduleOver`), and each must still lie 60 blocks ahead when the person approves. A free
name is then the approver's.

`Scheduled` answers which of the changes asked stand, for a reader about to send them.

Anyone calls both. The program keeps nothing and asks only programs, so a network of any age adds it
without replacing what it runs.
