# valset

the other boot programs, the same shape: types always built, the wasm exports behind
`program`. valset holds the members and runs their rules: enroll (by invite or an open
door, with the halo address other members dial), a member moving its halo address,
leave, and the validators' vote on members, the door, and an op of the program that
fills a role (`Motion::Role`: programs changes, which include publishing a program with
the roles it fills, and halo's lanes).

`HaloCleared` names members with no direct halo address in key order for node and
egress seating. A founding validator may start without an address: only in genesis,
an empty `Member.halo` means none was supplied. Every supplied address is validated.
After genesis only a member's own signed `ClearHalo` clears its direct address,
preserving any previous registration and its membership. `SetHalo`, re-enrollment,
leaving and removal erase the mark. A core pin or program Set opts no member in.
