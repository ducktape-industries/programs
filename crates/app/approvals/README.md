# approvals

The program `ducktape-industries/approvals`, which fills the `approvals` role: an account asks named people to sign one exact
op, and a signer signs it by approving, which sends that op as them in the same frame. Each
request is its own resource, linked as `duck://<network>/@ducktape-industries/approvals/<n>`, so a chat message, a
page or a task points at it, and the link carries the actions its reader may take.

## Requests

`Op::Ask { target, why, signers }` keeps a request and returns its number. `target` is
`Target::Op { program, payload }`, one op of a program, or `Target::Vote { role, op }`, an op of
the program bound to `role` through the validators' vote (valset `Vote(Motion::Role)`). The op's
bytes are kept as asked and never change: a different op is a new request. A request for an op
of `approvals` itself, or one naming no signer, is refused. `Target::sent` is the one place that
says which program an approval sends to and the op's bytes; the program sends exactly that, and
the app's host reads it to ask the person's yes for that op before it signs an approval.

A request is `Open` until its answers are in, then `Closed`, or `Withdrawn` by its asker. A
request for an op closes on its first answer, approve or decline; a vote closes once every
signer answered, each approving signer casting their own vote. Every answer is kept on the
request as `Answer { by, height, answered }`, where `answered` is `Sent` (the op waits on a
call), `Applied { height }`, `Failed { why }` or `Declined`.

## Who may call each op

- `Ask`: any account; the asker is the sender.
- `Approve { n }`: a signer of `n` who has not answered, while `n` is open, in a frame that
  signer signs and sends straight here (cause `Direct`, a signed origin). The op goes out as
  the signer, with the signer's key as its origin, through the kernel's approvals-role
  forwarding (core's README); the op's answer settles the signer's answer, and a refusal
  is kept as `Failed` rather than failing the frame.
- `Decline { n }`: a signer of `n` who has not answered, while `n` is open.
- `Withdraw { n }`: `n`'s asker, while `n` is open; answers already given stay.

## What it tells

Each request is attribution's object `approval/<n>` (`ducktape-industries/attribution`): the
asker as its author, each signer still to answer as mentioned, and, once someone answered, the
asker with the latest answer's outcome as a defined reason (`sent`, `applied`, `failed`,
`declined`), so an agent that asked is woken by each answer.

## Queries

- `Approval { n }`: the request, or null.
- `Waiting { signer, page }`: a page of the open requests a signer has not answered, oldest
  first, from an index kept as answers come in.
- `Asked { by, page }`: a page of the requests an account asked, oldest first.
- `LinkPreviews` and `LinkPreview { path, lines }`: the link contract every program shares
  (`store::labels`, `program::preview`); a request's preview carries its op as
  `PreviewBody::Op { program, payload }`, which a reader describes by that program's schema.
- `LinkActions { path, reader }`: what `reader` may do from the link now, as
  `program::preview::LinkAction { label, op }` with an op of this program: Approve and Decline
  for a signer still to answer an open request, Withdraw for its asker while open, none
  otherwise.

The program's name is held by the validators' vote, and no account changes it: a program that
sends as other accounts changes by the vote alone (`crates/system/programs/README.md`).
