# programs

the boot set's root: `programs`, the program that fills the programs role (its `Op`,
`Query`, `Reply`). It keeps the network's role table (`Query::Roles`): genesis fills it
from the roles each founding program names, and the validators' vote changes it by
publishing a program with the roles it fills (`Change::Publish`). Each block the kernel
asks `Query::At(height)` and runs what it answers, and on a roster change
`Query::Roles`; a client asks `Query::Roster`, what runs and is listed at the query's
own height. An update is a `Change::Set` of held code under a running id: the kernel
swaps the code and keeps the program's state and account, and `init` does not run again.
Each id, a program's or a view's, has at most one holder (`Query::Owner`): the
validators' vote for every id genesis founds and every id that ran, was listed or had a
change waiting before holders were recorded; for a free id, the first account to `Set`,
`Publish` or `SetView` it, from the block that change is scheduled. Only its holder or
the vote changes or cancels a change to an id, a removal keeps the holder, and `Own {
program, holder }`, sent by a holding account or the vote, hands it on to an account, a
list of accounts (any of which acts as the holder), an ownership group (any account the
ownership role's `InGroup` lists acts as the holder), a key (the account identity's
`OfKey` names for it acts as the holder) or the vote. A namespace, the owner of
`owner/name` ids, may be held too (`Query::Namespace`): genesis holds each founding
`namespaces` entry by the founder's key, else by the vote. A free id under a held namespace
is set by its namespace's holder alone, which then holds it, and `OwnNamespace { namespace,
holder }`, sent by its holder or the vote (the vote alone for an unheld one), hands it on.
Programs that let their
name's holder set something ask `by_the_vote_or_the_names_holder`. The types, rules and
`Programs` program are always built; a view links them with `program` off, and the
`program` feature adds the wasm exports. Its `tests/system.rs` founds ducktape's host
over the bytes `make wasm-programs` built and drives every system program

`Query::Sections { page }` lists running programs' code ids and custom-section
layouts at the query height. Its `PageResponse` is bounded by default and
resumes through `next`; `PageRequest::every()` explicitly requests all entries.
`SectionLayout::Module` carries names and payload offsets and lengths in each
code blob's body, `NoModule` means no module header or malformed section
boundaries, and `Unread` explains a missing blob or unreadable section name.
Only the selected page's codes are inspected, using header-sized reads and
section names rather than reading the whole code or its section payloads.
View-only entries remain separate in `Query::Roster`.

`Query::Landed { page }` lists the changes that have landed, newest first: each one's height,
the time of the block that took it in, the name it landed under, the change itself (`Change`, so
its verb, code and names read from it) and the code it replaced, who scheduled it (null for the vote) and in which block and at what time, and what its
code says it was built from. A change is listed once a fold takes it in: each schedule books
`Op::Fold` (anyone) with the scheduler at the change's height, so the fold runs in the block the
change lands in and its time is that block's. A cancelled change is never listed. Changes that
landed before this record was kept are not listed. The Releases view counts them.
