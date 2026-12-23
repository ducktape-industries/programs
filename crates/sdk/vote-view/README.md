# vote-view

Views that submit a validators' role vote wait for just that frame with `chain.tx` (no payload).
A preconfirmation is not the result: while the frame can still land, heads wake the reader.
The vote's own output says whether votes are still being counted. When it passed, valset is asked
what became of the op (`Decision`, by the motion): applied, refused and why, or not answered yet.
The order of the receipts under the vote says nothing, and is not read. Missing evidence, or a
valset that has no such query, is "not confirmed", never success. The reader never sends a vote.

`bulked` reads several votes a view sent as one `op.bulk` the same way: the frame's receipt nests
one receipt per step, and the bulk is done only when each vote in it was counted or its op applied.
A vote whose op was refused is still a step the network took, so a sender that wants every
change or none ends its bulk with an op that refuses (crates/app/updates `Whole`).

A refused bulk's receipt nests every step that ran, so what was refused is read there, never guessed
from the frame's one sentence, which only the step it stopped at wrote. `Undone` carries that
sentence and each change not taken with its own reason: the change the bulk stopped at, or, where
the step that ends the bulk refused it, each change refused and each vote only counted.
