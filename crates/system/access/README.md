# access

the program that fills the access role where the validators' vote binds one: who may write each
key another program names. A founding binds none, so on a new network ownership's policies alone
say who may write (an item handed over there answers to its new owner), and each rule a program
has beyond them it checks itself; the lists here are in force only while this program fills the
role. Until then `Set`, `Amend`, `List`, `Writers` and `Judge` are refused, naming ownership,
because an answer read off lists nobody goes by told askers that anyone may write what only one
account may; `Lists` still shows what is kept from an earlier time.
Before every op it executes, the kernel asks the target program what the op needs
(`Program::access`: a `Need::write(key)` or `Need::delete(key)` per key) and, with any
need, asks this program `access::Ask::Check { program, actor, needs }` (the kernel's alone,
which reaches `Program::kernel`; it is no `Op` of this program's). A
program keeps its owners itself and answers a key's owner and default list from what it
stores (`Program::resource`: `Resource { owner, default }`); this program keeps only the
lists set on keys (`LISTS`): `Op::Amend { program, key, add, remove }`, which says who comes and
who goes and changes the list as it stands, so two who change one key at once both stand;
`Op::Set { program, key, list }`, which says the whole list in place of whatever stands (both by
the key's owner or the program itself); and `Op::Move { program, from, to }`, by the program
alone, when a path is renamed. Every program an op or query names, and each program a list or an actor names, is
read as the id it runs under now (the programs role's renames), so an id a rename moved away
from reaches the same lists. A write is allowed by the nearest list at or above the key (its
`/`-separated ancestors, the key first), else that key's default, else anyone; a delete
also by the owner of any key above it, and drops the lists at and below it. Queries:
`List`, `Resource`, `Writers`, `Lists { program, page }`, and
`Judge { program, actor, needs }`, which judges any actor on another program's keys by the
function `Check` runs, `access_contract::judge` (null when it may, else why not), and drops nothing.
A program that must know whether an account may write a key of its own (forge `Admits`, harness
`MayStart` and `BindFor`) calls `access_contract::judge_own`, the same rule over the lists `List`
answers and the program's own `Program::resource`, never `Judge` about itself: `Judge` asks the
key's program for its owner, and the kernel refuses to ask a program anything while it is answering
a query on that stack.
It also keeps who may read each program (`READERS`): `Op::SetReaders { program, policy }`,
the validators' vote alone, sets the ownership policy that admits a program's readers, and
`Readable { reader }` answers the account a key or account acts as and each listed program
it may not read; `Readers { page }` lists them. A network with no read list answers every
`Readable` empty. [roles.md](../../../docs/roles.md), "Who may read a program", has who
asks it.
[roles.md](../../../docs/roles.md), "Who may write a key", has each program's keys
