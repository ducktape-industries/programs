# vote-view

Views that submit a validators’ role vote read just that frame with `chain.tx` (no payload).
A preconfirmation is not the result: while the frame can still land, heads wake the reader.
The validators’ output says whether votes are still being counted. On passage they send one
message with a reply requested. The first direct receipt is the role operation, the second
the validators’ completed reply. A handled refusal further down belongs to that operation,
not the vote. Missing evidence is not success. The reader never sends a vote.
