# approvals

The program `ducktape-industries/approvals`, which fills the `approvals` role: an account
suggests one exact op, or several run as one, for named people to run themselves. approvals sends no op: a signer runs
the op from their own app, signed with their own key, and records here that they did. Each
request is its own resource, linked as `duck://<network>/@ducktape-industries/approvals/<n>`,
so a chat message, a page or a task points at it, and the link carries the actions its reader
may take.

## Requests

`Op::AskFrom { target, why, signers, from }` keeps a request and returns its number. `target` is
`Target::Op { program, payload }`, one op of a program, `Target::Ops([{ program, payload }, ..])`,
several ops of any programs that a signer approves once, or `Target::Vote { role, op }`, an op of
the program bound to `role` through the validators' vote (valset `VoteSince`, a `Motion::Role` and
the block before the one it was asked in, so a signer who approves as others' votes carry it casts none
for it again). The ops'
bytes are kept as asked and never change: a different op is a new request. A request for an op
of `approvals` itself, one of several ops that names none, or one naming no signer, is refused.

`AskFrom` is judged as it is asked, because whoever asks can still mend it and a signer cannot: an
Approve on bytes nobody can read is refused to the person who pressed it. Each op must read as an op
of the program it goes to, by the schema that program's code carries now; a vote's op goes to the
program that fills `role`, and a role nothing fills is refused with the ones that are filled, since what
the validators decide of their own (a member, the door, the web app, a limit) is no role's op but the
validators program's own `Vote`, which its `Ask` asks of everyone who casts one. For the same reason
the role of the validators themselves is refused: a `Vote` around the vote would pass and its op be
refused. A signer must be an account somebody signs for, not a program's own, a resource's or another
network's, nor a validator's computer, whose manager the refusal names. Every signer of a vote must
cast one of the validators' votes (`valset_contract::voters`): the refusal names the accounts that do.
Whether the program will take the op when it is sent is that program's to say, then. A program whose
code carries no schema has its bytes kept as they came. A choice is not judged so, whichever op asks it:
a program words its own and says who answers it.

`Target::sent` is the one place that says which program a signer sends to and the op's bytes.

A signer decides on what the request says, having seen none of the work behind it, so a request says
two things beside its op:

- `why`, in lines. The first is its headline (`approvals_contract::headline`), what changes once they
  approve, and it names the request wherever one line of it is shown: a link's label and preview, a
  list's row. The lines under it say why it is needed, what happens if they don't approve and how it
  can be undone. A why of one line is all headline.
- `from`, the `duck://` link of the message, task or page the request came from, on any network. The
  request's view shows what it names and opens it, and `LinkOrigins` reads it. A `from` that is no
  such link, or that names a program and nothing in it, is refused. approvals does not look whether
  the thing is there.

`from` is kept beside the request (`from/`), since a request's own row never changes shape. `Ask`
takes no `from`, so it takes a program's own choice alone, worded by the program and answered to it,
and refuses every other target: no other request reaches a signer without saying where it came
from. Requests kept from before have none.

Whether an account's signature is the one an op takes is known only once the op is sent: nothing tries
an op beforehand. So `AskFrom`'s description has whoever asks send the op itself first and ask whom its
refusal names, and a signer whose own Approve is refused for want of someone else's signature hands the
request on, `PassOn { n, to }`. It stays the same request, with the op, the why and the link it was
asked with: those named are its signers in the passer's place, and who handed it on to whom is kept
beside it (`passed/`) and answered by `Numbered`. Nobody who handed it on is asked again, so it goes
round in no circle.

An op may rename the very thing it names, and a program says what a thing is called now and not what it
was. So a signer may record their answer with the names they read, `RanAs { n, called }`: each by its
program and its path in it, as its link has them (an account's is `identity` and its number). The first
signer's are kept beside the request (`called/`), and `Numbered` answers them. Those that come once a
vote's op applied are not, since they may be the new ones.

The ops of `Target::Ops` run in order as one op of the kernel's `$bulk`: the first one refused
undoes the ones before it, so the request is approved whole or not at all, and no part of it can
be approved alone. The kernel refuses a `$bulk` step that waits on another program's answer (an
egress request, a compute run). approvals cannot tell such an op from its bytes, so it keeps the
request and the signer's Approve is refused: ask such an op alone.

