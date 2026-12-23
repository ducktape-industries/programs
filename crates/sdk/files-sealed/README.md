# files-sealed

A sealed Files folder read and written on any device: a group folder's MLS member through
mls-view, a personal folder's key and its chain of earlier keys, names, bytes and the search
index. files-view uses it on a person's device; the files node device uses it on a company's
halo.

`over(host, path, clear)` answers the group folder whose seal covers a path. It asks files from the
top of the path down and stops at the seal, so no name below one is sent; `clear` is the part of the
path the caller already knows to lie in the open. `state` asks about one path as it is written: give
it a sealed folder's own path, never one below it.

`keep_sealed` and `kept_sealed` (feature `view`) keep one text of a view in its device store under
a label, sealed by the same key as the member's state. A view uses them for what its snapshot must
not hold.

## Settings a program shares across an account's devices

`settings` keeps one program's chosen settings in that program's personal Files folder, so each
of the account's approved devices sees them. The view owns the whole flow; the app only carries
generic methods (`store`, `store.secret`, `program.query`, `program.watch`, `op.put`,
`op.submit`) and knows nothing of it.

- **Owners.** identity says which registrations act for the account and counts departures
  (`Departed`). Files owns the folder, its key epochs and who may receive a key, and keeps one
  folder per (account, program): `SealProgramPersonal { path, program, key }`, found by
  `ProgramPersonalOf { account, program }`; program `files` (`settings::FILES`, Files'
  `OWN_FOLDER`) is the account's own folder, which `SealPersonal`/`PersonalOf` also name. The
  program's view decides which fields it shares and their values.
- **Declaring.** `Shared::new(program, fields)` takes `field` names and `children` prefixes
  ending in `/`, each a `Kind` (flag, unsigned number, text, list of texts), none overlapping.
  A value of another kind under a declared name is never read as this one.
- **Values.** `Values` holds what Files accepted, this device's first values (`Initial`: never
  over a value the account already holds), edits not yet sent (`Edit`: the latest wins) and
  the one batch in flight until Files acknowledges it. It is kept in the view's device store,
  so an edit made offline is sent when the view next opens.
- **Custody** (`custody::hold`). With no folder, this device founds it. Without the current
  key, it asks Files with a one-use ML-KEM-768 receiving key and adopts the key a holder
  delivers. Holding it, it delivers to every pending request of the account's other
  registrations, and after a departure it replaces the key before anything else. Each step
  answers `Founded`, `Asked`, `Rotated` or `Held`. The folder key and receiving secret stay in
  `store.secret`.
- **Holding without a view** (`custody::held`). The keys of a folder where this device has them
  or a delivery waits for it; none where a view has yet to found the folder or ask. It signs
  nothing, so a notifier may ask it.
- **Rows in another program's record** (`custody::seal_rows`, `Keys::open_row`). A program whose
  devices share many small things that move often keeps them as rows of a record elsewhere, not
  as files.
  `Row { id, sealed }`: `id` is a name only holders of the newest key can make out, the same
  whichever device seals it, and the bytes are sealed under that key and bound to the folder, the
  epoch and the name. A new key gives a thing a new name, or a device that left would go on telling
  which thing moved by the name it knew. So a record holds a thing once under each key it was sealed
  under, and its reader joins those rows into one; every row still opens through the key chain. A
  row under a key that replaced the holder's opens as `Unopened::Newer`: read the folder again.
  After a departure (`is_shared_with_the_gone`) seal nothing until a view has replaced the key.
- **Following.** A view that implements `Sharing` calls `Shared::open` with its seat. Each
  answer Files pushes that moves what this device must do (the folder's state, a grant for
  this device, a pending request, an update past the last one read) runs one pass: custody,
  then the exchange, which reads updates past its cursor and publishes staged batches with
  `PublishPersonal`. Edits made during a pass wait for it. `shared_changed` names the keys
  whose value moved, and `shared_loaded` says that the values this device kept for the seat
  `Shared::open` was last given are read, whether or not any of them moved.
- **Trust.** The boundary is the account: Files checks that a registration of the account
  asks, not which view. Folders apart per program follow from `store.secret` being apart per
  program; they do not isolate views from each other.
- **Not handled.** A key every holder lost is not recovered: the view keeps this device's
  values. A pass that fails leaves the values on this device and is tried at the next push.
