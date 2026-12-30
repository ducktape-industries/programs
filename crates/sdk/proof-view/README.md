# proof-view

What "Encryption details" shows, drawn once for every view that offers it: the bytes the network holds of
something sealed, and the public keys of who is in its conversation now. conversations-view offers it on a sealed message,
and email-view on a mail. It links no program: the view reads what stands on the card, of a sealed
conversation by conversations-sealed's `held`.

- `Card` draws the pieces of a card, each a section, so a view puts its own in the order it needs: `title`,
  `words` over what it opens to, `sealed` for bytes with their length and SHA-256, `keys`, and, where
  there are no bytes to show, `reading` while they are read and `remark` for why there are none. The whole of a hash and of a key is a press
  that copies it. It names no block: the number says nothing to whoever reads the card (orthory, task 3205).
- `section` and `about` are the parts a view adds a line of its own with.

A view says what its bytes are and who the keys belong to in its own words. What the card says is a fact read
from the network, never the word of the view alone: it shows no line that the bytes beside it do not bear out.

## Repository overview

the card of "Encryption details": the bytes the network holds of something sealed and the keys of who is in its conversation,
once for every view that offers it
