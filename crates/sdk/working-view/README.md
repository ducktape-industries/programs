# working-view

What an agent is doing in a conversation, and beside which message: what every conversation view
(chat-view, conversations-view, pages-view) shares to draw harness's `Marks`, and what a view that tells
the work itself (harness-view, and conversations-view in a frame given `story`) draws harness's `Gists` with.

- `spot`: where one agent's work stands in a pane. In the conversation's own list it stands
  beside the message it answers (its place's thread root) when the list draws that message, and
  at the end otherwise. A thread open in a pane of its own shows only the work answering it, at
  its end.
- `Turns` and `follow`: how far each working conversation's turn has got, from harness's
  `TurnsNow` for exactly the conversations the view's `Marks` hold, as one question
  that stands (`cx.reread_showing`). The view says what it draws from the turns
  (`shows`: each mark's `Doing`, or a linked card's `doing`), and only a turn that moves that draws
  the view: a tool that began and ended inside one block moves the count of a
  mark that still says `thinking…`, which is kept for when it shows. A refused
  question leaves the words that stand.
- `AtWork`, `SaysWork` and `follow_work` (`src/at_work.rs`): who works now and on what, network-wide, from
  harness's `AtWork` as one question that stands. `busy` is each agent once with all it works on, none where
  harness says nothing, as on a network that runs no harness. Agents and their works stand in the order they
  began, by conversation where they were there from the first read, and one that joins stands last, so nothing
  a reader looks at changes its place. What a `Work` is on (`On`) is the thing's own name where its conversation
  is bound to a thing (`Thing`, conversations' `PlaceLabel`). A room says only where, so work bound to a room, to a
  thread or to nothing is called by what gave it: the post that opened its thread, else the
  message that asked for it, else that post where the agent opened the thread itself. One said on a thing, as a
  review on a change is, calls the work as that thing; one said in a room calls it by its words (`Words`), with who
  said them, unless it was the agent, and in which room. Its topic is an agent's note to itself and stands only where
  none of these can be read, as in a sealed room (`Topic`), and the room's name where there is no topic. Its link opens
  what it is called by, else the agent's conversation. `doing` is what each is at, from `Turns`, with the icon its
  tool says for itself (`Doing::icon`). A view keeps an
  `AtWork`, says where it is (`SaysWork`) and calls `follow_work` with its chain: only work that begins, ends,
  is asked for or is named anew, or a turn whose words move, draws it again; `work_moved` tells the view when what is
  worked on was read again. Such a view declares `Program`, `Blob` and `Store`: a message is read by its program's
  own interface, which the SDK keeps on the device (`crates/sdk/view/README.md`).
- `lists` (`src/lists.rs`): what a list of what agents do is drawn with, whichever view keeps it: its
  `Sizes` under a finger, in a pane beside another and across a window (`is_wide`), the head of a
  section (`section_head`), and the square that holds the tool in an agent's hand, alone (`tool_card`)
  or over the corner of its face (`at_the_face`).
- `asks` (`src/asks.rs`): what waits on the reader, at the head of such a list. One is told whole over a hand
  of cards, or all are laid out a line each. The view says what each `Ask` is, keeps the `AskedHand`, which
  names the one told by its id so a list that moves under it tells the same one, and does what is
  `Pressed`. The one told is as tall as its own words and the cards stand right under it. While a hand is on
  the cards its title and what stands about it keep the lines they had as the hand came, a longer one ending
  in an ellipsis, so nothing moves under the hand; as it goes they take their own room and the cards slide to it.
- `day` (`src/day.rs`): an amount an hour or a day as a column each, which a hand slides over, a finger or the
  arrows too. A `Column` holds how much it stands for, what is told of it and its name, and one with its
  amount over it has its name under it at all times; the view shows what came of the one told.
- `Doing`: one word for each harness state: `thinking…` while the agent asks its model; the tool
  it called last in words with how many tools the turn has called (`searching code · tool 9`)
  while it runs tools, and that tool's kind, as harness's `TurnsNow` says them; `writing…`, `waiting…`, `retrying…`, `stopped`, and `received, waiting its turn` while a
  conversation busy elsewhere holds a message said here. The words are the
  tool's own, so this crate names no tool. `act` says them without how many tools the turn has
  called, for a line that has no room for a count, and `drawn_as` is the
  icon that stands for it, its tool's own or else one for the kind of act.
- `mark_key`: one mark's identity, its conversation and its place's key, since harness's
  `Marks` holds one row for each conversation and place: a conversation working in one place
  while it holds a message said in another has two marks. A view names each mark's element by it
  and finds a row again by it, never by the conversation alone.
- `Shown` and `mark`: the mark's key, words and face on the agent tint. The words are as long as a
  tool says them, so a mark wider than its row goes on to its own next line instead of past the
  row's end. The view gives the mark its
  role, and pressing it opens the agent's conversation at `work_link`, harness's link naming the
  conversation by its number, which the agents view opens. Its words move at every tool, so the mark is
  not live: a screen reader says them where the person goes to it, and a view that tells somebody that
  an agent began or ended tells that alone (`design::Told`). A tool's words follow the picture of its
  kind (`src/picture.rs`): one that looks, one that writes, one that runs something; the kind is
  harness's fact, so a tool this crate has never heard of is drawn too. A line that changes while it
  is watched pushes the one before it up (`design::rolled_line`), and `reads` says whether the agent
  looks at something now.
- `under`: the row the marks of a message, or of a page's block, stand in, under its text, on every
  pane width, so a mark takes no width from the text, covers none of it and never moves as its
  words change. Marks that do not fit one line go on to the next.
- `Stood`, `Line` and `line` (`src/stands.rs`): how the thing a duck:// link names stands, for
  a view that draws the link. `Stood::of` composes it from its program's own `Standing`
  (`store::standings`), the open conversations bound there (harness's `StandingAt`) and their turns: over
  in its program's word; else the agent at work there and what it does; else what holds it, as its
  program says or else the first wait of an agent there; else `Stopped`, begun with nobody at work and
  nothing said to hold it; else its program's word for not begun. Until harness has said who is at a thing,
  one under way stands as nothing, never as `Stopped`. A link whose program says no standing
  stands only while an agent works there. `Line` is what a row draws and compares, the face of the agent at
  work among it, which the view answers from its own `Faces`, and `line` draws it: its state word whole,
  then what holds it, then the thing's title. The title alone is cut, down to half of what the state word
  leaves, and what holds the thing is cut only past that; a title shorter than its half takes no more than
  its own width. A view that lays a thing out in more than one line takes the pieces instead: `words` and `ago`.
- `Hold`, `Waits` and `follow_waits` (`src/waits.rs`): the one wording of a wait, for every view that says
  one, of harness's own (`Hold::of`) and of what a program says holds its thing (`Hold::by`). It is said for
  a person: a block as the time it comes (`until about 2:50 AM`, corrected once it is a minute off, `until a
  set time` until the node has said), a change of forge as forge labels it, a check by its name, a file by
  its own name, an account by its name; never a block's number, a commit's id or a whole path. A link reads
  as its own program labels it, and as its program and path where that labels nothing. A view keeps a
  `Waits`, says where it is (`SaysWaits`), calls `follow_waits` with exactly the holds it draws,
  once what it draws has changed and never while it draws, hands `Waits::ticked` each head, and draws again when that says a time moved.

- `story` (`src/story.rs`): what a conversation's work comes to, for a view that tells it. `Stories::fold`
  takes harness's `Gists` as they are read, forward from `next`, and keeps what it has: a `Story` is one ask,
  with any said before its turn ended, each `Step` its agent took, each `Post` it made and how many steps came
  before it (`toward`), and the `links` of what it wrote. A post is the newest story's with an open ask that
  is answered in a thread the post links from the top level, else at its own place; with none open there, the
  newest story's of any ask, by the same two. harness says where an ask is answered and what a post links,
  and by its rule one post closes every ask open at its place, whichever story it is told in. The steps since
  the post before led to it, so they go with it. `answer` is what it said last for its asks, `answered` when they were, none while an answer is owed at a
  place it has not posted at, and `took` runs to `over`, the moment a view names. A call that was refused is no
  step and its post answers nobody, since the agent went on from it; the whole of it is on the full log. A
  post names its message, so a view that already draws the message finds the steps that led to it.
  `Stories::led` is for such a view: the steps between two moments the view names (a post or a time, to a post
  or to now), in the order they were taken, whatever else the agent was asked or posted elsewhere on the way,
  since only the view knows which messages are its own. `made` is what steps wrote, `are_over` whether each
  has ended, and `Stories::end` ends in steps read earlier the calls a frame folded since says ended.
- `steps` (`src/steps.rs`): the pieces a story is drawn with, none of them with a face, a name or an answer:
  `under_way`, the last steps of an agent at work over the one it is at; `folded`, the one line a finished
  story's steps fold into, which the view makes a press, and `said`, its words where a view tells how long
  they took; `all`, the rows that line opens to; `log`, the row that leads on to the full log, a press too; and
  `lasted`, how long it took in words. The ring round the face of an agent at work is the design crate's `rimmed`.

Tests (`src/tests.rs`) hold `spot`, `Doing`, `mark_key`, `work_link` and `Stood`, and
`src/tests/waits.rs` each kind of wait in its words. `src/tests/widths.rs` lays a drawn line out at a phone's
widths with taffy, the engine gpui lays out with, and holds that no word is drawn over another.
`src/story.rs` holds how gists fold into stories, `src/steps/tests.rs` what each piece draws, and `src/asks.rs`
which ask a hand tells.
