# vote-view

Views that submit a validators' role vote read just that frame with `chain.tx` (no payload).
A preconfirmation is not the result, and an answer in doubt is none: until the block carries the frame, a change of the program it
wrote to wakes the reader (`Host::landed_by`), and once no block can carry it any more the reader asks
a last time. That program is the voter's, whichever fills the validators' role. A read that got no
answer (the connection went) says nothing of the frame: it is asked again at the next block. An app that holds a
write until its block (`op.held`) answers when it landed, so there the first ask finds it. An older app
does not, and a frame its block refused wrote nothing: the reader finds that refusal only at that last
ask.

The vote's own output says whether votes are still being counted. When it passed, valset is asked
what became of the op (`Decision`, by the motion): applied, refused and why, or not answered yet.
One refused is told to the hand here (`Host::failed`), since the vote's own op ran.
A decision answers a vote from the vote's own block on; a vote that names the last block its sender
knew (`VoteSince`) is answered by one others passed after it too, which valset then took no vote for.
The order of the receipts under the vote says nothing, and is not read. Missing evidence, or a
valset that has no such query, is "not confirmed", never success. The reader never sends a vote.
`submitted` answers one sentence for every vote that did not go through; `taken` tells one the
network refused from one it may still carry out, for a view that would take back what it set for it.

`Undone` is why what a view sent was not kept. Its `needs_press` says that the host refused the op only
because the press it came of was spent: the view asks for another press and shows no failure. Its
`is_declined` says that the person themselves declined it on the app's card: the view says nothing and
leaves what they were doing as it stood. `Undone::of` reads what the host answered, `Undone::at_the_end`
how the op ended once its last block passed.

`Waits` is the list of motions that waited as the person was shown it, and `Waits::vote` makes the vote
for one motion beside it. A motion that waited there is joined with the block the list was read at, so
where others passed it while the press was on its way the answer is how it ended, and nothing opens
anew. Any other motion is one the view proposes, a plain `Vote`. A view keeps the `Waits` of the list
it shows and does not read it again at the press: once the motion passed, a new list would hold no such
motion and the press would open it again. A valset from before `VoteSince` cannot read one, and the
vote that updates that valset is itself one people join, so `Waits::read` asks the running valset to
word such a vote (`program.describe`); where it cannot, every vote goes without a block.

## The votes that are open

`open::read` is every vote a network's validators have before them, for the pages that show votes
(crates/app/network-view, crates/app/software-view): what valset counts votes for (`Waiting`) and what it
asked people to approve (`Asked`), each once, by its motion's bytes. A `Vote` says who cast one, and its
`Request` who asked, what they said it brings, whom it still waits on and who declined. One nobody voted
for and everybody declined is none of the `votes`: valset keeps it only so that it can be asked again. It
stands apart, in `declined`, for a page that tells whoever asked what became of it. A motion of a
kind the view was built before stands in the list all the same, and reads as none (`Vote::read`). Its
`unasked` are the validators still to vote whose key is on no account: valset asks the person who manages
the account a validator's key is on, so for these nobody hears of the vote, and it can stand still with no
sign of why. A computer that joined by invite is one until somebody takes its votes on. Where the vote
waits for the reader, `answered_at` is the address of their request at whichever program fills the role
`approvals` (the trait's `Open`, by valset's `request_key`), so the way there opens the request itself and
not a list to look for it in.

A `Promote` that is open with the votes it needs seats a computer whose own word is still to come
(`Vote::waits_for_its_computer`). Any other change of validators that came too soon after others is open with
its votes until the next epoch opens (`Vote::from`; valset's README, "Who can follow a change of validators").
`ui::waits` has the one line every page says of each. A vote of another kind can be open with enough votes too
and wait for neither: one that a validator's leaving left with enough, and that valset can't carry out, such as
a vote that would unseat the last validator.

`counted` is only what valset counts votes for, a page at a time. A valset from before `Waiting` is asked
`Ballots`, which tells every kind of vote that valset knows. One from before `Asked` has asked nobody, and
`Open::asks` says so to a page that would start a vote there. `reads` says whether the running code reads an
op at all.

`ui` is what a page says of them where it offers something to vote on, so that a vote reads the same
wherever a person meets it: under a press that starts one (`ASK` names it), that it changes nothing yet and
who gets a request, or that it happens at once (`starts`), and for the open one how many agreed, whom it waits for, and the ways to the
reader's own request in Approvals and to the page that shows it whole (`open`, or `stands` under a heading of
the page's own). Where a vote has `unasked`, it names them and leads
to that computer's page in Nodes (`unasked`, its link `node/<the key in hex>`). Nobody votes on a page: a validator's person
answers a request in Approvals. Only where valset cannot ask them does Software cast their votes
(crates/app/software-view, `voting.rs`).

Most readers know no validators, only the people here. So whom a press asks is said by name: `Voters::asked`,
the people who vote for the network's validators as valset has it (its contract's `votes_as`), each once. Whom
it asks depends on who presses. Where somebody entrusted the reader with their vote, or agreed ahead to what the
reader asks, valset casts that vote with the press and sends them no request; identity says who they are
(`MayActFor`, `AgreedTo`), and they stand apart, in `Voters::cast`. Where their votes are enough nobody is asked,
and the page says that it happens at once (`pass_at_once`). `named` writes people as the reader knows them, the
reader as "You". A page that has more to say than `starts` does words it from `have_to_approve`, `are_asked` and
`whose` (crates/sdk/shareable-view).

`who::read` is a validator as a person knows it: its account's name, its manager's, and the account that
votes for it, none where that computer's account is stopped. `command` is what a validator's owner runs where
a vote speaks for their own computer, which nobody can answer from a request.