A program that needs a person's yes or no on something of its own sends `Ask` with
`Target::Choice { program, key, approve, decline }` itself, as a message it emits: `key` is its
own name for the thing (secrets uses an ask's number), and `approve` and `decline` are two of its
own ops. One choice per program and key is open at a time. A signer answers by sending one of the
two ops to `program` from their own app, and `program`, in the frame where that op applies, sends
`Settle { key, by, approved }`, which records `by`'s answer as `Approved` or `Declined` and closes
the request. So the program that acts on the decision is the one place that says what was
decided: the signer sending the op without the card settles it the same way, and an op the
program refuses leaves the request open. `Ran` and `Decline` are refused on a choice.
`WithdrawChoice { key }` is the program's take-back when the thing goes, as `Withdraw` is an
asker's. Both are total for a key with no open choice: it is already settled or taken back, so
they write nothing and answer Ok. The asking program's own state then never waits on a row of
approvals, even after the role is filled by another program or a choice closed by a path the
program did not take. When that program is renamed its choices follow it, two rows written
however many are open (`store::Renamed`),
and when it no longer runs a signer may `Decline`, since nobody is left to settle the choice.

A request is `Open` until its answers are in, then `Closed`, or `Withdrawn` by its asker. A
request for an op or several closes on its first answer, ran or declined; a vote closes once every signer
answered, each signer casting their own vote, or as soon as the vote passes, whoever carried it.
The validators role owns that fact: valset sends `Decided { role, op, refused }` once the role's
program answered the op, and every request for that very vote becomes `Decided`, with the reason
where the op was refused, even one that had closed on its answers. A request that has not heard it
is found by its target's sha256, never by a walk. A signer whose own vote carried it still records
`Ran` on the decided request, since the two go as one bulk. Every answer is kept on the request as
`Answer { by, height, answered }`, where `answered` is `Ran` (the signer says they ran the op),
`Approved` (a choice its program settled) or `Declined`. `Sent`, `Applied { height }` and `Failed { why }` are retired: they told what an
op approvals sent itself did, and approvals no longer sends one.

Each answer is also listed under the account that gave it as it lands, so `History` reads one
account's answers newest first without walking every request. An upgrade lists the answers
given before approvals kept that list, and the vote requests open before it listed them by vote
(`src/upgrade.rs`).

`Ran` is the signer's own record that their op applied: approvals does not see the op, so the
asker checks the signer's frame before relying on it. The request's view sends the op and its
`Ran` as one, so there either both land or neither does. Sent apart, as the command line sends
them, and the view where the network takes no bulk of the two, the op may run and its record never
land: the request then stays open though the op ran.

## Who may call each op

- `AskFrom`: any account; the asker is the sender. Refused `invalid_input` for a `from` that links
  nothing in a program, for bytes that are no op of the program they go to, for a role nothing fills,
  for the validators' own role or a program that does not run, for a signer nobody signs for, and for a
  vote's signer who casts none.
- `Ask`: a choice alone, any other target refused `invalid_input` with the op that takes it. A
  `Target::Choice` comes only from `program` itself, as a message it emits; refused `unauthorized`
  from anyone else, and `wrong_state` while that program's choice `key` is open.
- `Ran { n }`: a signer of `n` who has not answered, while `n` is open or decided; refused on a
  choice. It stays refused for the second of two signers, and for one signer's second device,
  because their op and its `Ran` go as one bulk and that refusal is what undoes the second op.
- `RanAs { n, called }`: whoever may send `Ran { n }`, as they may.
- `PassOn { n, to }`: a signer of `n` who has not answered, while `n` is open. Refused `invalid_input` on
  a vote, which each signer casts themselves, and on a choice, whose program says who answers; for a `to`
  that names nobody, the sender or an account nobody signs for; and `wrong_state` for one who handed `n`
  on before.
- `Decline { n }`: a signer of `n` who has not answered, while `n` is open; refused on a choice
  whose program runs. On a request declined already it writes nothing and answers Ok.
- `Decided { role, op, refused }`: the program that fills the `validators` role, as a message it
  emits. It closes a page of requests a call and books itself for the rest.
- `Voted { role, op, came }`: the same program. `GoesOn(call)` is `Decided` for an op whose work goes
  on: each request then ends with that call. `Dropped { why }` says the motion can no longer pass,
  and ends the requests every signer already answered.
- `Settle { key, by, approved }`: only a program, as a message it emits, for a `by` among the
  signers of its open choice `key` still to answer; with no open choice `key`, nothing and Ok.
- `WithdrawChoice { key }`: only a program, as a message it emits; with no open choice `key`,
  nothing and Ok.
- `Withdraw { n }`: `n`'s asker, while `n` is open; answers already given stay. On a request taken
  back already it writes nothing and answers Ok.
- `CarryOn`: any account: the next page of what an upgrade began (`crates/sdk/moves`); nobody has to send it.

An answer or a take-back that comes after a request is over is refused `wrong_state` with how it
ended: who answered it, what and at which block, that its asker took it back, or that the vote
passed.

## What it tells

A request asked by a call, as an agent's is, ends that call: with the answers once it closes on them,
as taken back where it is withdrawn, and for a vote with what the vote came to, however long after
its signers cast it. What ends the call is not told again by notice (awaits' `Waited` says whether a
call waits); an asker that signed its own `Ask` has only the notice, and what comes before the end, a
vote's signers having answered, is a notice to both.

Each request is reported to whichever program fills the `notifications` role (attribution,
where a founding seats it; none, and no one is told) as the object `approval/<n>`, at the
strength of an account's addressed act, since a request names its signers: the
asker as its author, each signer still to answer as mentioned, and, once the request closes on
its answers, the asker with a `Result` whose detail names every answer in order, each as its
word and its signer (`ran by 15`, with that they sent the op themselves, so its asker sends nothing;
for a vote, `ran by 15, declined by 18`), and once a vote passed
says so and whether its op applied or why it was refused. An outcome told before another one, a
vote's signers all answered and then its op refused, is withdrawn as the later one is told, because
a relation that stands is told once. Each change names as its actor the account whose op made it (the
asker for `Ask`, `AskFrom` and `Withdraw`, the signer for `Ran`, `Decline` and `PassOn`, the `by` a `Settle`
names), so the signers hear an ask and the asker hears the outcome from the account that gave it; an
agent harness runs is woken by both.
`Words { change }` words each notice for the role: `<asker> asks you to approve` to a signer,
`<signer> <answer> what you asked` to the asker, with the request's why, opening the request. Once
the validators' vote is `Decided` the asker's says that the vote passed, or that it passed and its op
was refused, with the refusal.

## Announced

approvals announces each request at the subscriptions role, at its own address
(`@ducktape-industries/approvals/<n>`), in the words of what was asked for
(`crates/app/subscriptions/README.md`), each in a run of its own in the next block, so nobody who hears
of it can undo an answer:

| Kind | When | By | Settles |
|---|---|---|---|
| `asked` | the request is made | its asker | no |
| `ended` | nobody is waited on for it any more: it was answered, a no included, or the vote it asks for passed | who answered last | yes, closed |
| `withdrawn` | its asker took it back | its asker | yes, closed |

So a request is over here as its last signer answers, while the call that asked a vote ends with what
that vote comes to. Passing a request on says nothing: somebody is still waited on. None of them asks
its owner to look, since the notices above tell whoever it concerns. `LinkEnds { paths, page }`
(`store::ends`) answers a task that waits on a request: `Comes` while it is open, `Came` with how it
stands after, and null for a path that names none.

## Answering without the app

A signer on the `ducktape` command line reads the request, reads its op, runs it, and records
that:

1. `ducktape query ducktape-industries/approvals '{"approval":{"n":<n>}}'` answers its
   `target`: `op` names a program and its op's bytes in hex, `ops` lists several of those,
   `vote` names a role and its op's bytes.
2. `ducktape decode <program> <hex>` prints those bytes as the op's JSON, read by the program's
   live schema (for a vote, the program bound to the role, which `ducktape status` lists).
3. `ducktape op <program> '<that JSON>' --land` runs it; a vote is
   `ducktape vote role <role> <file holding the bytes>`. The ops of `ops` run as one from the
   request's link; sent one by one from the command line, a refused one leaves those before it.
4. `ducktape op ducktape-industries/approvals '{"ran":{"n":<n>}}' --land` records it, or
   `'{"decline":{"n":<n>}}'` declines it. Where step 3 was refused because the op needs someone else's
   signature, `'{"pass_on":{"n":<n>,"to":[<account>]}}'` hands the request to the accounts the refusal
   names.

## Queries

- `Approval { n }`: the request, or null.
- `Waiting { signer, page }`: a page of the open requests a signer has not answered, oldest
  first, from an index kept as answers come in.
- `WaitingFor { signer, page }`: the same requests as `OpenRequest { n, asker, why, height }`,
  without their ops, so a list of them weighs the same whatever anyone asks in one.
- `Numbered { requests, page }`: of the requests named, each one's op or ops, the link it came from,
  what the first signer to say so read the things its ops name as, who was asked and handed it on, and
  the block it last moved in with that block's time, as
  `Suggestion { n, target, from, moved, called, passed_on }`: what a list draws beside `OpenRequest` and
  `AnsweredRequest`. A list asks it once for the requests it has not read yet, many to a question, since
  the op and the link never change, and once more for one that was signed since, which has its `called`
  then. `called` is empty where no signer said, and `moved` is null for a
  request taken back or decided, whose own block no answer says, and for one that has not moved since
  approvals began keeping that time. A number with no request is left out.
- `Asked { by, page }`: a page of the requests an account asked, oldest first.
- `History { signer, page }`: a page of the answers an account gave, newest first by the block
  of the answer and then by the greater request number, each as
  `AnsweredRequest { n, asker, why, height, answered }`: the request's number, asker and why,
  and the block and kind of that account's own answer. It carries neither the request's op, which
  `Numbered` reads, nor its state or other answers, which `Approval { n }` reads. A request another signer closed, or
  its asker withdrew, before the account answered is not in it.
- `LinkPreviews` and `LinkPreview { path, lines }`: the link contract every program shares
  (`store::labels`, `program::preview`). A request's preview has its why's first line as title, who
  asked it and how it stands as caption, and its op as `PreviewBody::Op { program, payload }`, which a
  reader describes by that program's schema; several ops as `PreviewBody::Words` saying how many and
  of which programs.
- `LinkOrigins`: the link each of a page of requests came from, asked by their paths as
  `LinkPreviews` is; null for one asked with no `from`.
- `LinkStatus { path }`: how the request stands once answered, as
  `program::preview::LinkStatus { word, tone }`: `Approved` (good) or `Declined`
  (danger) for a request for ops or a choice, `Passed` (good) or `Refused` (danger, its op refused)
  for a vote that passed, `Answered` (quiet) for a vote every signer answered that has not,
  `Withdrawn` (quiet);
  null while it is open. A reader shows it as a badge.
- `LinkGlances`: the contract by which a program says what stands in it now for whoever reads it
  (`store::glance`), in the few words beside its name: for the empty path, how many requests wait on the
  reader, as `Waiting` lists them, marked due; nothing for any other path or when none waits.
- `Panels { account, rows }`: what of it stands on a phone's home screen (attribution's "At a glance",
  `panels.rs`), asked by the notifications role alone: how many requests wait on the account and the
  newest of them, each with who asked and since when, opening itself. It carries no press that approves,
  since a signer reads the op first, and one that declines (`clears`, a `Decline`), but for a choice,
  whose no is another program's op. It is not there while none waits.
