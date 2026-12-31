# subscriptions-view

Now, the screen: who works at this moment and on what, and under them the last thing everyone else did, where and
how long ago. It rides subscriptions, whose fact its list shows, and is opened by Now's head above Desk
(`crates/app/sidebar/README.md`), from Resources, or by its link, `@ducktape-industries/subscriptions/now`.

It keeps nothing of its own but whose screen it was, so that one opened again reads at once, before the app says who
reads it, and is answered as it last heard until the network answers (view's README, "What changed"): its first picture
holds what the last one did, its ages too. Who works is
asked by the trait `agents`, read, ordered and named by `working-view`'s `AtWork`; the last thing an account did is subscriptions'
(`Newest`), worded by `newest-view` as the Desk words it. A person has no fact of being at work, only a last act, so a
person is always in the list, and no account is said to be busy because it acted lately. The reader's own line is here,
though the Desk leaves it out: it is their last act that they may read, which everyone else sees of them too unless
only some may read it (a post in a direct room). Then the others see the last one that anyone may read.

- **An agent at work** is one row (`src/ui/stage.rs`): its face in a rim that goes round, its name, the title of the
  thing picked, and a card for each thing it is at, with the icon of the tool in its hand and what that tool does under
  the picked one. The icon is the one the tool says for itself, else one for the kind of act. Work that no thing names
  stands in quotes with who asked and in which room. Agents stand in the order they began and one that joins stands
  last, so nobody changes place because another came.
  A press on the face or the name opens the agent, as in a room. A step an agent takes and a hand on its cards draw its
  row alone: each row asks `AtWork` for its own work, and each agent's hand (`Hands`) is an entity of its own.
- **The hand** (`src/hands.rs`). The oldest thing is picked until the reader picks another or it ends; nothing else
  changes the pick. A pointer over the cards, a finger along them or the arrows pick, and a press on the picked card, on
  what it does, on the title or on a line opens the thing. A press on `3 things at once` lays the cards out in lines,
  and those at one thing share its line: how many, its title once, and a card for each under it, as many rows of them as
  they need. A thing worked on alone has its card at the head of its line and what that card does beside it.
- **Laying out and gathering** is one movement, down and back up: the lines open to their height as the title and the
  cards shut, each cut at its edge (`design::unfolded`), and what stands under the row goes with it. No card flies to
  its line, since eighteen of them would cross each other and the words. Turned back halfway it goes on from where it
  is, and work that begins or ends meanwhile only changes how far it goes. Once they lie there, the lines under one
  that ends slide up into its place.
- **The title over the cards.** What each agent is doing is body text on a computer, even in a narrow pane,
  and title text on a phone. On a phone or in a narrow pane the cards stand right under those words,
  and nothing moves under a hand: from the moment a finger or a pointer comes to the cards until it goes, the title
  keeps the room it had (`Hands::title_keeps`). A longer one met on the way ends in an ellipsis within that room and
  shows whole as the hand goes, when the cards go with it to where it leaves them: the title's own height eases, and
  nothing else moves them. A press may change that height too, by a line at most, so the title takes the air over the
  cards and what the picked card does takes a press as well: a second press where the first was still opens the thing.
  In a wide pane the cards stand beside the title, which keeps the room of the longest that agent has.
- **However many** (`design::Spread`). Every card of an agent stands in the room its row has, a phone's width beside the
  face or half a window, so the cards are always as many as the count says. They stand whole while they fit, then
  closer, and more than that are held as a hand of cards is: the picked one whole under the hand, the few beside it
  open, the rest thin edges. A card holds its icon only where it is drawn wide enough for one (`src/ui/stage.rs`).
- **Nobody at work** (`src/ui/asleep.rs`): `Everyone is asleep`, the sleeping faces of the agents who acted last, as
  many as half a window or a phone's width holds, and the last words of the one picked. The rest, and people, stay in the
  list. A network where nothing says who works leaves the list alone and calls nobody asleep.
- **An end and a call.** One column holds every row by its account, so an agent goes to its place in the list and back.
  It is at rest at once and its row goes there at once, as any row that changes its place: no row waits, since the list
  lives on and a row that waited would stand over one that something else moved. What waits is the face. It lands as
  large as it was at work, its rim closes green on a check, it is glad for a moment and goes small, and until then its
  row is as tall as all of that is drawn (`design::keeps_its_room`), so nothing of it is ever over the next row. Then
  what is under it closes up. Where the last one ends, the faces asleep show once the list has made room for them, and
  the ring round the picked one as its rim goes. Only what the reader watched plays, and only the rims and faces of
  those at work go on moving.
- **The list.** One row an account, newest first, and no log: an account's next act takes the place of its last. An
  account not seen before comes in; a first drawing and a scroll move nothing.
- **Who they are comes first.** Whether an account is an agent, and so asleep over the list or in it, is read with
  its name. So the screen first stands once everyone on its first page is read, or a read of names is refused, and
  until then says that it is reading. A line that comes later takes its place at once, and its head waits unseen for
  the name (`Accounts::once_named`), which would push aside what stands after it.
- **Keys and a screen reader.** Everyone at rest is one Tab stop (`src/walk.rs`): the arrows, Home and End go from row
  to row, each named by who, where and when, with the words of what was done as its description, and Enter opens what
  was done. The cards of an agent at several things, and the faces of those asleep, are one stop each whose arrows
  pick. Nothing here is told by itself: who begins, ends or acts
  would never let a reader speak.
- **How long ago** is counted from the time of the activity's block, which subscriptions keeps with it, to the
  chain's newest block (`chain.heads`). A head draws the screen again only when a line would read otherwise, and
  no timer runs. An activity kept before subscriptions recorded its time says it by its height.
- **Where** is a room's name, or what the program's own view is called in its manifest.
- **Pages.** A page is read as the list's end comes into view, and each page held stays current (`view::Paged`):
  its lines are worded again once something they were made of moved, however many pages stand above or below.
  A page the reader may see nothing of is passed over, so the end of the list is never an empty page. While a page
  moves, an account may stand on two; the screen draws the newer.
- **Width** (`src/ui/measures.rs`). Under a finger, or in a pane under 560, the cards stand under the title, not beside
  it, and there is more air between two agents. The room the cards have is measured there too, so a pane that is dragged
  draws again only while they do not all fit. The rows reach under a pointer's scroll bar, so both sides are as wide. The
  window's bar says `Now`, so only a phone's page has a title. In large letters a row's words go under its face and none
  of them are cut.
- Nobody did anything yet: the duck by its fire. A refused read says why, with Try again: in the rows' place
  where nothing was read, and under them where the next page was refused.
