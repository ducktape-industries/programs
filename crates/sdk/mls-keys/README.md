# mls-keys

A device's MLS member (`mls-member`) behind one interface, `Keys`, whoever holds it.

- `Kept` is the member kept by the one who holds it. Its device secret, state key and sealed state
  live in a `Store` under three `Names`, handed in with each use (`kept.at(store)`). Every change
  to the member is made in a turn: `turn`, when the store shares turns across instances, first
  reloads what another instance kept, and the state is sealed back once, as the outermost turn
  ends. A change asked outside a turn is refused `wrong_state`; a turn dropped without `end` leaves
  its change unsaved until the next turn ends, or drops it if another instance kept a newer state.
- `Asked` asks a member someone else holds, over a `Transport`. Each member operation is one
  `Call` (borsh, append-only: a variant is never changed or removed), and `answer` serves a call's
  bytes from any `Keys`, so the holder answers every call the same way the asker would run it.
- A host that holds the member for views (the app, view-wire's `key.mls` and `key.mls_turn`) runs
  a `Kept` per program over its own store, holds a view's turn (`enter`, then `leave` as the
  `key.mls_turn` subscription ends) and answers `key.mls` with `answer`. `Call::changes` names the
  calls that change the member, which it refuses from a view that does not hold the turn. A call
  it can't decode is refused `unknown_request`.

`group_id` is how a program whose groups a host keeps names them: the chain and the place,
`abi`-encoded, as chat's and conversations' groups are named.

No call answers the agreement secret: `agreement` answers its public half, and `unwrap` opens a key
wrapped to it. Only the one who keeps a `Kept` reads its secret.
