# Agents view

`harness-view` is the library the Agents views are drawn by: what is read of harness, what is kept,
and each screen. It exports no view. Three crates do, each one line over it with a look of its own:

| crate | look | what opens first | an agent's first tab |
| --- | --- | --- | --- |
| `agents-work-view` | `Look::Work` | everyone's work: what stopped, what waits on the reader, who is at what now, what waits on others, what finished in the last day, and, folded, what waits on something else | that agent's work, then what it was asked outside of any |
| `agents-activity-view` | `Look::Activity` | the list of agents beside Stats | each ask it was given with the answer that came of it |
| `agents-log-view` | `Look::Log` | the list of agents beside Stats | its conversations, each opening to its log |

harness ships one of them. `crates/app/harness/Cargo.toml` names it, `[package.metadata.ducktape]
view`, and that line is the only place that does. Another is packed from the same commit with
`make wasm-program P=harness V=agents-log-view`, and Setting harness with that code gives it to
everyone, with no app update. All three keep the same state, so a swap restores what a person had
open; a screen the new look lacks opens the nearest one it has (`Agents::wear`).

A look decides only what is drawn. The reads, their bounds and the folds are shared, so a fix to one
of them reaches every look: a look that needs a read of its own belongs in this library, not in its
crate.

## Places

Wherever a conversation's place is shown (its title, an agent's line, a failure), it is read
with `harness_contract::Place` and worded by `words::place_label`: a room by the name chat gives it, a
direct room by its peer, any other resource as conversations' `view::called` calls it (`task 1952`, or
`page` where its id is a number nobody counted). A place's key and `Place::words`, which agents read,
are never drawn.

`src/places.rs` answers where a place opens, for the Work page, a conversation and an agent's page
alike: a room in chat, any other place at the path its own program gives, from conversations'
`PlaceLabel`. A place its program names no way to, or whose answer was refused, is still called the
same and offers no button.

## Work

`src/work.rs` reads which conversations moved in the last day (`UsageThreadHours`), where each is
bound (`OpenedAt`), how each stands (`StandingOf`) and the link of what it works on (`LinksOf`).
Conversations bound to one resource are one piece of work, whoever holds them; one bound to a room, or
to nothing, is its own, called by what gave it its work: the thing it was asked at, or the words of
its newest ask that day and who said them (`record::Given`). The topic its agent set is that agent's
note to itself and names nothing here. Work with no title is drawn all the same, by the place it is
bound to, or by its conversation's number. A row speaks for one conversation, its lead: the one that
stopped, is asking or waits, when that is what the row says, else the newest. The name, the face and
the side of a direct room are the lead's. How a resource stands is its program's to say, through its
link's standing. A piece of work waits on a person when its program's standing names an account
identity says is a user, as a task does that names whom it waits for. A question an agent only asked
in words is recorded nowhere and so stands on no shelf. A shelf with nothing in it is not drawn.

A shelf's number is of all it holds, so every piece is asked how it stands, drawn or not. A piece at
rest is on no shelf before its program has answered or refused, and the page opens once all have: until
then a thing that waits on someone looks the same as one that is finished.

What stopped and what waits on the reader stay until someone moves them, whatever day their
conversation last moved. The first is harness's list (`AllFinalErrors`). The second is asked of the
programs that keep such a list: the notifications role's `Panels` for the reader, whose rows marked
`Due` name things by their links, and harness's `StandingAt`, which names the open conversations at
them. A program that keeps none, and a network that answers no panels, is seen by the day alone. What
waits on others or on something else is on no list this page may read, so it is told from the last day,
and the page says so.

### Everyone's page

`src/front.rs` is what the page tells and `src/ui/front.rs` draws it, in the order of who has to act.
Red is said only of what stopped until someone moves it. Whether a conversation its model does not
answer has stopped is harness's to say: where `WokenBy` names a wake that asks the model again, harness
goes on by itself, so it is among what is being worked on and says it is asked again (`Stands::Again`);
where it names none it stands first, in red, with why (`Stands::Failing`), and "Try again" sends harness
`Retry`. Why is said up to the first line break or the first `{` or `<`, where a provider's own answer
begins, and the whole of it is a press behind.

