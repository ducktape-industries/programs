# profile

`ducktape-industries/profile` is a network's own profile: named entries, each a text or a blob the program holds, such as the network's logo. Every ducktape network founds it under the same id (`crates/sdk/founding/founding.toml`), so an app reads any network's logo the way it reads its own. The validators' vote names the ownership group whose members write it; anyone reads it.

## The network mark

The program ships `profile-view`. Its headless half reads `Entries` for `logo` on connection and again after changes. It passes the digest of the stored picture or an explicit clear to shells advertising `host.network_mark`. A failed read is not a clear. Other shells can still use the profile screen. The shell does not need to understand this program's entries or watch its tables.

The screen reads `Kinds`, `Owners` and ownership's `InGroup` before offering edits. The program still authorizes each write. Picking a file puts its bytes on the network; only after the network holds the blob does the view submit `Set`, followed by `Taken` on the blob's original custody. Pictures are drawn from the network, never from the file picker. `Clear` removes the logo without changing any other entry.

## Entries

A profile takes the names `kinds()` lists (lib.rs), each with the kind of value it takes:

- `logo`: a blob whose media type starts with `image/`.
- `bio`: a text.

A new kind of information is a new name added at the end of that table. A name is never renamed, given another kind or removed, and `Value` (a text, or a blob with its media type) and `Kind` never gain a variant.

## Compatibility

The profile carries no version number. What keeps every app and every network readable to each other is that its shapes only grow:

- A live op, query, reply or stored type never changes: no variant is reordered or removed, and no field is added. A new need is a new op or a new query.
- `Entries` answers null for a name this network's code does not take, so an app newer than the network shows what it shows for no entry.
- `Kinds` answers the names this network takes, so an app offers to set only those.
- The tests pin the bytes each shape encodes to, the variants of each enum and the name table, so a change in place fails them.

## Tables

- `e/` (name) → `Entry { value, set_by, height }`: the value, the account that set it and its block.
- `owners` → the ownership group whose members write the profile.

## Ops

- `SetOwners { group }`, the validators' vote: names the owners group. The vote reaches the profile only through the role `profile` it fills, as valset's `Role` motion: founding binds the role, and a running network binds it with `Change::Publish`, which only the vote sends. A group ownership does not hold is refused. Until the vote names one, no one writes the profile.
- `Set { name, value }`, a member of the owners group: sets one entry. A name the profile does not take, or a value not of its kind, is refused. A blob value names a blob the network holds, which the profile holds on the entry's line, letting go of the blob that line held; a blob the network does not hold is refused.
- `Clear { name }`, a member of the owners group: removes one entry and lets go of the blob on its line. A name the profile does not take is refused, and an entry with no value writes nothing.

## Queries

- `Entries { names }`: each asked name with its entry, in the order asked; null for none.
- `Names { page }`: a page of the names that hold a value, in name order.
- `Owners`: the owners group, or null.
- `Kinds`: every name the profile takes and its kind, in the order they were added.

## Blob lines

A blob entry's line is its name followed by one 0 byte. No name holds a 0 byte, so no line is a prefix of another: clearing `logo`, which lets go of the lines under `logo` and a 0 byte, never lets go of the blob a later `logo-dark` holds.
