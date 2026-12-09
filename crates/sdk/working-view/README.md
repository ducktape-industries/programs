# working-view

Who is writing or thinking in a conversation, and beside which message: what every conversation
view (chat-view, conversations-view) shares to draw harness's `Working`.

- `spot`: where one agent's work stands in a pane. In the conversation's own list it stands
  beside the message it answers (its place's thread root) when the list draws that message, and
  at the end otherwise. A thread open in a pane of its own shows only the work answering it, at
  its end.
- `Doing`: `writing…` while the agent writes a post (`Answering`), `thinking…` otherwise.
- `Shown`, `mark` and `draft`: the mark's words and face on the agent tint, filled while its
  draft is open, and the open draft under a caption naming whose it is. The view gives the mark
  its role and press, and draws the draft's text with its own message drawer.
- `under`: the row a message's marks stand in, under its text and above its draft, on every pane
  width, so a mark takes no width from the text and covers none of it.

Tests (`src/tests.rs`) hold `spot`, `Doing` and when a draft opens.