What waits on the reader follows, as the shared cards of `working-view` (`asks`): "Answer" goes to the
room the agent listens in, or else to the thing itself, whose own program shows what it waits for. Then
who is at what, by the agent, from harness's `AtWork` (`working_view::AtWork`): several conversations at
one piece are one line, and an agent's first five stand before the rest are asked for. What waits on
someone else is one line for each person, however much it is, so it never buries what waits on the
reader. What finished stands under a column an hour (`day`): a hand that slides over them tells how many
each hour holds and moves no line, and the hour it settles at or presses is the one whose work is
listed, until that is pressed again. The lines of an hour keep the room of a few, so what is under them
stays where it is. While no hour is told, the agents take turns in the list, since one that finishes
hundreds a day would else hide the others.

What an agent waits for is the work its calls started that goes on (`UnderWay` of a conversation,
`UnderWayOf` an agent, the `waiting` of `StandingOf`): the newest on its row with how many more there
are, all of it on its open conversation's strip, and on a piece of work. It is worded by
`working-view`'s `Hold` (`src/waits.rs`), as the cards in chat word it: by what its own program calls
the thing, or by that program's name where it named no address for it.

`src/record.rs` keeps what the newest conversations of a screen were asked and what came of it. harness
says each frame in words a person reads (`Gists`), and `working-view`'s `Stories` fold them, one story an
ask; a tool is called as harness calls it, so this library names none. The last forty frames are read
first, then only those a conversation gains. Where the ask they are for stands before them, the frames
back to it are read once, since one written never changes, and its place is held by its shape until
then. The words of an ask and an answer, and the links a post gives, are parsed once for the same
reason: a conversation that goes on parses only what it gained (`Words::again`). A conversation called
by its ask is read back to it, or to where the day begins. Nothing here is summed up by a model: a line
is what was said or what was done.

`src/ui/subject.rs` draws one piece of work as a page a person reads. On top stands what it is about, by
its title: its kind, how far it is and the line it says of itself, as its own program answers them
(`link_progress`, `link_standings`), then what it waits for or that it stopped, as its row of the shelves
stands (`work::stood`), and a press opens it. Then the newest ask whole: who asked, when, and
where if that is not the work itself; what the agent has done for it; the things it made, a card each;
and what it said. The asks before it are a row each, two lines of words, that unfolds in place. Last is
the way to write to the agent, at the place it was last asked. While the agent works, each step is
checked and the one it is at stands under them with a ring going round; four rows stand and the rest is a
press away. Once it answered, the steps fold into the line that counts them, which opens to each kind of
step once and to the full log. An ask whose turn ended with no answer yet is not over while its
conversation waits or its model does not answer: it says for what and since when, or that it stopped on an
error, and only work with nothing left to move it reads as finished. A conversation says one thing it waits
for and not for which ask, so it is said of the newest without an answer, though a later one was answered.
The time beside each of those words is the moment the word names. An agent's own page tells its asks with the same pieces, below its
shelves.

Everything said is drawn through `conversations_contract::document`, as chat draws it, so no mark of the
text is seen, and a link reads as its program calls it. A tool's refusal is the agent's to correct and is
only in the full log. A thing made is a link one of its writes answered or its posts gave: not the work
itself, not a message, nothing of another network. What is not read yet stands as the shape of what
comes (`src/ui/placeholders.rs`), never as a word at the edge. A line that folds long words is one line,
never several lines cut (`line_clamp`): an app built before app change 1129 keeps the breaks of the cut
text when the same words are then drawn whole.

