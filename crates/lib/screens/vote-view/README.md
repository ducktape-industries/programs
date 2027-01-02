# vote-view

Views that submit a validators' role vote read just that frame with `chain.tx` (no payload).
A preconfirmation is not the result, and an answer in doubt is none: until the block carries the frame, a change of the program it
wrote to wakes the reader (`Host::landed_by`), and once no block can carry it any more the reader asks
a last time. That program is the voter's, whichever fills the validators' role. A read that got no
answer (the connection went) says nothing of the frame: it is asked again at the next block. An app that holds a
write until its block (`op.held`) answers when it landed, so there the first ask finds it. An older app
does not, and a frame its block refused wrote nothing: the reader finds that refusal only at that last
ask.

The vote's own output says whether votes are still being counted. When it passed, the program in the role is
asked what became of the op (`Votes`, by the hash of the motion): applied, refused and why, or not answered yet.
One refused is told to the hand here (`Host::failed`), since the vote's own op ran.
A decision answers a vote from the vote's own block on; a vote that names the last block its sender
knew (`VoteSince`) is answered by one others passed after it too, which then took no vote.
The order of the receipts under the vote says nothing, and is not read. Missing evidence is "not
confirmed", never success. The reader never sends a vote.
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
motion and the press would open it again.

## The votes that are open

`open::read` is every vote a network's validators have before them, for the pages that show votes
(crates/system/valset/network-view, crates/app/updates/software-view), by one question to whichever program fills the
validators' role (crates/roles/validators, `Votes`). A `Vote` says who cast one, and its
`Request` who asked, what they said it brings, whom it still waits on and who declined. One nobody voted
for and everybody declined is none of the `votes`: it is kept only so that it can be asked again. It
stands apart, in `declined`, for a page that tells whoever asked what became of it. A motion of a
kind the view was built before stands in the list all the same, and reads as none (`Vote::read`). Its
`unasked` are the validators still to vote whose key is on no account: the person asked is the one who manages
the account a validator's key is on, so for these nobody hears of the vote, and it can stand still with no
sign of why. A computer that joined by invite is one until somebody takes its votes on. Where the vote
waits for the reader, `answered_at` is the address of their request at whichever program fills the role
`approvals` (the trait's `Open`, by the role's `request_key`), so the way there opens the request itself and
not a list to look for it in. `page` and `nodes` are addresses too, of the vote's own page and of where somebody takes
the votes of `unasked` on, each at the program that fills its role here.

A `Promote` that is open with the votes it needs seats a computer whose own word is still to come
(`Vote::waits_for_its_computer`). Any other change of validators that came too soon after others is open with
its votes until the next epoch opens (`Vote::from`).
`ui::waits` has the one line every page says of each. A vote of another kind can be open with enough votes too
and wait for neither: one that a validator's leaving left with enough, and that can't be carried out, such as
a vote that would unseat the last validator.

`counted` is only what somebody voted for, with the last block it was read at. A program may fill the role
and take no votes: nothing is open there, and `Open::asks` says so to a page that would start a vote. `reads`
says whether the running code reads an op at all.

`ui` is what a page says of them where it offers something to vote on, so that a vote reads the same
wherever a person meets it: under a press that starts one (`ASK` names it), that it changes nothing yet and
who gets a request, or that it happens at once (`starts`), and for the open one how many agreed, whom it waits for, and the ways to the
reader's own request in Approvals and to the page that shows it whole (`open`, or `stands` under a heading of
the page's own). Where a vote has `unasked`, it names them and leads
to that computer's page in Computers (`unasked`, `node/<the key in hex>` at `Vote::nodes`). Nobody votes on a page: a validator's person answers a request in Approvals.

Most readers know no validators, only the people here. So whom a press asks is said by name: `Voters::asked`,
the people who vote for the network's validators (the role's `Voters`), each once. Whom
it asks depends on who presses. Where somebody entrusted the reader with their vote, or agreed ahead to what the
reader asks, that vote is cast with the press and nobody sends them a request; whoever fills the identity role says
who they are (`ActsAs`), and they stand apart, in `Voters::cast`. Where their votes are enough nobody is asked,
and the page says that it happens at once (`pass_at_once`). `named` writes people as the reader knows them, the
reader as "You". A page that has more to say than `starts` does words it from `have_to_approve`, `are_asked` and
`whose` (crates/lib/screens/shareable-view).

`who::read` is a validator as a person knows it, by its account's name and its manager's, and `who::read_all`
several with one question. `command` is what a validator's owner runs where
a vote speaks for their own computer, which nobody can answer from a request.
