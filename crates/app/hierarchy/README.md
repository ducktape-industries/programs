# hierarchy

`ducktape-industries/hierarchy`, shown to people as Workspace, keeps the one hierarchy every account of the network shares: folders,
and entries that name resources, each placed under the top, a folder or another entry, in its own
place among its siblings. Everyone sees the same hierarchy, but for kept folders (Personal Workspaces), each read by its owner alone. Each program registers the resources it
makes and ends the ones it removes, so the workspace knows what exists without reading any program:
a resource registered for everyone and filed nowhere is Ungrouped (`ungrouped`), and one registered
for its few members alone, a direct room, is listed for each of them (`personal`) and never
placed in the shared hierarchy. Its id ends in its crate's name, `crates/app/hierarchy`, as founding maps every id to its crate
(`ducktape-industries/workspace` is the agent tool-call program's, `crates/halo-extension-workspace`). The program
names itself by `ctx.env().program`.

## What it keeps

- **Folders**, by number from 1: a name (not blank), a one-line description of what belongs in it,
  the folder it sits in (or the top), its position, and who changed it last in which block.
- **Entries**, by address: the folder or entry it sits under (or the top), its position, and who
  filed it last in which block. Any entry may hold entries, as a sub-page sits under its page.
- **Registrations**, by address: the accounts a resource is for alone (none: everyone's) and the
  number its registering took; which programs register every resource of theirs.
- **Levels**: under each parent, its folders and entries in one order, as they were placed: a folder
  may sit before or after an entry. A position is a byte string strictly between its neighbours' (`crates/app/hierarchy/src/order.rs`), so placing a row writes that
  row alone and never renumbers its siblings.

## Addresses

An entry's address is the resource's duck:// path on this network without `duck://` and the
network, as `ducklink::path` writes it: `@ducktape-industries/chat/general`, `@ducktape-industries/pages/7`. A program
cannot name its chain, so the address carries none, and a view turns it into a link with
`ducklink::on_chain`. Only the one spelling is taken: an address that ducklink reads back into
another spelling (a full `duck://` link, an empty segment, a needless escape) is refused with
the rule it breaks, so one resource is never filed twice under two spellings: a room named `pond@5` is
`@ducktape-industries/chat/pond%405`. What the rest of the path means is the named
program's; the workspace keeps it as written and reads nothing from that program. An entry is keyed
by its program and the rest of its path. The program in that key, and in every address a row keeps,
is the id the program had when it was first named here, so a program's rename moves no row (A
program's rename, below). An op or a query names a program by any id it has had: `src/names.rs` is
the one place an address crosses, reading it to the kept id before any rule sees it and showing it
under the id the program runs as now in every answer and refusal. `where`, `holds` and `trails`
answer each address as it was asked. A registration's address and `under`, the addresses `end` and
`moved` name, and the program `sweep` and `ungrouped` name are read the same way.

## Ops

Every op but `keep` is for any account of this network, and within a kept folder for its owner alone. An account of a linked network (its number carries
`abi::FOREIGN`) is refused: the hierarchy is this network's own.

- `create_folder {name, description, parent, spot}`: a folder under the top (`parent` null) or a
  folder, at `spot` among what sits there. Returns its number.
- `rename_folder {folder, name}`, `describe_folder {folder, description}`: the same text writes
  nothing.
- `move_folder {folder, parent, spot}`: never into itself or a folder it holds.
- `delete_folder {folder}`: refused while it holds a folder. The entries it held are taken out, so
  they are Ungrouped, and filing one again places it anew. A folder already deleted writes nothing,
  so of two people who delete one folder neither is refused; a number no folder ever had is refused.
- `file {filings}`: each `{address, parent, spot}` in order, the parent the top, a folder or an
  entry; an address already filed moves. An address not in its one spelling, a folder that does not
  exist, an entry put under itself or an entry it holds, a resource registered for its members
  alone, or, of a program that registers every resource, an address or an entry parent that no
  registration for everyone covers (its own or one of an address above it, as a page covers its
  blocks' addresses) refuses the whole op. So does an address of the workspace itself past its
  program: its folders are no resources, and one is named by its number, `{"folder": <n>}`.
- `file_kept {filings}`: moves what is private already without showing it to others, and makes
  nothing private by itself. It files as `file` does, and refuses the whole as stale where it would take
  something out of the sender's kept folder. A person who moves a private page under another means
  it to stay private, and another device of theirs may have taken that other page out a moment
  before: `file` cannot tell that from showing it to everyone on purpose, so the sender says which.
  It answers `{read_by_everyone}`: the addresses that sit in no kept folder after it, so whoever
  meant one to be private hears that it is not.
- `unfile {addresses}`: each is Ungrouped again; the entries under it stay under it.
- `unfile_kept {addresses}`: as `unfile`, but one within the sender's kept folder goes last to the
  top of that folder with what is under it, so a page dragged out from under another stays as
  private as it was. A drop nobody was asked about sends one of these two for anything that may be
  private: `file` and `unfile` show it to everyone.
- `file_by_path {address, folders}`: files the address last in the folder the names lead to from
  the top, making each missing folder last among its siblings, where a name taken twice leads to
  the folder made first. With no names it files at the top. A view's create dialog and an agent use
  it to place a new resource whose name a person wrote with `/`.
- `register {resources}`: each `{address, members, under}`, sent by the program the address names
  and no one else, as it makes the resource. Registering again replaces the members, and
  changes nothing where the same members stand already: neither its place in their lists nor where
  it is filed. With `under`, on a first registration or a later one, a resource for everyone that is filed nowhere is filed last under that parent where `file` would
  take it; where `file` would refuse (a deleted folder, a parent for its members alone, a parent no
  registration covers, an account of a linked network) it stays Ungrouped and the registration
  still stands, so the program's own op never fails on where the workspace places it. An `under`
  entry not in its one spelling refuses the op.
- `register_made {address, by, parent}`: sent by the program the address names and no one else, as
  the account `by` makes the resource under `parent`: registered for everyone and filed last there
  as `file` files it for `by`, in the same act. **Where a resource sits is this program's fact
  alone, from the moment it is made:** the program that makes it keeps no parent of its own, and
  where `file` would refuse `by`, this op refuses and the making goes with it, so a page made under
  a private one is private at once or is not made. An account of a linked network changes nothing
  here, so what it makes under a parent everyone reads is registered and left Ungrouped. The program vouches for `by`, as it does for
  `members`.
- `end {addresses}`: sent by the program each address names as it removes the resource. The
  address and every address under its path stop being registered and are taken out, and the
  entries filed right under them are Ungrouped, keeping what sits under those. One within a kept
  folder is gone and still its owner's alone (Kept folders, below).
- `bring_back {address}`: undoes an `end`, sent by the program the address names as it brings the
  resource back (Brought back, below).
- `moved {moves}`: each `(from, to)`, both naming the sending program and sent by it alone, as it
  moves a resource. Whatever was at `to` and under its path is ended first, as `end` ends it; then
  `from` and every address under its path take the new path, keeping where each is filed, its
  place, what is filed under it and its registration.
- `registers_all`: the sending program says every resource of its own is registered, the ones made
  before included, which turns on the filing check above and `sweep` for it.
- `sweep {program, page}`: any account, a page at a time: ends each entry of a program that registers
  all that no registration covers (left by a removal made before its program ended what it
  removes) and takes out each left in a deleted folder. Answers the next cursor, null at the end.
- `carry_on`: any account: the next page of what an upgrade began (`crates/sdk/moves`); nobody has to
  send it.
- `create_kept {name, description, spot}`: a kept folder at the top, at `spot` among what sits
  there (Kept folders, below). Returns its number.
- `keep {hooks}`: from a program, as itself: the hooks by which its resources go into kept folders.

A `spot` is `first`, `last`, `after` a sibling or `before` one, a folder or an entry alike, under
the same parent; a sibling that sits under another parent now, or nowhere, is refused as stale
(`program::stale`), since where the sender saw it is no longer there. `last` is after everything
there, so a new folder made last goes after the entries already there.

## Brought back

An `end` takes a resource out of the hierarchy, and `bring_back` undoes that `end` whole. Where a
resource sits is this program's fact alone, so it is this program that remembers where one it ended
sat, and its program says only that it is back.

- Each `end` writes down the place it takes an entry from: that of each address it ends, and of each
  entry right under one. An entry thus has the places ends took it from, first to last (`c/`, and
  `b/` by what held it). A person or a program that files the entry anew lets them all go: a place
  somebody chose since is never undone.
- An address goes back to the first of its places that stands, at its old position, or right after
  whoever has taken that position. That lets go of this place and the ones after it; the places
  before it stay, so an entry whose page was deleted first and is still gone waits for that one.
- `bring_back` registers the address again and puts it back so, and with it every address under its
  path the same `end` took (`d/` names the end each went with), never one that ended by itself. Then
  each of them takes back, in their order, the entries that still have a place under it.
- **It is read by whoever read it before.** A place counts only while what it is under stands and is
  kept for the same account as the resource, or for no one if the resource was everyone's; an entry
  that would end up under itself does not go back either. Otherwise the resource is Ungrouped, as
  what a deleted folder held is, and one that ended in a kept folder goes last into its owner's own
  Personal Workspace, the one made first (`y/`), or a new one. So a private resource is never read by
  anyone else, and a shared one never disappears into someone's Personal Workspace.
- **The order does not matter.** Of several that ended, one under another, each takes back what sat
  right under it, and with the last of them the same tree stands as before, whichever came back
  first. While one is still ended, what it held stays where it moved up to, or goes back to where a
  later `end` took it from.
- What ended under a build that wrote no place down is Ungrouped, or in its owner's Personal
  Workspace. A network that ran such a build again meanwhile has every place written before let go
  (the walk "kept folders by owner"), since that build could not let go of the ones people changed.
- `moved` carries the places as it carries the entries: one waiting to go back that is itself moved
  goes back under its new path, and one whose place is under what moved goes back under that. What
  had ended under the old path did not move, nor did the places under it.
- An address the workspace held nothing of, neither registered nor filed nor holding an entry, leaves
  no row as it ends: files ends every path it removes.

## Two at once

Ops run one after another, and each says only what it changes, judged by what stands as it runs, so
a level read a moment ago is never written back.

- Two rename or describe one folder: the later stands. One renames while the other describes or
  moves it: both stand.
- Two move one folder or file one entry: the later place stands, and it sits in that one place.
- One moves A into B and the other B into A: the first stands and the second is refused, in either
  order, so nothing leaves the tree.
- One deletes a folder and the other puts something in it: a folder put in first refuses the
  deletion, an entry put in first is Ungrouped with the others, and whatever comes after the
  deletion is refused by the folder being deleted.

## Kept folders

A kept folder, shown to people as a Personal Workspace (`create_kept`), sits at the top and is kept
for the account that made it: what sits within it, folders and entries at any depth, is read and
changed by that account alone. It is a query gate, the workspace's own and that of each program
whose resources go in, not secrecy: a node that reads the chain's blocks reads it all.

- **Who reads.** A query is read for the account its signing key acts as (else reads as), for an
  asking program's own account, or for the chain itself, which reads everything (`Reading` in
  `crates/system/identity/contract/src/lib.rs`). For any other reader, `level` refuses a level
  within another account's kept folder and leaves that folder out of the top; `where`, `trails`
  and `folder` answer null, and `holds` false. `kept` answers
  anyone: a resource's program and a view read it to know who alone reads the resource.
- **Who writes.** Only the owner makes, renames, describes, moves or deletes a folder within it,
  and files or unfiles an entry within it. A kept folder stays at the top. A folder never goes
  into or out of one, and an entry does only while it holds no entries. A folder within one, the
  kept folder included, is deleted only once it holds nothing, so deleting never shows anything to
  others. `file_by_path` passes over another account's kept folders, and a registration's `under`
  never files into one, since the registering program is not its owner; `register_made` files into
  its maker's own.
- **Going in.** An entry goes in only when its program says the owner alone holds it: they made it,
  hold it themselves and nobody else has changed it, so what an agent made for them stays out and
  the refusal says to make a new one as that account. The program names, as itself, with
  `keep {hooks}`, a query of its own the workspace asks as `[alone.query] ++ borsh((rest, account))`,
  answered `[alone.reply] ++ borsh(bool)`, where `rest` is the address after the program's id. A
  program that names none keeps its resources out.
- **Told.** When whom an entry is kept for changes (`file`, `unfile`, or a program's members-only
  `register` taking it out), the workspace sends its program the op
  `[kept] ++ borsh(rest)`, so the program reads `kept` for who reads it now, keeps that as a row of
  its own and tells conversations. An entry its owner takes out is read by
  everyone again.
- **Ended.** A resource its program ends is gone; no one shared it. **So `kept` goes on answering
  the account it was kept for**, and its program, which may still hold what was written there, shows
  that to no one else. What it held takes its place, in its order and still its owner's alone.
  Deleting a private page therefore shows no one anything, and neither does bringing it back. Only
  its program registering or moving another resource to that address ends this.
- **One boundary.** `hierarchy::keeping` (`contract/src/keeping.rs`) is the boundary every program
  whose resources go in uses: it keeps each kept resource's one reader in that program's own table
  (`keeper/`, a `Keepers` the program names in its state and declares in `TABLES`), decides whether
  a reader sees a resource (identity-contract `Reading::sees`), filters a listing and sends `keep`.
  A program decides who reads its rows from its own state, so a new or an absent program in the
  hierarchy role opens nothing. Rows filed before a program kept them are learned a page an op
  (`learn`, `keepers-learned`); until then the workspace is asked, and where no program fills the
  role a row not learned is read by the chain alone. Each program keeps its address, its `Alone`
  answer and which of its ops and queries name which resource.

## Its role

The program fills the `hierarchy` role (`hierarchy::ROLE`), as its code states (`Program::FILLS`), so
a founding founds it in that role: chat, pages, task and the sidebar read it, so each states it
among its needs (`Program::REQUIRES`). On a network founded without it, the validators' vote gives it
the role by publishing it with that role. A program that registers, ends or files resources of its
own reaches it through `ctx.env().role(hierarchy::ROLE)`, never by its id, and its messages file as
that program's own account, as any account's ops do. task registers a task opened under a parent
with `under` this way (`crates/app/task/README.md`).

A program that keeps resources people place registers each one in the same op that makes it and
ends it in the same op that removes it, then walks what it made before with an op of its own that
registers a page at a time and sends `registers_all` at the end. pages, task and chat do;
files registers nothing, ends the paths a commit removes and sends `moved` for the paths it moves,
in the commit's step order.

## Queries

- `level {parent, page}`: a page of what sits under the top, a folder or an entry, in its one
  order, each as its whole row. A folder that does not exist is refused.
- `where {addresses}`: for each address asked, in order, what it sits under, or null when it is
  Ungrouped (never filed, unfiled, filed in a folder since deleted, or not an address in its one
  spelling).
- `folder {folder}`: one folder, or null.
- `trails {addresses}`: for each address asked, in order, everything it sits within, read from
  the top down: each folder with its number and name, each entry by its address, the one it sits
  right under last. Empty for an address filed at the top, null for one that is Ungrouped; an
  entry filed under an Ungrouped entry answers from that entry down. This is how a reader shows
  where an item sits (a breadcrumb) in one read, never walking `where` and `folder` a level at a
  time.
- `holds {addresses}`: for each address asked, in order, whether any entry is filed under it, so
  a view draws a fold only on an entry that has something to unfold.
- `ungrouped {program, page}`: a page of a program's resources registered for everyone and filed
  nowhere, by address in order. On a phone, Resources shows them above each program's list.
- `is_ungrouped {addresses}`: for each address asked, in order, whether it is one of those: registered
  for everyone and filed nowhere. A reader offers to file what answers true; a null from `where` or
  `trails` is no such answer, since it also stands for what is never filed, such as a direct room.
- `personal {account, page}`: a page of the resources registered for an account among their few
  members alone, newest registered first. Workspace lists the reader's as Direct Messages.
- `kept {children}`: for each folder or entry asked, in order, the account whose kept folder it
  sits within, or null. Answered for anyone.
- `links_found {text, page}` (the contract `store::found`): what sits right in each folder whose name
  has a word that starts so, in its order there, named by the folder and itself: `engineering / all`.
  Desk names a row's folder ahead of its title, so a person looks for the room `all` in the folder
  `engineering` by either: chat finds it by the first, and this by the second. The workspace keeps no
  title, so each program is asked once, for all of its own among them, what it calls them
  (`link_previews`, `store::labels::asked_each`), and what has no name there is left out. No kept
  folder is found, nor what is in it: another program answers the workspace what everyone may read,
  so it could not name a private page to its owner either. Until the names of the folders an earlier
  build made are read (`by-name-whole`) it is refused, since a partial answer reads as no such thing.

Every other query leaves out what sits within another account's kept folder (Kept folders, above).

## A program's rename

When the roster renames a program, the kernel calls `renamed(from, to)` and the workspace writes two
rows of `program-name/` (`store::Renamed`) and nothing else, however many entries, registrations and
levels name the program: each stays under the id it is kept by, holds its place, and is read and changed under the program's new id. Its former ids go on naming it.

## Levels kept before the one order

An earlier build kept each level's folders apart from its entries. An upgrade's walk moves those
rows into the one order, 100 a run, every level's folders first and then its entries. Until it ends
every op and query reads a row still kept apart where the walk will put it (`levels.rs`), so a level
reads the same before the walk, during it and after.

Where a child sits is said by its own row in `f/` or `e/`. A network that ran a build knowing only the
one order over rows still kept apart moved, removed and filed again what it could not see there, so an
`l/` row counts only where the child's own row names that holder and position and the one order does
not hold it there already. A folder renamed or described before the walk reaches it names the position
the walk will give it, and its `l/` row counts too. Every other one is read by nothing and dropped by the walk, which also takes
out each entry such a build left in a folder it deleted, as `sweep` does.

## Tables

`next` (the next folder's number), `f/` folders, `e/` entries by program and rest of path, `o/` each
level's rows in one order (holder, position, child), `l/` the rows a build before that order kept
with a level's folders apart from its entries (holder, 0 for a folder or 1 for an entry, position,
child), `n/` folders by parent and name, `by-name/` each folder everyone reads by its name from each
of its words on, `by-name-whole` how far the walk that fills it has come, `g/` registrations by program and rest of path, `registered`
the last registration number, `u/` Ungrouped by program and rest of path, `p/` each member's
resources by account and newest number, `s/` the programs that register every resource, `k/` each kept folder's owner by folder number, `h/` each program's keep hooks by its id,
`y/` each account's kept folders, `x/` whom each resource that ended in a kept folder is still kept for, by program and rest of path,
`d/` which end each ended address went with (the rest of the path that end named) and `c/` the places ends took each entry from, first to last, both by program and rest of path, `b/` those places by what held them (holder, position, child),
and `program-name/` which id each renamed program is kept under and runs as.
