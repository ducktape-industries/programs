# updates

The program that carries the Software page (crates/app/software-view): what a network runs, beside the newest
version of it, and the vote that brings what is new. A page needs a program to ride on, and this one's
name is on every network that updates its apps from a page, so an update of it reaches them all.

The page starts its votes with valset's `Ask` and has programs land what they bring, `ScheduleTogether`.
Nothing holds a view to the programs it asks. This program therefore links both contracts, so an update of
the page lands only where both know what it sends. Where the page is added as a new name nothing judges it, so it
asks an older network in the words that one knows (software-view's README).

## Whole and Scheduled

An older page sends a set of apps as one `$bulk`, which core keeps whole or not at all, and ends it with
`Whole`. A change the validators vote is a step that does not refuse: valset counts the vote and takes the
refusal of the op it passed, so where programs refuses one change of the set, the others would stay
scheduled without it. `Whole` names every change the frame schedules or cancels, by block, name and code,
and reads programs `Scheduled` as those steps left it. It applies where all of them stand or none does, and
refuses where only some do, naming the smaller part, so core undoes the frame. A change that waits already
with the same code for another block is named with who scheduled it and for which: programs takes the very
same change sent again as done, so no step refused anything.

`Scheduled` answers which of the changes asked stand.

Both stay while a network can still run the page that sends them. Nothing here sends them now:
`ScheduleTogether` is one op, and leaves out alone what cannot land. An agent asks the validators for it
with valset's `Ask`.

## WholeNow

The page votes itself on a network whose valset or programs is from before those two ops, with a
`ScheduleOverIn` for each change. That one counts its blocks from the vote that passes it, so nobody can name the
block, and `WholeNow` names the changes by name and code alone: it applies where all of them wait for one
block, and refuses where only some do, so core undoes the frame.

None of them scheduled is told apart by `passes`, which the sender sets where their votes pass every one.
Without it the votes are still being counted. With it programs refused them all, and since valset takes the
refusal of what it passed, this op is where the sender hears of it.
