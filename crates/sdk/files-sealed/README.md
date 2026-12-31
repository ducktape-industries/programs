# files-sealed

A sealed Files folder read and written on any device: a group folder's MLS member through
mls-view, a personal folder's key and its chain of earlier keys, names, bytes and the search
index. files-view uses it on a person's device; the files node device uses it on a company's
halo.

`over(host, path, clear)` answers the folder whose seal covers a path: a group's with its state, or
an account's with whose it is. It asks files from the top of the path down (`SealedTo`, one folder at
a time) and stops at the seal, so no name below one is sent; `clear` is the part of the path the
caller already knows to lie in the open. `state` asks about one path as it is written: give it a
group folder's own path, never one below it.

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
- **Declaring.** `Shared::open` takes the program and its fields: `field` names and `children`
  prefixes ending in `/`, each a `Kind` (flag, unsigned number, text, list of texts), none overlapping.
  A value of another kind under a declared name is never read as this one.
- **Values.** `Values` holds what Files accepted, this device's first values, edits not yet sent
  and the one batch in flight until Files acknowledges it. It is kept in the view's device store,
  so an edit made offline is sent when the view next opens. An edit is there as soon as it is made,
  whatever Files does meanwhile (**Two turns**). A view writes in one of three ways
  (`Write`). `Edit` is what the person set: the latest stands. `Add` is what the view makes up for
  a thing new to this device, such as the place of a row just opened: it stands only where the
  account has no value. `Offer` is what an earlier build kept on this device, offered at every
  opening: it stands only where the account keeps nothing of the same field, or of one that joins
  with it. A view writes only the values that moved, since one that writes a whole row back undoes
  what another device has set in it meanwhile. A value taken away is kept as taken away, so
  `Shared::has_ever_kept` tells a family nothing was ever set in from one the person emptied, on every
  device that has joined. A view may carry its `Shared` in its snapshot, so the code that takes its
  place draws the settings in its first picture. Only what is declared and visible crosses, which this
  store keeps in the clear beside it anyway; it is for drawing alone, and nothing is sent from it: the
  store is read again as after any start, and `Shared::loaded` is false until it was.
- **Two turns.** What this device keeps and how far it has exchanged it with the account are two
  facts, each with a turn of the device's store (`store.turn`) of its own. What is kept is changed
  under `files-settings/values` (`OnDevice::change`): a change reads what stands there, puts in what the
  person did since, does its one thing and writes, and asks the network nothing. Under
  `files-settings/<program>` one view of the device at a time exchanges with Files, for as long as
  Files takes, and keeps each step of it (a page read, a batch staged, a batch acknowledged) by such
  a change of what stands by then. So an edit is on the device at once, in this window or in one
  beside it, whatever a pass waits for, and no pass writes over one. An edit the device cannot keep
  is said as `Refused`. In a browser, whose pages take no such turns, one page's own changes still go
  one after another.
- **Joining.** A device joins the account once it has read the folder to its end for the first
  time. What the account keeps then stands, its removals too, and what this device had set in a field
  the account keeps anything of, without having received it, is let go, so a second device shows what
  the first arranged and not the two together. What it had set in a field the account keeps nothing
  of is shared, which is how the first device's values get there. Fields that only mean something
  together are declared so (`Field::joins_with`, naming the one that leads) and are decided as one: a
  Desk row's star is let go with the rows, though the account keeps no star. Nothing is published
  before a device has joined, and one that found the account keeping anything shows it before it
  publishes.
  A view that keeps something of its own beside the shared values, such as a place in another
  record, asks `found_at_joining` in `shared_settled`, by the field that leads: whether the account
  already kept that field, or one that joins with it, as this device joined. That it has joined is
  kept beside its values; a device whose values an earlier build kept has joined if it ever published
  a batch, and one that starts its settings again (below) joins the folder it starts.
