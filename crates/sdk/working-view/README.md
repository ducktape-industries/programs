# working-view

What an agent is doing in a conversation, and beside which message: what every conversation view
(chat-view, conversations-view, pages-view) shares to draw harness's `Marks`.

- `spot`: where one agent's work stands in a pane. In the conversation's own list it stands
  beside the message it answers (its place's thread root) when the list draws that message, and
  at the end otherwise. A thread open in a pane of its own shows only the work answering it, at
  its end.
- `Turns` and `follow`: how far each working conversation's turn has got, from harness's
  `WorkingTurns` for exactly the conversations the view's `Marks` hold, as one question
  that stands (`cx.reread_showing`). The view says what it draws from the turns
  (`shows`: each mark's `Doing`, or a linked card's `doing`), and only a turn that moves that draws
  the view: a tool that began and ended inside one block moves the count of a
  mark that still says `thinking…`, which is kept for when it shows. A refused
  question leaves the words that stand.
- `Doing`: one word for each harness state: `thinking…` while the agent asks its model; the tool
  it called last in words with how many tools the turn has called (`searching code · tool 9`)
  while it runs tools, as harness's `WorkingTurns` says it; `writing…`, `waiting…`, `retrying…`, `stopped`, and `received, waiting its turn` while a
  conversation busy elsewhere holds a message said here. The words are the
  tool's own, so this crate names no tool.
- `mark_key`: one mark's identity, its conversation and its place's key, since harness's
  `Marks` holds one row for each conversation and place: a conversation working in one place
  while it holds a message said in another has two marks. A view names each mark's element by it
  and finds a row again by it, never by the conversation alone.
- `Shown` and `mark`: the mark's key, words and face on the agent tint. The words are as long as a
  tool says them, so a mark wider than its row goes on to its own next line instead of past the
  row's end. The view gives the mark its
  role, and pressing it opens the agent's conversation at `work_link`, harness's link naming the
  conversation by its number, which the agents view opens.
- `under`: the row the marks of a message, or of a page's block, stand in, under its text, on every
  pane width, so a mark takes no width from the text, covers none of it and never moves as its
  words change. Marks that do not fit one line go on to the next.
- `Stood`, `Hold`, `Line` and `line` (`src/stands.rs`): how the thing a duck:// link names stands, for
  a view that draws the link. `Stood::of` composes it from its program's own `Standing`
  (`store::standings`), the open conversations bound there (harness's `StandingAt`) and their turns: over
  in its program's word; else the agent at work there and what it does; else what holds it, as its
  program says or else the first wait of an agent there; else `Stopped`, begun with nobody at work and
  nothing said to hold it; else its program's word for not begun. Until harness has said who is at a thing,
  one under way stands as nothing, never as `Stopped`. A link whose program says no standing
  stands only while an agent works there. `Hold` is the one wording of harness's waits; `Line` is what a
  row draws and compares, the face of the agent at work among it, which the view answers from its own
  `Faces`, and `line` draws it.

Tests (`src/tests.rs`) hold `spot`, `Doing`, `mark_key`, `work_link` and `Stood`.