- `Asks { account, rows }`: the same requests among what waits on the account in every program
  (attribution's "What waits on you"), each with the whole of why it is asked: its first line as the title
  and the rest under it. approvals registers this and its panel (`RegisterAsks`, `RegisterPanels`) as
  this code is Set and with each request asked.
- `Choice { program, key }`: the number of the open request in which that program asks its choice under
  `key`; null once it is settled or withdrawn. The program's own screen of what is being decided links
  its reader to the request by it (`crates/app/secrets-view`).
- `LinkEnds { paths, page }`: what ends a wait on each request its paths name ("Announced", above).
- `LinkStandings`: the contract by which a program says how what its links name stands
  (`store::standings`), which a link's card and a thread's foot show. An open request waits on the
  signers still to answer, as `On::Account` for one and `On::Accounts` for several; an ended one is
  over in `LinkStatus`'s word. Its `since` is the time it was asked, last passed on, answered or withdrawn,
  whichever came last, kept beside the request from the first op that moved it after approvals began keeping it. A request that has
  not moved since stands as nothing. With `LinkActions` it is what lets a conversation open the
  request's card by itself for a signer (`crates/app/conversations-view`).
- `LinkActions { path, reader }`: what `reader` may do from the link now, as
  `program::preview::LinkAction { label, sends }`, the ops a reader sends in order, each once
  the one before it applied. For a signer still to answer an open request: Approve, which sends
  the request's op to its program and then `Ran { n }` here, and Decline; for several ops, Approve
  sends one op of `$bulk` whose steps are those ops and then `Ran { n }`; for a choice, Approve sends
  its `approve` op and Decline its `decline` op, to its program alone, which settles it, or Decline
  alone, recorded here, once that program no longer runs. Withdraw for its
  asker while open. None otherwise.

## View

`crates/app/approvals-view` lists the requests that wait for the reader
(`WaitingFor`), alike ones as one row, and the answers the reader gave (`History`), and approves or
declines several at once. It draws a request wherever its link opens: in a pane beside those lists,
or, where a narrow pane or a phone has no room for both, under a title row with Back and the way to
the lists; unfolded in a page's embed, or embedded in a chat message and chat's link preview, it is
the card alone. Its lists read what each request asks with `Numbered`, a page of requests at a time;
a card reads `Approval`, `Numbered`, `LinkStatus` and `LinkActions`, with the reader's own account, and sends each verb's ops through the host, so the
reader's own app signs them.
