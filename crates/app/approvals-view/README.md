# approvals-view

The view of `ducktape-industries/approvals`: one request, opened from its link
(`duck://<network>/@ducktape-industries/approvals/<n>`) in a pane, unfolded in a page's embed,
or drawn in place of the link in a chat message or chat's link preview, which all embed it.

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
Withdraw are one approvals op each. A refused or unsent op stops the verb and the card says why.
The view reads the request again when approvals changes, so an answer from anyone shows.

The kit's `radius::CARD` and `radius::CONTROL` are 0, so the card and its op box are square
where the canvas rounds them (10 and 6).

Tests (`src/tests.rs`) drive it against a fake host: a signer's verbs, Approve's two ops in
order, a refused op stopping before `Ran`, and an answered request's badge.
