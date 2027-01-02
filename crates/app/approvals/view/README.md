# approvals-view

The view of `ducktape-industries/approvals`. It lists the reader's requests, answers many of them at
once, and shows one request's card. Opened from a request's link
(`duck://<network>/@ducktape-industries/approvals/<n>`) in a pane or on a phone, it shows that
request with the lists beside it, or one press away where both do not fit. Drawn in another view, a
page's embed or a chat message and chat's link preview in place of the link, it is that request's
card and nothing else.

On touch screens the request and group pages leave half a scroll pane after the last row. That
lets the reader bring even the last button to the middle, clear of the floating chat and its reply.
Embedded cards leave scrolling to the page that holds them.

## A decision

A decision opens alone. Its card in a thread and its own screen use `decision::show`. The original
post opens beside the asker, even after answering. `DecisionContext` gives the work's current title
and the next number if replaced. Pictures are read at the given snapshots. The SDK's `picture::in_its_shape`
keeps each caption and the choices just below the picture at the width it fits. Each point shows today,
both outcomes, the cost if any, what can be undone and why the asker prefers one answer.

A single point has two answers. For several, each starts at the recommendation except an irreversible
yes, which the reader must choose. Sending any irreversible yes takes a slide. The reader can instead
write an answer or clear the question without a yes. These send only `AnswerDecision` for the number
shown. Decisions never join a bulk signature. A replaced question links to the next and offers no
answer. The empty field says “Answer in your own words”. After a choice is sent, a check and
“Chosen” stand beside the recorded side of each point, separately from the recommendation. A
written answer or a cleared question marks neither side. History shows each answer against its own words.

## What the reader can sign from a summary

A signer can approve **one request**, including all its ops, from the summary in a link card.
The person who asked wrote the reason. The programs that will run the ops supply their descriptions.
The card shows both. Details are optional: pressing Approve signs the entire request even if the
reader never unfolds it. On the request's own page and when reviewing a selection, the full list
always stands above Approve. The lists' rows sign nothing.

This view fills the `approvals` role's screen. The app asks nothing more before signing except where
a program marks a warning, as for identity removals and agreeing ahead to an agent. Approve scrolls
with the descriptions, never pinned over them. In the full list:

- Every op is drawn with the program it runs on, and for a vote the role. The title and the fields
  are that program's own description of the op, so what it leaves out is not on the screen.
- An op that has sent or put up a text in its signer's name shows that text as whoever gets it will see it
  (`src/sheet.rs`), where its program answers `Sheet` of the `confirming` trait: what follows from the yes, the
  paper with its examples marked, and beside it the rest of what is signed, a row each, all in that program's
  words. Where the text takes the place of one approved before, what goes stands struck beside what comes
  (`src/difference.rs`), and a legend names each ground. In a link card the text is
  under Details.
- Nothing drawn of what is signed is cut short. Keys, hashes and times are written whole. A
  description carries long bytes only as a preview; the op's arguments then stand beneath in full.
- A key, a digest, whole bytes and the arguments in full are copied by a press on them
  (`design::value_to_copy`), so a signer can hold them against what another place shows.
  Above a key the card shows its fingerprint, also used in summaries. Where identity knows the key
  as a computer’s, its current name stands beside the fingerprint. Only the key itself is copied.
- A thing a program keeps, such as a room, is called what that program calls it now (`src/items.rs`),
  and a press opens it beside the request: two rooms may go by one name, and only the room itself
  tells which it is. A title that ends in the op's own words for it, its id say, leaves them to that
  field. Where its program does not answer, the description's own words for it stand.
- Once signed, such a thing and an account are called what the first to sign read, which approvals
  keeps with the request (`RanAs`): a rename that was approved still shows the name that was renamed.
- An op nothing reads stands as its program, why it does not read, and its bytes.
- There is no select-all. A selection is made of rows the reader ticked, a group being one row.
- Labels are drawn apart from values, so a value cannot pass for another field.

## The lists

The view draws two tabs for the account the host's session names:

- **Waiting**, shown first: approvals' `WaitingFor { signer }`, the open requests the reader has not
  answered, oldest first. A row is the first line of the request's why, its op in short, who sent it and
  what it came from, and a tick.
