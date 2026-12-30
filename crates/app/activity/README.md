# activity

Every op somebody signs and sends is written down here under their account: which block, when, which program it
went to, and whether it applied. So whether something went through is read, not asked.

It holds what an account signed itself. An agent signs nothing: its ops are sent for it, so its list is empty,
and what it did stands in its conversations (harness's `gists`, or `frames` for every word). It says which program an
op went to, not what the op said: that is with the program.

## Did it go through

Mina says she approved the request, and nothing happened:

1. `{"sent": {"account": 3, "page": {"after": null, "limit": 20}}}` lists what she sent, newest first. An op at the time she
   means, to the program it was for, with `applied` true, went through; look in that program for what it did.
2. `applied` false: it was refused and changed nothing. The tool `network_activity`, with that row's `height` and
   `position`, says why, as long as a node still has the reason.
3. No row: it was never sent. Her app was offline, or she closed what would have sent it. Ask her to send it again.

Where you know the place, `sent_at` answers that one row, and it stays when the nodes have dropped the block it was in.

An approvals request she ran shows as an op to the program the request was about, so check that one before you rely on
it.

## How much, and when

`days` counts an account's ops by the hour of each UTC day; add them up by the midnights of whoever asks. `used_by`
counts them by program for the accounts you name, and `used` for everyone; `sent_to` lists the ops behind one of those
counts. A computer's own account sends most of what there is, so a big number says that a node runs, not that
somebody is busy.

# Inside activity

The hook the kernel tells of every frame a block carries
([roles.md](../../../docs/roles.md), "Hooks"): it keeps each frame an account acted in (its
place, time, signer, target and whether it applied) newest first by that account (`Sent`,
`SentTo` for those that went to one program, `SentAt` for the one at a place of the chain, and
`Acted` with each signer's whole key), and counts the account's frames by program (`Used`, `UsedBy`)
and by the hour of each UTC day (`Days`). Every frame, and every frame by signing key, is the
node's to list (`/v1/blocks`, `/v1/activity`). The frames are kept many to a
stored row (`Map::packed`), since nearly all of them are the nodes' own and look alike. A program's rename writes two
rows (`store::Renamed`) and moves no count: both answer each count under the id its program runs
under now, and `SentTo` finds the frames of every id it ran under.

Beside each count stands the list of what it counted: the places of an account's frames by program (`rules::SENT_TO`),
under the same first id, so a page of `SentTo` reads the rows it answers and no other, however many the account sent
elsewhere. An upgrade counts the days of the frames kept before `Days` was, and lists those kept before `SentTo` was
(`src/upgrade.rs`). Until all are listed `SentTo` is refused, since a part would read as the whole.

A build from before `Renamed` moved the counts at a rename and left each frame the id it called, so the upgrade asks
the programs role for the renames that landed, follows each as if it had been then, and puts the counts that stand
under a later id under the first. A frame listed before activity knew of such a rename stays listed under the id it
called, and `SentTo` reads the lists of every id the program had together (`Renamed::every_id`). There can be millions
of those, and a walk that moved them slowed every block of duckpond (moves' README, "Adding a walk", 3). The programs
role tells no rename of a program that was taken off, so such a program's list may be shorter than its count.

explorer-view's lists of what an account did and its grid of days are its rows. Any other screen asks what an account
sent by the `activity` trait (`crates/traits/activity`, `by_trait.rs` here), whichever program lists it.

## The network_activity tool

activity answers the agent tool itself: its tool file (`crates/app/activity/tools/network_activity.toml`, `tool_answer::FILES`,
its `Program::TOOL_FILES`) comes with its code, so harness offers it to every agent with no word of activity in harness.
It sends `Op::Tool(ToolOp::Did)`, and `ToolSaid { json }` is the JSON text it shows (`src/tool_answer.rs`). Without a place that
is a page of `Sent` with the account by its name. With a height and a position it is why that op did not apply: only the
nodes keep that, so activity asks one over the egress trait, at the service `node`, and answers once it has, blocks
later. That wait is why it is an op and why activity is an `Awaiting` program, though it changes nothing (the tool
file's `kind = "looks"`). Where nobody has opened a node as egress's service `node` the question is refused, and the
list still answers.
