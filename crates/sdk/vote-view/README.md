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
The order of the receipts under the vote says nothing, and is not read. Missing evidence, or a
valset that has no such query, is "not confirmed", never success. The reader never sends a vote.
`submitted` answers one sentence for every vote that did not go through; `taken` tells one the
network refused from one it may still carry out, for a view that would take back what it set for it.

`bulked` reads several votes a view sent as one `op.bulk` the same way: the frame's receipt nests
one receipt per step, and the bulk is done only when each vote in it was counted or its op applied.
A vote whose op was refused is still a step the network took, so a sender that wants every
change or none ends its bulk with an op that refuses (crates/app/updates `Whole`).

A refused bulk's receipt nests every step that ran, so what was refused is read there, never guessed
from the frame's one sentence, which only the step it stopped at wrote. `Undone` carries that
sentence and each change not taken with its own reason: the change the bulk stopped at, or, where
the step that ends the bulk refused it, each change refused and each vote only counted.