- **History**: approvals' `Answers { signer }`, the reader's own answers, newest first, each with
  what it was: Approved, Declined, Done or Refused for what the reader agreed to ahead and so was
  not asked (`Applied`, `Failed`), or Sent for an answer the retired self-sending code kept. A request
  holding two answers by the reader is two rows.

The byline in both lists, the card and the gathered requests names the account that sent the request
(approvals' `asker`). Where identity says it is a program's own account (`Names::program`), the line
says “Sent by” rather than “Asked by”: a program can ask on someone else's behalf. The request's own
words stand as written, including any name in its headline.

Waiting says how many it holds beside its name, so both tabs come with the first answer to that, or with
why there is none, and stand from then on: a number that came after them would push History aside under
a hand. Until then one sign says that the lists are being read.

Each list is one Tab stop (`design::rows`): the arrows walk its rows and, in Waiting, step between a
row's tick and the row, and Enter or Space does what a click there does. A screen
reader names a row, and the press in it, by its request's headline, in History with the answer, as a
person who sees it reads that first. All else the row draws describes the press (`design::heard`), so
whatever a row comes to show is said too: how an answer that did not land stands, who sent it, where it
came from and when, and the operation last, since it can be long.
Back, Done and Clear give the keys to the list the person came from, on the row they stood on.

A row of either list carries no op, so the view reads what each request suggests and the link it came
from once (approvals' `Numbered`) and keeps both, since neither ever changes. What the things an op
names are called can change, so that is asked with each read of a list or a card and never kept, save
what a signer read them as: that comes with a request once it is signed, and is read once then. It
asks for all the requests it does not hold yet at once, a page of them to a question, along with the time each request last moved.
For an earlier answer the view asks the chain for the time of its block. Where the node no longer
lists that time, the answer stands without a time. It still says if the request went through
without asking the reader.

Waiting is read whole in one question, since a request can be alike with any other that waits.
History is read a page at a time as it is scrolled (`view::Paged`). Senders' names are read with
the rows, before one is drawn, and a line that names somebody, sender or subject of an op,
stays unseen, in its place, until its names are in (`Requests::once_named`), in a row as on a card:
nobody is shown a number, or nothing, where a name comes a moment later. Where the names cannot be read
the line says the account's number. Both draw only the rows that show, however many there are. A request that comes or goes takes its row in or out where
it stood and moves no other, and a list that was not drawn for a while, under a request on a phone,
stands where it was left. Each says that it is empty only once its read has
answered, and shows a refused read's sentence with Try again. Another account that signs in gets its
own lists, and each read is made again as an answer it asked for changes. With one request waiting
there is nothing to tick, and in History nothing ever is: the empty pane beside the list
(`src/ui.rs`) speaks of ticks only where its rows take them.

History holds only what the reader answered. A request another signer closed, or its asker withdrew,
before the reader answered is in neither list, nor is one the reader passed on.

### A request beside its lists

A pane wide enough for both keeps the lists on the left and the request a row or a link opened on
the right. The row that holds it is marked, an alike group for any of its requests, and a request in
neither list opens the same with no row marked. A link that arrives shows the tab its request is in,
once the card is read and unless the reader has picked a tab by then. Answering the request there
moves no tab.

Where both do not fit, on a narrow pane and a phone, the request stands alone under a title row.
Back leaves for where the link was, and Approvals beside the title opens the lists: in a visit of
their own on a narrow pane, in the request's place on a phone (`Nav::landed`, "The window's history"
in the view crate's README).

The view names the request it shows to the app and names nothing on its lists
(`cx.set_showing`), so its row in the sidebar opens the lists though another pane stands on a
request. It tells the app that no request is an item of its lists (`AnswerItem` with nothing), so one
that was opened is no row on the Desk.

Whether another view draws it, the host says as the view opens (`host.framing`). Until then nothing is
drawn, so an embed never draws the lists. A card alone is as tall as what it shows: a frame gives a
view that fills its body all the height the frame may have, blank below a short card and before it is
read. In a pane the view fills it. The lists are read when a draw that stands on them finds
none (`Requests::listed`), never for a card alone. A view opens before it is told which request it
shows, so that its lists were drawn once says nothing: what counts is a draw that lacks them once the
reader is known.

### Alike requests are one row

`alike.rs` gathers requests into one row so that a different op cannot hide among them. Two
requests are alike when all of these hold:

- the same asker, the same origin, the same program, and for a vote the same role;
- the ops, read by the program's interface, differ in exactly one value;
- their descriptions have the same title and labels, differ in exactly one field, and carry no
  bytes too long to show there;
- their whys have as many lines, and whatever differs between two of a line is part of the value the
  row lists.

Each request is looked at beside the first of each group of its asker, origin, program, role and title,
and beside no other request, so one more costs one look however many a group already holds.

The ops themselves are compared because a description may leave something out. An op whose
interface does not read, a choice and a request of several ops are never alike.

## Answering many

Ticked rows are gathered in the pane beside the list, or on a narrow window behind a bar with
Review: requests unlike the others first, each written out whole, then each alike group with its
common words once and every differing value, each of which the reader can untick. Beside the sender
stands what each came from, which a press opens beside the list. Approve N and Decline N stand under
them.

Each request is answered in a frame of its own, oldest first, so one refused leaves the others
standing. The refused one stays in Waiting, where its row says that it was refused, and offers Try
again and Decline where it was told. One refused because its op needs someone else's signature says so
instead, apart from the others, and offers what its card does ("What a verb sends"). Why is said there
alone, on its card and wherever it is written
out to be answered again: a row is a summary, and the same reason twice on one screen reads as two.
A request that no longer waits by its turn is not sent. That one, and one answered elsewhere while
its own answer was on the way, is no refusal: it stands apart with who answered it and how, that its
asker took it back or that its vote passed, offers no verb and is not felt as a failure. One send is
out at a time in the view: while it is, nothing else starts. Before each request stands a ring:
empty until its turn, going round while it is sent, and closing as it lands, into a check where it
was approved and into a minus in the danger tone where it was declined. An approval that went
through is felt (`Haptic::Done`), once however many went together, and one that did not go is felt
in its place (`Haptic::Failed`), so the person looks. Declining is felt as its press and no more,
whether the request or the card that asks for their key, and so is an answer that may have gone.

The app asks the person itself about an identity removal, and one press opens one such question.
Of several removals the first is asked; the host refuses the others with `needs_gesture`, unsent,
and each then stands under its own Approve. One the reader turns down on that question stands there
too, and is no refusal: nothing of it is felt, and its card and its row stay as they stood.

## The card

A card picked from a list is drawn at once from what its row holds: the request, what it asks and
where it came from, Approve and Decline where it waits for the reader, and in History the reader's own
answer and, unless it was a vote, how that ended it. So the card's own read moves nothing on it. One of
those two pressed before that read is in asks approvals what it sends (`LinkActions`) and sends that.
Nothing is told before the read is in. A card another account then reads forgets its row, since one
account never sees what another was offered.

The first line of the request's why with Copy link beside it, the lines under it, who sent it and how
it stands (approvals' `LinkStatus` as a badge once answered, which names who declined where someone
did; while it is open, whom it waits for, and who passed it on to them), what it came from, the op in its
program's words (the host's `program.describe`, else the op's variant and arguments by the program's
interface; for a vote, the op of the program the role names), and the verbs approvals' `LinkActions`
offers the reader. It says that it waits for the reader only where Decline is among those: whoever is
asked may decline, though nothing is left to approve, and its asker can only withdraw it. The request's
own page writes out every op, with runs of alike ones gathered.

What a request came from (`Numbered`) is the kit's link card (`design::link_card`): what its
program calls the thing, which one press opens in a pane, and a chevron that unfolds the thing in
place, so a signer reads the message or task before they approve without leaving the request. Under its
name stands how it stands where its program says that in words (`LinkStandings`), so a request for a vote
says how many validators agreed, as valset counts them. Where
no program here can name it, a thing on another network or one its program does not know, the card
and the gathered list say the link itself, its network and program first, and its row says only who
sent it. A request asked with no origin, a program's own choice or one from before approvals kept them,
has no such card.

Where a link card already gives the title and status (`Given::titled`), the view adds the rest of
the reason, who asked, the origin, the ops and the answers. `LinkActions` and the device check
decide which answers the reader has, just as on the request's own page. The length of the request
only decides how much to show at first.

The card writes the ops out if their titles and fields together take at most ten lines before
wrapping, counting one per title and one per field. Each title, label and value must be a single
line no longer than a digest in hex (twice `Value::WHOLE_BYTES`). A sheet, arguments shown beneath
a preview and unread bytes always go under Details.

Otherwise the summary gives one line per op or group of alike ops, including the reason an op
could not be read. A long line ends in an ellipsis; more than ten lines scroll. Details opens the
same list as on the request's page, below the answers so that unfolding never moves Approve under
the pointer. It stays open on a redraw of that request for that reader, even after an answer.
`Requests::settle_card` waits for the initial read before the card appears.

The card is a group named by the headline, so Approve in a chat full of cards says what it
approves.

## What is told

`Requests::tells` is the one place that says what a person who does not see the screen is told
(`design::Told`): that an answer is being sent, how it ended and by whom, and why it stopped; for many
at once, how many are chosen and how they all stood, once and not one by one. A request that was
already answered when it was opened tells nothing. The lines themselves are plain text.

## In large letters

In a pane narrower than the smallest phone (`Ladder::narrow`, the view crate's README), only the
link card's summary stays short. In a list a row's why, its op and what tells alike requests apart
go on for as many lines as they need. The facts of a card stand under each other, and a signature
keeps its least room and grows.
`src/tests/narrow.rs` holds the two lists.

## The signature

Once the reader has nothing left to press on it, an approved request ends in a signature
(`signature.rs`): the reader's own, or that of the first who approved. The head then leaves that
signer out. It is written before a reader who had the request open unsigned, and stands written for
anyone who opens it later. The signature and the verbs hold one place of one height
(`approval-answer`), because an answer is a signature and nothing may slide under a press: a card
that is answered leaves the ones around it where they were. On a phone, where the verbs stand under
each other, that is the height of as many as the card offered. The same holds for a summary.
A decline, a withdrawal or an op that ran unasked has no signature.

A name in Latin letters is drawn as script (`signature/letters.rs`), the first word alone when the
whole is wider than the narrowest card, and as large as fits there. Any other name is set in type and
comes from its start to its end.

## What a verb sends

`send.rs` is the one place that sends. The reader's own app signs. approvals names its answers and how
a request ended in English, by the constants of its contract; `words.rs` says them in the reader's
language and leaves any other program's words as they were written.

- Approve of one op or vote is two `LinkOp`s, the op and `Ran { n }`. They go as one bulk, so the
  op never applies with the request left open. The kernel refuses a bulk holding an op that waits
  on another program's answer, such as an egress request, with the code `unsupported`, and a network
  at a protocol before `abi::version::Version::Bulk` refuses every bulk (`view::bulk`). In those two
  cases alone the two go in turn, the second once the first applied, which is what `LinkActions`
  means by its order. An op refused on its way in turn goes in turn at the next press too: one the
  app asks about itself takes a press of its own, which a bulk sent first would spend. An op that
  ran while its `Ran` did not land is told as that, cannot be declined, and offers
  Record it, which sends `Ran` alone. The view knows this while it is open and the same account
  reads it; opened anew, or by another account, it sees an open request like any other.
- Approve of several ops is one `LinkOp`, the kernel's bulk of them all and `Ran { n }`. It is never
  sent apart: all of them land or none does. A network that runs no bulk yet can take none of them,
  and the card says so.
- Where the ops name a thing or an account the card calls by a name, `Ran { n }` goes as `RanAs`, with
  those names as this card showed them. An op that ran while its record did not land keeps them for
  Record it, since the op may have changed them.
- "Always approve tech's requests" is what `LinkActions` offers after Decline where tech is an agent the
  reader knows (approvals' README, "Agreeing from a request"): identity's `AgreeAheadTo`, then what
  Approve sends, as one bulk. The account it names is read out of the op that is signed, so the button
  never says another than whom it is for. The app asks about it with identity's warning before it signs.
  It is a yes, so it stands only where Approve does (`send::is_a_yes`), and not in Record it, among many
  answered at once. Where the ops go in turn it goes first, and a no to it sends nothing
  after it. Once pressed, the card says under the signature that tech's requests go through from now on,
  with a link to where that is turned off, for as long as identity says so (`Shown::agreed_to`).
- Decline and Withdraw are one approvals op each. On a choice a program asked, Approve and Decline
  each send that program's own op alone, and the program settles the request in the frame it
  applies.

An op the app sent without hearing how it ended (`InDoubt`) stays as sending until a block that wrote
the program carries it, or until no block can any more (`host.ended`). One no block took is told and
offered again. One the app cannot follow is told as not known yet: among many it offers nothing,
and its own card keeps its verbs.

A refused send leaves the request as it was, and the card says why, naming the op at fault when
there were several. A refusal that ends in whose signature the op needs (`program::Ending`, the one
sentence of a refusal that is a contract) is not tried again, as it would end the same: in Approve's
place stands Ask, with the names of those accounts, which passes the request on to them (`PassOn`), and
Decline beside it. Where the request cannot be passed on, a vote, or nobody is named, Decline stands
alone. Approve is offered again once the reader opened something else and came back, since they may have
been let in meanwhile. Before it says so the view reads the request again (`Request`): one that is
over by then, answered by another signer or by the reader on another device, taken back or passed,
is told as it stands, by the card alone or in the batch it was sent with, and never as a refusal. An
op that ran without its record is told either way. Every other decision is made by a refusal's code, and
by the program an `unknown_program` names, never by a sentence.

Where a vote passed and the network then refused what it asked (approvals' `State::Decided`), the card
gives the network's reason under how the request stands: it is all that tells whoever approved it why
nothing changed.

## Who holds what

`Requests` (`lib.rs`) holds the screen, the tab, who reads and the names, and opens the rest:

- `Card` (`card.rs`) holds the one request on the screen, which press was answered on it and its
  signature's moves. It keeps the origin and the details open independently. A new request gets a
  new card. When another account signs in, the card folds the details and drops the first reader's
  offers, so a verb offered to one account is never pressed by the next.
- `Lists` (`lists.rs`) is one reader's two lists, made anew for another reader. The names its rows
  are sorted with come to it as the view's names change.
- `Held` (`read.rs`) keeps what each request asks and came from, for the lists and the card alike.
- `origins` is what the programs call what each request shown came from (`view::labels`), named again
  as the card or the lists are read.
- `Answering` (`answering.rs`) is what the reader ticked or the batch sent from it, the one send that
  is out, and why each that stopped did. It goes whole once another account is here, a send still out
  with it: the rest of what one account began is never signed by another. While no account is told it
  waits for the one it is of.

A draw reads these and sends nothing. The first to show the lists notes that it lacks them
(`Wanted`), and they are opened once that draw is done.

## Tests

`src/tests.rs` drives the card against a fake host that keeps a book of requests, `src/tests/lists.rs`
the lists and the window's history, `src/tests/linked.rs` a request opened by its link beside its
lists and alone, `src/tests/many.rs` the gathering and what each press sends,
`src/tests/grown.rs` the lists of a reader with hundreds of requests: what is asked and what is drawn,
`src/tests/items.rs` what a room an op names is called, before it is signed and after, and the press
that opens it, `src/tests/passed_on.rs` a request whose op needs someone else's signature,
`src/tests/titled.rs` signing from a link card with or without opening Details, `src/tests/sheet.rs` an op that has
sent a text, and what changed in it, `src/tests/origin.rs` what a request
came from and the press that opens it, `src/tests/reader.rs` a card whose reader changes,
`src/tests/always.rs` an agent approved for good from its request, `src/tests/two_writers.rs` a request answered elsewhere under the press, `src/tests/signed.rs` the
signature, `src/tests/narrow.rs` the lists in large letters, and `src/tests/unseen.rs` the lists and
the card by the keys and by what a screen reader is given.
The rule for alike has its own tests in `src/alike.rs`.
