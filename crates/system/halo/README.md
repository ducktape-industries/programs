# halo

halo is what every halo runs, as chain state:
- the lanes halo carries, each a name with its wire id, the class its streams are served at most, whether it is served and whether the founding pinned it;
- the nodes that list themselves by their own key (`register`), naming the account they ask to be owned by, a peer hint and never a seat, and the owner each has once that account claims it (`claim`);
- the placements: a program's halo code placed on a node, with the capabilities it grants and, where it grants `listen`, the ports (tcp or udp) its residents bind, answered by `listening`; no port of a node is held by two placements, and a placement's ports go with it.

A lane opens, changes or closes by the validators' vote, or by the program its name is namespaced under (`<program>/<name>`). No vote pauses or closes a pinned lane, and an id is never handed out twice. A node is owned only when both agree: the account it asks for claims it, and a new owner cannot claim a node that still holds placements, which the node takes away first, as it does when it leaves. A node's owner decides what runs on it: only that owner, or the vote, places on it and sets the grants, and the owner, the node itself or the vote takes a placement away. Every listing is paged.
