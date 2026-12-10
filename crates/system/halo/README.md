# halo

halo is what every halo runs, as chain state:
- the lanes halo carries, each a name with its wire id, the class its streams are served at most, whether it is served and whether the founding pinned it;
- the nodes that list themselves by their own key (`register`), naming the account they ask to be owned by, a peer hint and never a seat, and the owner each has once that account claims it (`claim`);
- what each node's computer can do, as the node tells it (`describe`), and what its owner rules for it: the grants it takes (`allow`) and whether the chain places on it (`attach`), read together by `hosting`;
- each program's grants row, which the validators' vote sets (`grants`): the capabilities its node code is handed and the other programs its node signature may reach besides its own. A program's node code rides the program's own wasm as its `halo_call` entry, and a node runs it from the program's live code in programs, so one programs Set moves chain and node code at one height;
- the halo code the validators' vote approved for each program before node code rode its program's wasm (`code`), kept until every node follows slots;
- the optional grants the vote names for a program (`optional`), handed beyond its row on each node that takes them;
- each program's placers (`placers_of`): the ownership policy whose admitted accounts place that program on attached nodes;
- the slots: a program placed on a node within its grants row and the grants the node takes, in the folder it names, with its terms; a slot answers its program's live code in programs. A program's slots list by node (`slots_of`), and its slot on one node answers alone (`slot_of`); a slot keeps its id when it is placed again on the same node, and a new slot gets a higher id than every slot before it.

A node's owner says what the node runs. A node takes the grants its owner allows that its computer can do; a new node takes every default grant but `shell` and does not let the chain place on it. Where its owner attaches it, each program's placers and the validators' vote place, rule terms and take slots away beside the owner. Where a sender both owns an attached node and is admitted by the chain there, it acts for the chain. A new slot the owner places takes calls only from the owner, through a want naming the node's own label `node=<key hex>`; the owner changes only who may call it, and labels, `reserved` and calls from anyone are the chain's to rule on an attached node. A program is placed only once the vote has set its grants row, and only on a node that takes every grant the row names; narrowing what a node takes, by its owner or by what its computer tells, takes away each slot whose row names a grant it no longer takes.

A lane opens, changes or closes by the validators' vote, or by the program its name is namespaced under (`<program>/<name>`), or under a name that program had before a rename. A program's rename moves halo's rows for it to its new id in the rename's block: its approved code, grants row, optional grants, placers and slots, each slot keeping the folder it ran in (its old name, where it named none), so its node relaunches it over the same local state. halo refuses the rename while it already keeps rows for the new id, or while placements kept in the old shape wait for Migrate. No vote pauses or closes a pinned lane, and an id is never handed out twice. A code is approved (`code`) only while the blobs role holds it as a `program` blob, so every node still on that path can load it. A node that never told what its computer can do can do every grant but `screen` and `input`, which only a computer that names them hands out. A node asks the carrier for its `Slots`, each slot with its program's grants row; a slot whose program has no row is left out, alone. Every listing is paged, the grants rows (`grants_of`: the programs a node can host) and the approved codes (`codes`) among them.

## Who may call each op

- `open`, `set`, `close`: the validators' vote, or the program the lane's name is namespaced under, or under a name it had before a rename.
- `register`, `leave`, `describe` (carrier): the node's own key.
- `claim`: the account the node's own `register` asks.
- `allow`, `attach`: the node's owner. Turning `attach` off puts every slot on the node back on the owner's terms, so no label, reservation or caller the chain ruled there stays.
- `place_on`, `terms`: the node's owner; on an attached node also the program's placers or the vote. The owner changes only a slot's callers, to one or more accounts.
- `unplace`: the node's owner or the node's own key; on an attached node also the program's placers or the vote.
- `grants`, `code`, `optional`: the validators' vote.
- `placers_of`: the validators' vote, or the program it names.
- `placers`: retired, refused for everyone.
- `migrate`: anyone. It moves old-shape placements to slots, then the one network-wide placers policy to each program with approved code, then gives each node listed before owners ruled it the grants its computer accepts and lets the chain place on it, so nothing changes for it, and gives each program with approved code and no grants row a row with that code's grants. Until then a node reads as it did.
