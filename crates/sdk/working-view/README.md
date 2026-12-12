# working-view

What an agent is doing in a conversation, and beside which message: what every conversation view
(chat-view, conversations-view, pages-view) shares to draw harness's `Working`.

- `spot`: where one agent's work stands in a pane. In the conversation's own list it stands
  beside the message it answers (its place's thread root) when the list draws that message, and
  at the end otherwise. A thread open in a pane of its own shows only the work answering it, at
  its end.
- `Turns`, `follow` and `read`: how far each working conversation's turn has got, from harness's
  `WorkingTurns` for exactly the conversations the view's `Working` holds, as one question
  harness answers again on every block that moves it. A view whose host stands no question reads
  it again (`read`) on each harness change it hears.
- `Doing`: one word for each harness state: `thinking…` while the agent asks its model; the tool
  it called last in words with how many tools the turn has called (`searching code · tool 9`)
  while it runs tools; `writing…`, `waiting…`, `retrying…`, `stopped`, and `received, waiting its turn` while a
  conversation busy elsewhere holds a message said here. `tool_words` holds the
  words for the tools agents use most, and any other tool reads as its name.
- `mark_key`: one mark's identity, its conversation and its place's key, since harness's
  `Working` holds one row for each conversation and place: a conversation working in one place
  while it holds a message said in another has two marks. A view names each mark's element by it
  and finds a row again by it, never by the conversation alone.
- `Shown` and `mark`: the mark's key, words and face on the agent tint. The view gives the mark its
  role, and pressing it opens the agent's conversation at `work_link`, harness's link naming the
  conversation by its number, which the agents view opens.
- `under`: the row a message's marks stand in, under its text, on every pane width, so a mark
  takes no width from the text and covers none of it.

Tests (`src/tests.rs`) hold `spot`, `Doing`, `mark_key` and `work_link`.
