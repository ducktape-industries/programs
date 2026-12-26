# vote-view

Views that submit a validators' role vote read just that frame with `chain.tx` (no payload).
A preconfirmation is not the result, and an answer in doubt is none: until the block carries the frame, a change of the program it
wrote to wakes the reader (`Host::landed_by`), and once no block can carry it any more the reader asks
a last time. That program is the voter's for a vote, whichever fills the validators' role, and the
first step's for a bulk, which is taken whole or not at all. A read that got no answer (the
connection went) says nothing of the frame: it is asked again at the next block. An app that holds a
write until its block (`op.held`) answers when it landed, so there the first ask finds it. An older app
does not, and a frame its block refused wrote nothing: the reader finds that refusal only at that last
ask.

The vote's own output says whether votes are still being counted. When it passed, valset is asked
what became of the op (`Decision`, by the motion): applied, refused and why, or not answered yet.
One refused is told to the hand here (`Host::failed`), since the vote's own op ran.
A decision answers a vote from the vote's own block on; a vote that names the last block its sender
knew (`VoteSince`) is answered by one others passed after it too, which valset then took no vote for.
The order of the receipts under the vote says nothing, and is not read. Missing evidence, or a
valset that has no such query, is "not confirmed", never success. The reader never sends a vote.
`submitted` answers one sentence for every vote that did not go through; `taken` tells one the
network refused from one it may still carry out, for a view that would take back what it set for it.

`bulked` reads several votes a view sent as one `op.bulk` the same way: the frame's receipt nests
one receipt per step, and the bulk is done only when each vote in it was counted or its op applied.
It answers the votes only counted, whose ops wait for the other validators.
A vote whose op was refused is still a step the network took, so a sender that wants every
change or none ends its bulk with an op that refuses (crates/app/updates `Whole`).

A refused bulk's receipt nests every step that ran, so what was refused is read there, never guessed
from the frame's one sentence, which only the step it stopped at wrote. `Undone` carries that
sentence and each change not taken with its own reason: the change the bulk stopped at, or, where
the step that ends the bulk refused it, each change refused and each vote only counted.
Its `needs_press` says that the host refused the op only because the press it came of was spent: the
view asks for another press and shows no failure.

`Waits` is the list of motions that waited as the person was shown it, and `Waits::vote` makes the vote
for one motion beside it. A motion that waited there is joined with the block the list was read at, so
where others passed it while the press was on its way the answer is how it ended, and nothing opens
anew. Any other motion is one the view proposes, a plain `Vote`. A view keeps the `Waits` of the list
it shows and does not read it again at the press: once the motion passed, a new list would hold no such
motion and the press would open it again. A valset from before `VoteSince` cannot read one, and the
vote that updates that valset is itself one people join, so `Waits::read` asks the running valset to
word such a vote (`program.describe`); where it cannot, every vote goes without a block.