An agent's Work begins with its last 24 hours (`src/day.rs`, `src/ui/day.rs`): what it is at, a column
for each hour, and the pieces of work that took the most of them, in the same columns. It is counted
from the model calls the shelves are laid from, and asks nothing more. A piece of work is finished,
still open or stopped as it stands now (`Stands::outcome`, by which the shelves part too), so the calls of
an early hour turn finished as their work ends, and that is what a column's colours say; only the hour a
piece stopped in counts it as stopped. Its calls are always said as model calls: the Calls tab counts the
tools' too, which are several times as many.

A hand over an hour reads that hour in the face, the words and the columns, and moves no line of the
list, so nothing leaves from under it. A press, or a finger lifted there, keeps the hour and lists what
ran in it, and a press on the kept hour lets go. The hour under the hand and the one it kept are
`day::State`, an entity of their own: told to `work::State`, every hour a hand crosses would lay the
shelves again. The head above an agent's Work is one line, since its day says the rest, and a phone, which
has no head there, offers the ways to the agent in its sheet.

A face in the list of agents says what its agent is at: thinking, running something, waiting on
a person (the newest work it started is a person's to move, as that work's program says), or just
finished while the reader watched (`design::rimmed`), and the picture it wears says
the same (`design::stirring`): asleep with no work, awake as it is called, at work, asking while a
person owes it an answer, glad as it finishes and then asleep, stuck where its work failed or no node
answers it. One that is not set up wears its plain face.

## Home

In the looks that open with Stats, wide windows put the list on the left and narrow ones stack the two
panes with Stats first. The list is 288 wide there, so a row keeps the name on a line of its own, over
the state and what the agent does, and puts the small line of its week under when it last moved. Choosing
an agent opens its details. Back or pressing the selected row in the docked list returns home. On phones
each is a tab. Explicit links and restored details keep their destination.

## Stats

`src/stats.rs` answers, in this order: how much was used, whether that is more than usual, when, whose
and which model's it was, and whether anything is stopped. A figure that answers none of these stands
where it is asked for: an agent opened in its list shows its requests, how many tokens each took, how
much came from the cache and how many failed, over what the tokens went to, and those four lead to its
Metrics.

The day is the last 24 hours, a column an hour. The week is today and the six days before it, each from
the reader's own midnight: a column a day, and under them a map of its hours, since a column says which
day was heavy and only the map which hour. The hour or the day under a hand is told by the lists too,
and a press or a lifted finger keeps it. Usual is the average day of the seven before, or of those the
network had; a week is measured by the same hours a week earlier.

The hours that are over never change, so they are asked apart from the hour under way, and a block
brings that hour alone. What an opened agent's tokens went to is asked for the hours that are kept, not
for each a hand goes over (`src/pieces.rs`): the work of several conversations at one thing is one line,
a room is one, and what is about nothing is its conversation. Where each was opened never moves
(`OpenedAt`), so a block sends none of it again, and only a line that nothing else names asks the `Topic`
of its conversation.

The estimated price is off until the reader asks, and then stays. It multiplies the hours' tokens by the
prices harness keeps (`Prices`), each hour by the one that held then, and turns every amount on the page
to dollars. A model with no price is said to have none and is left out of the sum, never counted as
nothing: what is usual is told in dollars only where every token on both sides has a price, and else in
tokens, and with no price for any the whole page keeps to tokens and says so. What an opened agent's
tokens went to is priced by the model each conversation keeps now, since harness sums a conversation's
hours without it. The page always says what the number is, what the API would charge, since an account on
a subscription is not charged it, and how old the prices are, the oldest of them, with the page each was
read from behind a press.

What is stopped is counted as Work counts it. Beside Work it is one line that leads there, which says
why; a look without Work lists each.

## A prompt being written

