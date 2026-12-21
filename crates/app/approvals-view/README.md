# approvals-view

The view of `ducktape-industries/approvals`. Opened by itself it lists the reader's requests.
Opened from a request's link (`duck://<network>/@ducktape-industries/approvals/<n>`) in a pane,
unfolded in a page's embed, or drawn in place of the link in a chat message or chat's link
preview, which all embed it, it shows that one request's card and nothing else.

## The lists

Opened with no request named, the view draws two tabs as the canvas draws them
(`/shared/design/approval-lists.grida`), for the account the host's session names:

- **Waiting**, shown first: approvals' `Waiting { signer }`, the open requests the reader has
  not answered, oldest first. A row is the request's why and who asked it.
- **History**: approvals' `History { signer }`, the reader's own answers, newest first. A row
  is the request's why, who asked it and the block of the answer, with what that answer was as
  a status: Ran, Approved, Declined, or Sent, Applied or Failed for an answer the retired self-sending
  code kept. A request holding two answers by the reader is two rows.

Each list is read a page at a time as it is scrolled (`view::Paged`), says that it is empty
only once its read has answered, and shows a refused read's sentence with Try again. Both are read
again when another account signs in, when approvals changes and when a verb of a card lands.

A row opens its request's card under a title row with Back; Back there, and the phone's own
Back, return to the tab the row was picked from. A request opened by its link has no Back and
reads no list once its route is known.

History holds only what the reader answered. A request another signer closed, or its asker
withdrew, before the reader answered is in neither list, and so is one whose op ran while its
`Ran` never landed and that someone else then closed.

## The card

It shows the request as the approved canvas draws it (`/shared/design/approval-link.grida`):
the request's why with Copy link beside it, how it stands (approvals' `LinkStatus` as a badge
once answered, and its caption, with "waits for you" while approvals offers the reader a verb),
the op in its program's words (the host's `program.describe`, else the op's variant and
arguments by the program's interface; for a vote, the op of the program the role names), and
the verbs approvals' `LinkActions` offers the reader: the first Primary, the rest Outline,
stacked full width under a finger.

A verb sends its `LinkOp`s in order through the host's `op.submit`, so the reader's own app
signs each behind its usual confirm, and the next goes only once the one before it applied.
Approve sends the request's op to its program and then `Ran { n }` to approvals; Decline and
Withdraw are one approvals op each. On a choice a program asked, Approve and Decline each send
that program's own op alone, and the program settles the request in the frame it applies. A refused or unsent op stops the verb and the card says why.
One verb is out at a time and it stays with its request: while the reader looks at the lists or
at another request no second verb starts, and back on that request's card the verb is still
busy, or the card says why it stopped. The view reads the request again when approvals changes,
so an answer from anyone shows.

The kit's `radius::CARD` and `radius::CONTROL` are 0, so the card and its op box are square
where the canvas rounds them (10 and 6).

## Tests

`src/tests.rs` drives the card against a fake host: a signer's verbs, Approve's two ops in
order, a refused op stopping before `Ran`, and an answered request's badge. `src/tests/lists.rs`
drives the lists: what waits and what the reader answered, a row opening its request and Back
returning, a link's card alone, the empty and refused lists, another account's lists, the
lists read again when approvals changes or Approve lands, and a verb still out staying with its
request while the reader is elsewhere.
