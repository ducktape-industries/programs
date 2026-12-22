# vote-view

Views that submit a validators’ role vote read just that frame with `chain.tx` (no payload).
A preconfirmation is not the result: while the frame can still land, heads wake the reader.
The validators’ output says whether votes are still being counted. On passage they send one
message with a reply requested. The first direct receipt is the role operation, the second
the validators’ completed reply. A handled refusal further down belongs to that operation,
not the vote. Missing evidence is not success. The reader never sends a vote.

`bulked` reads several votes a view sent as one `op.bulk` the same way: the frame's receipt nests
one receipt per step, and the bulk is done only when each vote in it was counted or ran its change.
A vote whose change was refused is still a step the network took, so a sender that wants every
change or none ends its bulk with an op that refuses (crates/app/updates `Whole`).