What a person writes in the prompt of a new agent, or of one they edit, is kept in the device's
store until it is sent or the form is cancelled (`src/prompts.rs`, over the view crate's `Records`),
one a form: Back, another pane and the next run of the app find it there. Where the agent's prompt
was changed since they began, the form says so and theirs still stands in it. The rest of the form,
its name and choices, starts from what stands.

An edit of the people an agent answers sends identity one `AnswerParty` for each who came or went, or
`NarrowTo` for each named in place of anyone, so a list changed elsewhere meanwhile keeps that change.

## A network with no agents

While harness runs no agent, the list, and on a phone the Work page too, offers "Set up the team":
chief, tech and reviewer with the founding's own files and rooms, each room it opens filed in the
Workspace, sent as one bulk (`crates/sdk/starting-team`), then the notice that calls chief to greet,
in the language of whoever pressed. It is offered where a model account is ready; else the page
leads to Models. A network that runs no bulk yet (`view::bulk`) makes no part of the team, and the
page says so. If agents appeared meanwhile, the press goes back to the list. "Create an agent…"
stays beside it.

Each agent's row of the list draws its calls of the last seven days as a small line, one point a
day, faint until the agent works. The days are counted in whole hours that are over, so a line is
read again once an hour and never because its agent called its model (`lately.rs`).

A chart whose hours are still being read stands as a faint frame in its place, so nothing under it
moves when it comes.

## What it follows

Every screen stands the questions it is drawn from and reads again when one of their answers moves
(`crates/sdk/view/README.md`); no table or key of harness, identity, model, files or ownership is
named here. An answer that moves crosses whole, so what moves alone is asked alone, and a list is
the numbers in it and one question for each row drawn:

- The list asks `Setups`, one question for how every agent is set up, since no work moves that, then
  each agent's `AgentNow`, all that moves as it works in one small answer, and one `UsageSums` for the
  lines of every row. Each agent is a read of its own (`src/roll.rs`), so the one that moved is the one
  read again. Whether a node serves it is model's to say (`Ready` of its provider), asked once a
  provider. The agents' names are read with the list, which is grouped and noted by them.
- A screen of one agent asks nothing of the others: an open conversation, a page of an agent's setup
  or usage and, where the list does not stand beside it, that agent's page rest on it alone
  (`Agents::rests_on`), however many agents there are. A link opened cold reads its setup by `Card`.
  While a conversation's agent is not read yet, nothing is asked of any. What was read of the others is
  kept, so the list stands at once on the way back while each is asked again.
- Every other name is asked for by account as it is drawn (`view::accounts`), a room's by its id with
  what names it (`read::name_rooms`), and the Setup's room finder asks chat for the rooms a typed
  word begins (`RoomsNamed`), a page at a time: no screen reads every account or every room. Whichever
  read came upon a room's name says it to `Agents::hear_rooms`, and every screen calls it by that.
- An agent's conversations are `SessionNumbers` and one `SessionRows` for each. More asks for more
  numbers, so every row shown is followed.
- An open conversation asks its own parts (`read::parts`) and the reply forming from after the pieces
  it holds (`PartialSince`). It lists the first page of the input waiting behind the loop and counts
  the rest. The model calls it waits on are those model holds open for its own deliveries
  (`DeliveringCalls`), read once as it moves. As words of the answer itself come, not its thinking or
  a tool's input, the view sends `Haptic::Murmur`, which only a reader who turned it on feels; what
  was written before the conversation was opened sends none.
  What fills its context, and a phone's newest turns, are asked once a turn it takes, and only while
  their panel or page shows.
- Usage of the hours that are over and of the hour being spent are two questions. A table is the
  first rows of the hours that are over and, for each name `UsageNames` says is used now, one
  `UsageSums` (`usage::ranked`): a name in neither cannot rank above those rows. Only the open tab is
  followed: Metrics its sums, Calls its calls. Behind every tab stands the number of calls,
  which the Calls tab is labelled with (`usage::count`).
- The day's work asks, of each agent that moved in it, `UsageThreadHours` for the hours that are over
  and for the hour being spent. The conversations those name are asked in blocks of neighbouring
  numbers, `OpenedAt`, `StandingOf` and `LinksOf` for each block: hundreds move in a day, so one
  question for each would be hundreds that stand, and one for them all would cross whole at every
  move. Each of these questions stands in a slot of its own (`src/slot.rs`): one that moves reads
  itself alone, one that is refused leaves what it last said, and the shelves are put together once a
  wake, after all it moved has landed. Only the pieces that something moved for are stood again and
  put in their new places (`work::State::moved_by`, `src/shelves.rs`): at every block a few of
  hundreds move, and the view hears each. The list says which agents, so the day is read again when it
  or the hour names others. An agent's page reads the day of that agent alone, in a `work::State` of its
  own that begins with what everyone's has read of it (`work::State::of_one`), and the one of the two
  that is not on the screen rests. A model call more in an hour known to hold some moves no piece and no
  shelf: the day on that agent's own page is counted again, and nothing else (`work::Otherwise`). A day
  that has yet to open lays nothing: every block of it would else be weighed against all the others as
  each lands (`work::State::await_the_day`). How the things they work on stand is asked of each program
  once the whole day is read, twenty of them to a question and every question at once, so one that
  changes hands sends its twenty and not the day. A name asks its place's label, and `Topic` of the conversation a thing's row is
  drawn by, and a refused one is asked again while the others stand.
- Each conversation shown by what it was asked stands its `Thread` and the `Gists` of the frames it
  gained while a screen draws it; the ones before them are read once, back to the ask (`src/record.rs`).
- The newest calls are read once; what stands is the calls since the newest one shown and each call
  that has yet to end (`usage::follow`), so no answer grows with the list. Two hundred are read at a
  time and drawn as far as a person came down them, and twenty to forty further (`usage::State::drawn`).
  A sensor lies behind the last twenty, so a scroll that lands anywhere among them, the very end too,
  is heard and draws the next ones.

## What draws again

Each thing a person sees is an entity that asks for itself, and the parts that read it are drawn again
when it says it moved. An answer that moves no word on the screen is held and draws nothing. Stats
takes from its width only what stands beside what (`ui::front_across`), so it draws nothing as a window is
dragged until that changes.

| Read | Entity | Drawn by |
| --- | --- | --- |
| The agents, as the list and an agent's head say them | `Roll` | the list, and one row for the agent that moved; the head of an agent's page, for that agent alone |
| The day's work, everyone's or one agent's, laid on its shelves as it lands | `work::State` | the shelves, and one row for the piece that moved |
| Everyone's page: what `work::State` laid, told as words (`front::Read`), and who is at work, which it follows itself | `Front` | that page, each line of which is a memo of what it says: a step an agent takes draws its one line |
| The day of the agent whose page is open, with the hour under a hand and the one it kept | `day::State` | that day and the page that holds it, whose head and shelves rest: its face and words, its columns and each line are memos of what they say |
| What was asked and answered | `record::State` | the record under the shelves and a piece of work's page |
| An agent's setup and conversations | `Detailed` | that agent's page, and one row for the conversation that moved |
| Usage and calls of one agent | `usage::State` | the open tab, and the tabs, which count the calls |
| What was used in the hours the Stats page tells, what is usual, the prices, and the hours a hand is on or left kept | `stats::State` | that page, each agent's line and each day of the map a memo of what it says |
| An open conversation | `Talk` | its page, and one row for a frame |
| The reply being written | `Forming` | that reply |
| The models a provider offers | `Offers` | the picker |

A row is a memo of the few words it says (`lately::Listed`, `detail::Session`), so it is drawn from
those and from nothing else. An agent of whom nothing is on the screen draws nothing as it works: the
root tells the roll whom the page shows (`Roll::drawn`), and the shelves and waits that rest on every
agent hear `roll::Moved` instead. An "ago" is drawn again at the head by which it reads otherwise.

What follows from several of them, such as which conversations the record asks for, is said in one
place, `Agents::settle`, once all that landed together has (`cx.once_all_landed`). `src/tests/parts.rs` holds both: an agent
off the page at work for ten blocks, and one of the list that moved. `src/tests/roster.rs` holds what
the screens ask among three agents and among forty.

## By the keys, and unseen

Every list is one Tab stop, walked by the arrows (`Agents::walks`, over `design::options`): the agents of
a group, a shelf's work, an agent's conversations, the pieces of a day, the rows of a table and the
columns of a chart. The agents of Stats are one too (`stats::State::walks`, over `design::rows`): up and
down go from agent to agent, left and right to what the unfolded one holds. `Walked` keeps where the
person stands in each by the row's name, so a list that moves under them keeps their place. A page
opened from a list takes the keys to its Back, but for an agent that opens beside the list. Coming back
owes them to the list the person left, or to the press that opened a form, until what that page draws is
read (a `design::KeysOwed` of `walked::Turned`, which `Agents::follow_the_turn` pays). Everyone's page
(`src/ui/front.rs`) is no list: each line and press of it is a Tab stop, and its sections are heads.
`Front` keeps the press the person left it by, and that press is what they are owed; one that is gone
once the page is read gives them to its first press. A press the page repeats says which work, agent or
section it is for (`Try again: Keep receipts for seven years`). A line in
large letters stands under its face and is read whole, and the cards of what waits on the reader take the
whole width with "Answer" under them. A press asked for again, such as a revoke, has the keys on its Cancel
and gives them back to what asked for it (`Agents::arm`).

A row is named by all it draws (`Listed`, `Session::heard`, `Said::heard`), numbers and state with their
words: a new thing on a row goes into its name too. Each part of a page opens with a head, and so does
each ask of a record, for a person who goes from head to head.

What happens without a press of theirs is told once, by `src/unseen.rs`: a write on its way, its end
or its refusal, what a confirming press does, and the answer that ends a turn on the conversation or
the piece of work that is open. The steps an agent takes are on the page to be read and are never told.

## In large letters

Larger letters leave a phone's screen less room (`Ladder::narrow`, the view crate's README): there a
row's words go on and its parts go under each other, a table's row stacks its numbers under its name,
each with its column's word, and a line that opens whole when pressed stays cut.

