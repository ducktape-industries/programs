# mls-keys

A device's MLS member (`mls-member`) behind one interface, `Keys`, whoever holds it.

- `Kept` is the member kept by the one who holds it. Its device secret, state key and sealed state
  live in a `Store` under three `Names`, handed in with each use (`kept.at(store)`). Every change
  to the member is made in a turn: `turn`, when the store shares turns across instances, first
  reloads what another instance kept, and the state is sealed back once, as the outermost turn
  ends. A change asked outside a turn is refused `wrong_state`; a turn dropped without `end` leaves
  its change unsaved until the next turn ends, or drops it if another instance kept a newer state.
- `keep_sealed` and `kept_sealed` keep any bytes in a `Store` under a label, sealed by the state key
  the member's own state is, with no member opened. Bytes open only under the label they were
  sealed for.
- `Asked` asks a member someone else holds, over a `Transport`. Each member operation is one
  `Call` (borsh, append-only: a variant is never changed or removed), and `answer` serves a call's
  bytes from any `Keys`, so the holder answers every call the same way the asker would run it.
- A host that holds the member for views (the app, view-wire's `key.mls` and `key.mls_turn`) runs
  a `Kept` per program over its own store, holds a view's turn (`enter`, then `leave` as the
  `key.mls_turn` subscription ends) and answers `key.mls` with `answer`. `Call::changes` names the
  calls that change the member, which it refuses from a view that does not hold the turn. A call
  it can't decode is refused `unknown_request`, and a KeyPackage upload (`Retain`) whose version is
  later than its own `later_form`: the asker may be newer than the holder, so only the holder says
  what it can read, and the asker offers that upload again until the holder is updated.

A device that joins its account's device group late holds no state of the rooms its siblings
entered: it takes a room's state a sibling archived (`Adopt`), reads which emulation epoch the
room is bound to and whether it holds that epoch's state (`Binding`), and every device lists the
emulation epochs it registered (`Emulations`) and gives each one's state (`Share`) for the
account's other devices to keep.

`lend` hands the store a reader of the group a place names (`Store::lend`), for a part of the device
that opens what is said while no view runs, such as what words a push on a phone. A reader
(`Member::reader`) is the group as its members see it and the message secrets of the epoch it was taken
in, copied row by row by name (mls-member's `reader.rs`), so a row openmls comes to keep is lent only
once it is named there. It opens that epoch's messages and holds no secret of another epoch: it follows
no commit, signs nothing, and using it moves nothing in the member. The view names the place, so a
holder never lends a group whose messages are not a person's to read on a lock screen, such as an
account's device group. `lend` answers once the store took the reader, and refuses where it did not. A
place is forgotten only once its reader was taken back. A store that lends nowhere keeps none (the
default), and an older holder refuses the call `unknown_request`.

`recovery` opens and makes what is sealed to an account's recovery words, and `computers` what stands
beside it: which computers run the network, under the archive key the seals hold (`Beside::seal`), so
that whoever typed the words at a network others run finds nothing there that opens, or names of
computers that aren't its own (`Beside::open`). A device leaves it (`conversations-sealed`) and the
app reads it before it keeps what the words opened.

`lend_keys` hands the store the keys a program keeps by itself, for the same part of the device: what is sealed to
such a key, by somebody who is in no group, opens with no MLS message at hand. They are one thing a program
(`Store::lend_keys`), whole each time: the last ones handed in take the place of all before, and none takes them
back. No group decides about them, so forgetting a place leaves them, and a program that hands its keys round in
groups lends them again as it finds who may have them. A holder keeps them under the program's own name
(`keys_of`), so no view lends another's. What they are is the program's, and `crates/lib/encryption/sealed-notice` reads them.

`group_id` is how a program whose groups a host keeps names them: the chain and the place,
`abi`-encoded, as chat's and conversations' groups are named.

No call answers the agreement secret: `agreement` answers its public half, and `unwrap` opens a key
wrapped to it. Only the one who keeps a `Kept` reads its secret.
