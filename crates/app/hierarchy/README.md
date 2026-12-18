# hierarchy

`ducktape-industries/hierarchy`, shown to people as Workspace, keeps the one hierarchy every account of the network shares: folders,
and entries that name resources, each placed under the top, a folder or another entry, in its own
place among its siblings. Everyone sees the same hierarchy. A resource no entry names is Ungrouped;
the views find Ungrouped by asking `where` about the resources their own program lists, a page at a
time. Its id ends in its crate's name, `crates/app/hierarchy`, as founding maps every id to its crate
(`ducktape-industries/workspace` is the agent tool-call program's, `crates/halo-extension-workspace`). The program
names itself by `ctx.env().program`.

## What it keeps

- **Folders**, by number from 1: a name (not blank), a one-line description of what belongs in it,
  the folder it sits in (or the top), its position, and who changed it last in which block.
- **Entries**, by address: the folder or entry it sits under (or the top), its position, and who
  filed it last in which block. Any entry may hold entries, as a sub-page sits under its page.
- **Levels**: under each parent, its folders and entries in one order, as they were placed: a folder
  may sit before or after an entry. A position is a byte string strictly between its neighbours' (`crates/app/hierarchy/src/order.rs`), so placing a row writes that
  row alone and never renumbers its siblings.

## Addresses

An entry's address is the resource's duck:// path on this network without `duck://` and the
network, as `ducklink::path` writes it: `chat/general`, `@ducktape-industries/pages/7`. A program
cannot name its chain, so the address carries none, and a view turns it into a link with
`ducklink::on_chain`. Only the one spelling is taken: an address that ducklink reads back into
another spelling (a full `duck://` link, an empty segment, a needless escape) is refused, so one
resource is never filed twice under two spellings. What the rest of the path means is the named
program's; the workspace keeps it as written and reads nothing from that program. An entry is keyed
by its program and the rest of its path, so a program's rename finds its entries by that key.
An address whose program the programs role has renamed is read under the id it runs as now (its
`Renames`) in every op and query, before any rule sees it, so an address written with the former
id after the rename lands on the key the rename moved that program's entries to; `where`, `holds`
and `trails` answer each address as it was asked.

## Ops

Every op is for any account of this network. An account of a linked network (its number carries
`abi::FOREIGN`) is refused: the hierarchy is this network's own.

- `create_folder {name, description, parent, spot}`: a folder under the top (`parent` null) or a
  folder, at `spot` among what sits there. Returns its number.
- `rename_folder {folder, name}`, `describe_folder {folder, description}`: the same text writes
  nothing.
- `move_folder {folder, parent, spot}`: never into itself or a folder it holds.
- `delete_folder {folder}`: refused while it holds a folder. The entries it held answer Ungrouped
  from then on, and filing one again places it anew; nothing walks them.
- `file {filings}`: each `{address, parent, spot}` in order, the parent the top, a folder or an
  entry; an address already filed moves. An address not in its one spelling, a folder that does not
  exist, or an entry put under itself or an entry it holds refuses the whole op.
- `unfile {addresses}`: each is Ungrouped again; the entries under it stay under it.
- `file_by_path {address, folders}`: files the address last in the folder the names lead to from
  the top, making each missing folder last among its siblings, where a name taken twice leads to
  the folder made first. With no names it files at the top. A view's create dialog and an agent use
  it to place a new resource whose name a person wrote with `/`.
- `migrate_order`: retired, and refused. It once moved each level's rows, kept with the folders
  apart from the entries, into the one order; its place is kept so its number is never reused.

A `spot` is `first`, `last`, `after` a sibling or `before` one, a folder or an entry alike, under
the same parent; a sibling under another parent is refused. `last` is after everything there, so a
new folder made last goes after the entries already there.

## Its role

The program fills the `hierarchy` role (`hierarchy::ROLE`). A founding founds it in that role
(`crates/sdk/founding/founding.toml`): chat, pages, task and the sidebar read it, so the founding
catalog names it among their needs. On a network founded without it, the validators' vote gives it
the role by publishing it with that role. A program that files resources of its own reaches it through
`ctx.env().role(hierarchy::ROLE)`, never by its id, and its messages file as that program's own
account, as any account's ops do. task files a task opened under a parent this way
(`crates/app/task/README.md`).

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
- `arrivals {after, limit}`: the entries filed since arrival number `after`, oldest first, at most
  `limit` of them (the store's page if omitted), and `last`, the number the newest arrival took.
  An entry's first filing takes the next number; moving it keeps it; unfiling drops it, and filing
  it again takes a new one. `limit` 0 answers `last` alone, so a reader starting fresh begins at
  the end without reading what came before.

## A program's rename

When the roster renames a program, the kernel calls `renamed(from, to)`: every entry whose address
names `from` takes the same path under `to`, keeping its place, and every entry under an entry that names
`from` moves under its new address, whether that entry is filed or not: a level keys its rows'
holder entry by program and rest of path, so one prefix scan finds them all. Each moved entry keeps
its arrival number under its new address.

## Tables

`next` (the next folder's number), `f/` folders, `e/` entries by program and rest of path, `o/` each
level's rows in one order (holder, position, child), `n/` folders by parent and name, `arrived` the last
arrival number taken, `a/` each arrival's address by number, `r/` each filed entry's arrival
number by program and rest of path.