A desk's lists turn by the room beside the list of agents (`side_fits`), never at one width for the whole
pane. A row's name and state give way first. The list of agents has one row at every width; below its
least a conversation's row takes a second line (`SESSION_ROW`), so no column is pushed out.
`src/tests/narrow.rs` holds each.

On Stats a row stacks the same way, an agent's own hours go, and the amounts over the days are told under
a hand alone, as an hour's are: seven of them have no room beside each other.

## A write on its way

A create, an edit, a save of a setup, the first team and each act on an agent or a conversation is sent
by the view and heard to its end whatever page stands by then (`src/sends.rs`). One that got no answer
is followed on the chain, so its form waits until a block says how it ended. The form that sent it
holds it while it is open and says its refusal; once that form is out of sight the notice says it, with
what was asked for. Only a reader who stayed where they pressed is taken on: to the agent they made,
or to the list once they took one back.

A save of a setup writes what was changed in the form and nothing else. It reads the file as it
stands then, lays each changed field on it, and each tool or room put to a list or taken off it, and
commits over the snapshot it read, so what another writer put in the file while the form was open
stays (`setup::Change`). A model and the provider that answers it are one choice. A save or a rename
with nothing changed sends nothing.

## Model accounts

The accounts agents are served with are the `model` program's, and they are shown and changed
in its own view, Models (`crates/app/model-view`). This view only reads them:
`src/read.rs` counts each provider's accounts and how many are ready now, and
`src/ui/model_pick.rs` is the one picker of what an agent answers with, a provider, one of its
models and how hard it thinks: a new agent, an agent's Setup and the first team all draw it.

The picker draws the models harness keeps for its provider and sends `ListModels` once as it opens
on one and at every pick of one, so the provider is asked as someone chooses; its question about
the kept list stands, so the models that changed redraw it. In the create form the list only fills
the Model field, which takes any name.
