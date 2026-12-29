# proof-view

What "Encryption details" shows, drawn once for every view that offers it: the bytes the network holds of
something sealed, and the public keys of who is in its conversation now. conversations-view offers it on a sealed message,
and email-view on a mail. It links `conversations-contract`, and no program.

- `held(host, resource, seq)` reads one message of a sealed conversation as the network holds it, and the
  public keys of the devices and accounts in that conversation as it stands now, by account: not of those the
  message went to, since someone may have joined or left. A person compares both with what any
  other reader of the network is answered.
- `Card` draws the pieces of a card, each a section, so a view puts its own in the order it needs: `title`,
  `words` over what it opens to, `sealed` for bytes with their length, SHA-256 and block, `keys`, and, where
  there are no bytes to show, `reading` while they are read and `remark` for why there are none. The whole of a hash and of a key is a press
  that copies it, and a block opens in Explorer.
- `section` and `about` are the parts a view adds a line of its own with.

A view says what its bytes are and who the keys belong to in its own words. What the card says is a fact read
from the network, never the word of the view alone: it shows no line that the bytes beside it do not bear out.

## Repository overview

the card of "Encryption details": the bytes the network holds of something sealed and the keys of who is in its conversation,
once for every view that offers it
