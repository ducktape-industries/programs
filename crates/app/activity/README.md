# activity

the hook the kernel tells of every frame a block carries
([roles.md](../../../docs/roles.md), "Hooks"): it keeps each frame an account acted in (its
place, time, signer, target and whether it applied) newest first by that account (`Sent`, and
`Acted` with each signer's whole key), and
counts the account's frames by program (`UsedBy` answers the accounts asked, `Used` pages through
all) and by the hour of each UTC day (`Days`), so a
reader adds a day up by its own midnights. Every frame, and every frame by signing key, is the
node's to list (`/v1/blocks`, `/v1/activity`), and `Frames` says so. The frames are kept many to a
stored row (`Map::packed`), since nearly all of them are the nodes' own and look alike. A program's rename writes two
rows (`store::Renamed`) and moves no count: both answer each count under the id its program runs
under now, and `Migrate` and `Index` have nothing left to do. `CountDays` counts the days of the
frames kept before `Days` was; an upgrade walks it by itself (`src/upgrade.rs`). explorer-view's
lists of what an account did and its grid of days are its rows
