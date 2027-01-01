# working-view

What an agent is doing in a conversation, and beside which message: what every conversation view
(chat-view, conversations-view, pages-view) shares to draw a mark for each agent at work there, and what conversations-view, in a frame given `story` or `at_the_end`, draws
the `Gist`s of its work with. It asks the program that fills the role `agents`, by the trait of that name
(`crates/traits/agents`), and names no program.

- `session_line`: a session's topic (its number where it has none), what it does or waits for and
  its age, in one line or two under a finger. An agent is named where the sessions are not already
  under its name. A session says `Stopped` only when its own resource is under way and neither
  the resource nor the session has a wait. An idle session of a finished or unknown resource has no
  activity word. `follow_owners` resolves `Work.held_for` through `Describe`, then reads the
  standings of those links together by program. `follow_waits` names the resulting waits.
  The label includes the session number, model and when it last moved. `Turns::since`
  gives that time for a turn at work and the start of a rest for one at rest. Where `Turns::in_session`
  still names a running call after its turn ended, the line gives no age: a notice of its progress
  moves the conversation too, and says nothing of when the call began.
- `spot`: where one agent's work stands in a pane. In the conversation's own list it stands
  beside the message it answers (its place's thread root) when the list draws that message, and
  at the end otherwise. A thread open in a pane of its own shows only the work answering it, at
  its end.
- `Turns` and `follow`: what each working conversation does now, from `Now` for exactly the conversations the
  view has marks of, as one question that stands (`cx.reread_showing`). A mark itself (`At`) moves with no step of
  a turn, so whoever keeps many of them is told nothing by a step. The view says what it draws from the turns
  (`shows`: each mark's `Doing`, or a linked card's `doing`), and only a turn that moves that draws
  the view: a tool that began and ended inside one block moves the count of a
  mark that still says `thinking…`, which is kept for when it shows. A refused
  question leaves the words that stand. Where a conversation waits for an AI account, the `harness-provider` trait's
  `Provider` says why none answers (`src/does.rs`, `Unanswered`). `Turns::doing` says so in place of `thinking…` and
  `retrying…` alone, and `writing…` only of the mark that stands where the post goes. Where the provider is not said,
  the marks read as they did. A reply lands as it ends, so a view that hears
  replies tells its `Turns` which are being said (`Turns::hears`, `Heard::being_said`): those wait for none, and
  say `writing…` for as long as a message in the reply is being written. A view that draws the words of a reply tells
  it too of one heard to its end, until the message of those words stands.
- `Heard` and `hear` (`src/heard.rs`): the replies agents are writing, as they write them, each heard where
  it is said (`Now`, one question that stands for them all). A view, or an entity it draws,
  implements `Hears` and names the conversations it follows; each one's reply is a `LiveReply`, begun anew
  at each new feed and grown by what that one says; `went_on` says that it did, and `went_silent` that a
  place is named no more. The words come from the computer that asks the model, past the chain (`lane.follow`),
  and settle nothing: what a post heard became is for whoever runs the agents to say (`Now`'s
  fates, by the `Heard::feed` it was heard at). So a
  feed named no more is left, and one that finishes or breaks is over, while what was heard stands, since
  the reply may land still. A feed says the same bytes from the first to whoever opens it, so where the app opens
  one again, only what is new is added. A host without `lane.follow` hears none, so a view shows what the chain
  holds beside it. Such a view declares `Lane`.
- `AtWork` (`src/at_work.rs`): an entity that knows who works now and on what, network-wide, from
  `At` as one question that stands. `busy` is each agent once with all it works on, none where
  nothing says it, as on a network that runs no agents. Agents and their works stand in the order they
  began, by conversation where they were there from the first read, and one that joins stands last, so nothing
  a reader looks at changes its place. What a `Work` is on (`On`) is the thing's own name where its conversation
  is bound to a thing (`Thing`, as its own program describes it by the `resource` trait). A room says only where, so work bound to a room, to a
  thread or to nothing is called by what gave it: the post that opened its thread, else the
  message that asked for it, else that post where the agent opened the thread itself. One said on a thing, as a
  review on a change is, calls the work as that thing; one said in a room calls it by its words (`Words`), with who
  said them, unless it was the agent, and in which room. Its topic is an agent's note to itself and stands only where
  none of these can be read, as in a sealed room (`Topic`), and the room's name where there is no topic. Its link opens
  what it is called by, else the agent's conversation. `doing` is what each is at, from its `Turns`, with the icon its
  tool says for itself (`Doing::icon`). A view keeps an
  `Entity<AtWork>` and has it `follow` its chain, or `rest` where no screen says who works. It notifies as work
  begins, ends, is asked for or is named anew, and as a turn's words move, which is many times a second on a busy
  network. So each mark asks it, with `Entity::tells`, for what that mark alone draws, `who` for the agents there
  are, `of` for one agent's work, `doing` for one conversation's words, and no other part is drawn again. A plain
  read of it, or a copy kept in the entity that draws, draws the whole screen at each step any agent takes. Such a
  view declares `Program`, `Blob` and `Store`: a message is read by its program's
  own interface, which the SDK keeps on the device (`crates/sdk/view/README.md`).
- `GivenHere` and `follow_given` (`src/given.rs`): what gave each mark of one place its work, for a view whose
  rows say the work before who does it: the thing and the message each mark names, and the first words of that
  message. No step of a turn moves them.
  `Given::called` is the thing the conversation is bound to, unless that is this place, else the words that opened
  the thread the mark answers, else those that asked for it there, the agent's own last, else its topic, as
  `AtWork` names it. It is asked for the pane, since a pane that shows one thread opens with that thread's first
  message, which says nothing apart there. What was asked for in another place names nothing here. A message held
  while the turn runs elsewhere is called by its own words. `since` is when it was asked for.
- `lists` (`src/lists.rs`): what a list of what agents do is drawn with, whichever view keeps it: its
  `Sizes` under a finger, in a pane beside another and across a window (`is_wide`), which under a pointer are
  the ladder's as any other list's are, so a wide window holds more rows and no larger ones; the head of a
  section (`section_head`), and the square that holds the tool in an agent's hand, alone (`tool_card`)
  or over the corner of its face (`at_the_face`).
- `Kinds` (`src/kinds.rs`): whether a link leads to talk, a page, a file, code or a task, told by the role
  its program fills, so that a list draws each in its own way whichever program keeps it. A program that
  fills none of those roles is drawn as a link and called what it says itself.
- `aloud`: what a row is called to a screen reader: its title, or, while the row is blank because its title is
  still read, that it is.
- `asks` (`src/asks.rs`): what waits on the reader, at the head of such a list. One is told whole over a hand
  of cards, or all are laid out a line each. The view says what each `Ask` is, keeps the `AskedHand`, which
  names the one told by its id so a list that moves under it tells the same one, and does what is
  `Pressed`. The one told is as tall as its own words and the cards stand right under it. While a hand is on
  the cards its title and what stands about it keep the lines they had as the hand came, a longer one ending
  in an ellipsis, so nothing moves under the hand; as it goes they take their own room and the cards slide to it.
  `under` takes what a view draws below all of it for the one told, such as the answer it recommends: it stands
  under the cards, so its height never moves them, and where it `leads` the card's own button steps back.
- `day` (`src/day.rs`): an amount an hour or a day as a column each, which a hand slides over, a finger or the
  arrows too. A `Column` holds how much it stands for, what is told of it and its name, and one with its
  amount over it has its name under it at all times; the view shows what came of the one told.
- `Doing`: one word for each state a mark says: `thinking…` while the agent asks its model; the tool
  it called last in words with how many tools the turn has called (`searching code · tool 9`)
  while it runs tools, and that tool's kind, as `Now` says them; `writing…`, `waiting…`, `retrying…`,
  `waiting for an AI account…` while its provider has none that answers, `reaching its computer…` while the computer
  an agent of its own works on has not taken the turn, `stopped`, and
  `received, waiting its turn` while a conversation busy elsewhere holds a message said here. The words are the
  tool's own, so this crate names no tool. `act` says them without how many tools the turn has
  called, for a line that has no room for a count, and `drawn_as` is the
  icon that stands for it, its tool's own or else one for the kind of act.
- `mark_key`: one mark's identity, its conversation and its place's key, since
  `At` answers one row for each conversation and place: a conversation working in one place
  while it holds a message said in another has two marks. A view names each mark's element by it
  and finds a row again by it, never by the conversation alone.
- `Shown` and `mark`: the mark's key, words and face on the soft Highlight. The words are as long as a
  tool says them, so a mark wider than its row goes on to its own next line instead of past the
  row's end. It rises as it comes and goes at once, since what takes its place stands there already, and
  `height_of_a_mark` is the room a line of its own keeps once it is gone. The view gives the mark its
  role, and pressing it opens the agent's conversation at `work_link`, the link naming the
  conversation by its number under the program that runs it, which the caller names (`cx.follow_seat`). Its words move at every tool, so the mark is
  not live: a screen reader says them where the person goes to it, and a view that tells somebody that
  an agent began or ended tells that alone (`design::Told`). A tool's words follow the picture of its
  kind (`src/picture.rs`): one that looks, one that writes, one that runs something; the kind is
  told with it, so a tool this crate has never heard of is drawn too. A line that changes while it
  is watched pushes the one before it up (`design::rolled_line`), and `reads` says whether the agent
  looks at something now.
- `under`: the row the marks of a message stand in, under its text, on every
  pane width, so a mark takes no width from the text, covers none of it and never moves as its
  words change. Marks that do not fit one line go on to the next.
- `there` (`src/there.rs`): the open conversations at each of many duck:// links, for every view that
  asks who is at more than one thing. It asks `At` once for each link and
  answers when all have: a node works a standing question out whole again whichever of its links
  moved, and an agent moves at one link and no other.
- `Stood`, `Line` and `line` (`src/stands.rs`): how the thing a duck:// link names stands, for
  a view that draws the link. `Stood::of` composes it from its program's own `Standing`
  (`store::standings`), the open conversations bound there (`there`) and their turns: over
  in its program's word; else the agent at work there and what it does; else what holds it, as its
  program says or else the most recently moved waiting session there; else `Stopped`, begun with nobody at work and
  nothing said to hold it; else its program's word for not begun. Until it is said who is at a thing,
  one under way stands as nothing, never as `Stopped`. A link whose program says no standing
  stands only while an agent works there. An agent's own record (`Stood::sessions`) also reports
  an explicit session wait without a resource. `Line` is what a row draws and compares, the face of the agent at
  work among it, which the view answers from its own `Faces`, and `line` draws it: its state word whole,
  then what holds it, then the thing's title, in that order in every language. The state is a fact of its
  own in the line, so what holds the thing said anew is no move (`stands_as`). The title alone is cut, down
  to half of what the state word leaves, and what holds the thing is cut only past that; a title shorter
  than its half takes no more than its own width. A view that lays a thing out in more than one line takes
  the pieces instead: `words` and `ago`.
- `Hold`, `Waits` and `follow_waits` (`src/waits.rs`): the one wording of a wait, for every view that says
  one. `Hold::by` takes a program's wait, `Hold::of_work` an agent's. Both name an account or say a link
  as its own program labels it, using the screen or the app and path it leads to where that labels nothing.
  A session waiting on a time gives `Work.booked_for` beside its words. `Hold::Until` keeps the instant
  until the view draws it on the reader's clock. It shows the date unless the start of the same day’s wait
  is beside it, and always shows the full date and time for a booking with nonzero seconds. Without an
  instant the words stand as sent, even if they look like a time. A view keeps a `Waits`, says where it is (`SaysWaits`), or gives it an entity of its own that the parts
  which say a wait read and nothing else is drawn by, and calls `follow_waits` with exactly the holds it draws, once
  what it draws has changed and never while it draws.
- `story` (`src/story.rs`): what a conversation's agent did, for a view that tells it beside the messages it
  posted. `Stories::fold` takes the `Gist`s `Told` answers as they are read, forward from `next`, and keeps each `Step`
  its agent took and each post it made, in the order of both. `Stories::led` is the story of one post: the
  steps between two moments the view names (a post or a time, to a post or to now), whatever else the agent was
  asked or posted elsewhere on the way, since only the view knows which messages are its own. A post is named
  by its message, so a view that already draws the message finds the steps that led to it. A call that was
  refused is no step and its post is none, since the agent went on from it; the whole of it is in the record.
  `made` is what steps wrote, `are_over` whether each has ended, and `Stories::end` ends in steps read earlier
  the calls a frame folded since says ended. `Did` is a kind of step and how often it was taken, which
  harness-view counts by itself, over more frames than it folds. A view that shows only the latest work
  uses `fold_latest` instead of `fold`: it keeps one page and calls still out, so notices of progress
  do not displace their starts. `began` gives the time of the newest such call matching the work in
  hand. Without its frame there is no time to give.
- `steps` (`src/steps.rs`): the pieces a story is drawn with, none of them with a face, a name or an answer:
  `under_way`, the last steps of an agent at work over the one it is at, which says how long it runs, from a minute on,
  where the view knows since when; `folded`, the one line a finished
  story's steps fold into, which the view makes a press, and `said`, its words for as many steps with how long they
  took; `elapsed`, how long something goes on; `all`,
  the rows that line opens to; and `log`, the row that leads on to the conversation's page, a press too. The ring
  round the face of an agent at work is the design crate's `rimmed`.

Tests (`src/tests.rs`) hold `spot`, `Doing`, `mark_key`, `work_link` and `Stood`, and
`src/tests/waits.rs` each kind of wait in its words. `src/tests/widths.rs` lays a drawn line out at a phone's
widths with taffy, the engine gpui lays out with, and holds that no word is drawn over another.
`src/story.rs` holds how gists fold into steps and posts, `src/steps/tests.rs` what each piece draws, and `src/asks.rs`
which ask a hand tells.
