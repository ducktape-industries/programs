# halo

halo is what every halo runs, as chain state:
- the lanes halo carries, each a name with its wire id, the class its streams are served at most, whether it is served and whether the founding pinned it;
- the nodes that list themselves by their own key (`register`), naming the account they ask to be owned by, a peer hint and never a seat, and the owner each has once that account claims it (`claim`);
- the halo code the validators' vote approves for each program, with the capabilities it needs;
- the optional grants the vote names for a program (`optional`), which its code is handed beyond its own on each node whose computer accepts them;
- the slots: a program's approved code placed on a node within the grants its computer accepts, in the folder it names, with the terms the placement ACL rules.

A lane opens, changes or closes by the validators' vote, or by the program its name is namespaced under (`<program>/<name>`). No vote pauses or closes a pinned lane, and an id is never handed out twice. A node is owned only when both agree: the account it asks for claims it; the owner is the record of who admitted the machine. A code is approved (`code`) and placed (`place_on`) only while the blobs role holds it as a `program` blob, so every node told to run it can load it; a founded network starts with the codes its founding packed, and each is placed only once it is held. A node that never told what its computer accepts accepts every grant but `screen` and `input`, which only a computer that names them hands out. The placement ACL (`placers`) or the vote places, rules terms and takes a slot away, and the node itself takes its own away. Every listing is paged, the approved codes (`codes`) among them.