- **Custody** (`custody::hold`). With no folder, this device founds it. Without the current
  key, it asks Files with a one-use ML-KEM-768 receiving key and adopts the key a holder
  delivers. A device whose signing key changed finds its earlier registration among the folder's
  holders (files' `FolderHolders`), with the key it kept under it, and replaces the key at once.
  Holding it, it delivers to every pending request of the account's
  registrations, and after a departure it replaces the key before anything else. Each step
  answers `Founded`, `Asked`, `Rotated` or `Held`, or that nobody has the key to hand over
  (`Lost`), or nobody but perhaps an app on a copy of this computer (`Taken`). The folder key and receiving secret stay in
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
  which nobody opens: pass over it. A reader that asks for a thing by its name asks for each name
  the keys it holds give it (`Keys::row_names`, the newest key's first), and one that writes it
  takes the rows under the older ones away. A view that follows its settings has these keys at hand
  (`Shared::row_keys`): none while it holds none, and none from the moment the folder moves until it
  has read it again, so a row another device kept under a newer key is never taken for one taken away.
  They stay the same `Rc` while the keys stand, however many passes find them, so what a view worked
  out by them holds until that `Rc` is another.
  After a departure (`is_shared_with_the_gone`) seal nothing until a view has replaced the key.
- **Starting again.** Where no device that still acts for the account was given the current key
  (files' `FolderHolders`), a settings folder is closed and founded again by this pass, and the values
  this device had are published as first values. `Shared::started_again` stays true on the device,
  across openings and in every window, until the person has read the view's note in one of them
  (`Shared::heard_started_again`). Where this very registration was given the key and does not have
  it (`Custody::Taken`), it was restored from a backup, or an app on a copy of this computer holds
  the key: this device asks for it all the same, and such an app hands it over as it runs, so the
  opening that asks starts nothing. An opening that finds the key asked for already, in the name of this
  registration and unanswered (`custody::is_unanswered`), starts the folder again, once, and no later
  pass of it does. That is read before this device takes its turn, so two windows opened together do
  not take each other's question for an old one. Until then the view goes on with what this device has.
  An app that slept through the question loses what it changed since: the values of the device that was
  opened again stand. The account's own folder holds the person's files, so it waits for a press
  (`Shared::lost`, `Shared::start_again`): `Start::Beside` keeps it and
  founds another in its place, `Start::Over` deletes it first. `Shared::starting` stays true until this
  device holds the new folder's key, and `Sharing::shared_started` then says so once, or why there is
  no new folder. One that was kept is held by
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
  this device, a pending request, an update past the last one read) runs a pass: custody,
  then the exchange, which reads updates past its cursor and publishes staged batches with
  `PublishPersonal`. It reads by the page (Files' `PersonalContents`, the rows with what their
  files hold), one page a pass: each is kept and shown as its pass ends, and the next pass goes on
  from it, so a view closed midway goes on where it was. An edit made during a pass is kept beside it
  and sent by it, where it has yet to stage its last batch, or by the next.
  What another view of the program keeps on this device, in a pane or a window beside this one, is
  read as the device's store tells of it (`StoreChanges`) and shown with no pass, so it doesn't wait
  for Files to bring it round, and it comes to a reader with no account too.
  `shared_changed` names the keys whose value moved, and `shared_loaded` says that the values this device kept for the seat
  `Shared::open` was last given are read, whether or not any of them moved. `shared_settled` says
  a pass ended with nothing left to read, so what stands is as new as the account's
  (`Shared::settled`, false again at each `Shared::open`); a node that did not answer settles nothing.
  An account that had shared nothing as this device opened its settings says so before that
  (`Shared::kept_none`), while this device still makes the folder: what is kept here is then all there is.
  Such a pass is made again at the blocks a node then tells (`view::AskAgain`), until one is answered,
  so a view that follows shared settings declares `Capability::Chain`. A pass draws the view again
  only where it moved a value or something the view can ask of `Shared`; a hook that moves what the
  view draws of its own says `cx.notify()` itself.
- **Saying so.** `Shared::abreast` says how far this device is with the account's others, for a view
  to show: `InStep`, which is also what a device that heard nothing yet says; `Receiving` while the
  first reading of the folder is midway; `WaitsForACopy` until an app on a copy of this device hands
  the key on, if there is one; `WaitsForAKey` until another device opens and hands the key
  on; `Refused`, where Files or this device refused the last pass and nothing has started another, and
  `TriesAgain` while one is under way; and `OnItsOwn`, as below. `Shared::refusal` holds what refused
  the pass, in its own words, and whether what the person changed is kept on this device all the same:
  a view says both, beside a press for another pass (`Shared::try_again`). None of these says that the
  account has another device, save `WaitsForAKey`, which a registration of another key stands behind,
  and `OnItsOwn`, so a view names other devices in those two alone. A pass no node answered is not one
  of these, since the app says itself that the network is away, and neither is one whose folder's key
  moved while it read, which goes on by itself (`stale`).
- **A Files that cannot share.** A view is updated apart from Files, so it may run beside one that is
  older than what a pass asks, or beside none. A pass asks only what the contract it was built with
  takes, so a question Files refuses as `invalid_input` is one that Files does not know. Every
  question goes through `custody::files`, which gives that a code of its own, so no refusal of
  Identity's or of this device's is taken for it. It is no refusal of what the person did, and trying
  again changes nothing: the values stay on this device, and `abreast` says `InStep` for an account
  with this one device and `OnItsOwn` once Identity lists another (`Devices`). It ends when the code
  Files runs is another (Programs' `Program`): a pass then shares what was kept.
- **Trust.** The boundary is the account: Files checks that a registration of the account
  asks, not which view. Folders apart per program follow from `store.secret` being apart per
  program; they do not isolate views from each other.
- **Not handled.** A key every holder lost is not recovered, and what only the folder held opens
  again only on a device that still has it. A pass Files refuses leaves the values on
  this device and is tried again when the folder moves, at the next edit or at the next opening. An op
  an older Files does not know, where it knew every question before it, is said as `Refused`.

## Writing in a sealed folder

`writing` builds the commits that put, make, move and remove what a sealed folder holds, over
`WriteHost` (what is asked and sent) and `Plain` (where the bytes come from), so any client that
writes sealed files keeps the same envelopes. files-view is one; `in_view` is its side.
