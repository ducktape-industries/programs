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
  delivers. A device whose signing key changed finds its earlier registration among the folder's
  holders (files' `FolderHolders`), with the key it kept under it, and replaces the key at once.
  Holding it, it delivers to every pending request of the account's other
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
  row under a key that replaced the holder's opens as `Unopened::Newer`: read the folder again. Where
  the folder still stands as the holder has it, the row is of one that was closed and started again,
  which nobody opens: pass over it.
  After a departure (`is_shared_with_the_gone`) seal nothing until a view has replaced the key.
- **Starting again.** Where no device that still acts for the account was given the current key
  (files' `FolderHolders`), a settings folder is closed and founded again by this pass, and the values
  this device had are published as first values. `Shared::started_again` stays true on the device,
  across openings, until the person has read the view's note (`Shared::heard_started_again`); a view
  that follows its store hands what changed to `Shared::reread`. The account's own folder holds the person's files,
  so it waits for a press (`Shared::lost`, `Shared::start_again`): `Start::Beside` keeps it and
  founds another in its place, `Start::Over` deletes it first. One that was kept is held by
  `hold_earlier` as its page is read (`before` lists them), so a device that comes back with its key
  opens it and hands the key to the account's other devices.
- **Names.** A folder takes the first free name of `Personal`, `Personal-2`, `Personal-3`
  (`next_free`). `beside` names the one started beside a group folder the same way, counting on from
  the folder without the number where that one exists: `finance-2` is followed by `finance-3`, and
  `report-2025` by `report-2025-2`.
- **What does not open.** One item that does not open, or one request that cannot be answered, stops
  nothing else: it is passed over and logged with its path, kept in the view's store and tried again
  at the first pass of each opening. A value of a kind this build does not know is kept as it is.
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
- **Not handled.** A key every holder lost is not recovered, and what only the folder held opens
  again only on a device that still has it. A pass that fails leaves the values on this device and is tried at the next push.

## Writing in a sealed folder

`writing` builds the commits that put, make, move and remove what a sealed folder holds, over
`WriteHost` (what is asked and sent) and `Plain` (where the bytes come from), so any client that
writes sealed files keeps the same envelopes. files-view is one; `in_view` is its side.
