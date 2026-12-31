# Agents view

`harness-view` is the library the Agents views are drawn by: what is read of harness, what is kept,
and each screen. It exports no view. Three crates do, each one line over it with a look of its own:

| crate | look | what opens first | an agent's first tab |
| --- | --- | --- | --- |
| `agents-work-view` | `Look::Work` | everyone's work: what stopped, what waits on the reader, who is at what now, what waits on others, what finished in the last day, and, folded, what waits on something else | that agent's day and its work, on the shelves of who has to move it |
| `agents-activity-view` | `Look::Activity` | the list of agents beside Stats | the conversations it moved in the last day |
| `agents-log-view` | `Look::Log` | the list of agents beside Stats | its conversations, each opening on its record |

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
with `harness_contract::Place` and worded by `words::place_label`: a room by the name the program that keeps
it gives it, a direct room by its peer, any other resource as `resource_trait::called` calls it (`task 1952`, or
`page` where its id is a number nobody counted). A place's key and `Place::words`, which agents read,
are never drawn.

A link opens this view at a page of it (`src/links.rs`), and at `agents` (`agents_trait::link::AGENTS`)
on the list, where an agent is made: whoever finds no agent to talk to leads there.

`src/places.rs` answers where a place opens, for the Work page, a conversation and an agent's page
alike: a room in the program that keeps it, any other place at the path its own program gives
(`view::talk::label`). A place its program names no way to, or whose answer was refused, is still called the
same and offers no button.

## An agent's account

What someone manages is not necessarily what this network runs. The list starts with the agents
harness knows, including agents that keep conversations here but run elsewhere. Under My agents it
also shows the reader's other live agents from identity (`ManagedBy`), once each. Computers and
resource accounts are not agents. An agent with no record here needs no activity reads to open its
account. If it starts keeping conversations here, the same link opens its conversations and account.

Change photo… opens the agent's `photo/<number>` editor at the program filling the `programs`
role. The app puts it over the agent's page where it can. Only Account ever sees the selected file.

To connect an agent that runs elsewhere, its manager creates its account, then pastes the key request
on that agent's page. A request for any other account stays unsent. A manager can also run a key-only
agent here. An agent already run by another program isn't offered that choice.

Identity keeps whom the agent answers. A lookup never adds somebody; it enables Add for that name.
Naming the first person when the agent answers anyone narrows it to that person. Other additions
and removals change one party at a time, so they leave changes made elsewhere intact. Only a choice
of Only me or Anyone replaces the whole list.

## Work

`src/work.rs` reads which conversations moved in the last day (`UsageThreadHours`), where each is
bound (`OpenedAt`), when each last moved (`StandingOf`), what wakes it (`agents::At` for `These`) and the link of what it works on (`LinksOf`).
Conversations bound to one resource are one piece of work, whoever holds them; one bound to a room, or
to nothing, is its own, called by what gave it its work: the thing it was asked at, or the words of
its newest ask that day and who said them (`spoken::Given`), or by that person alone where harness
tells the reader `SAID_PRIVATELY` in place of the words, since a name before that line in quotes would
make it theirs. The topic its agent set is that agent's
note to itself and names nothing here. Work with no title is drawn all the same, by the place it is
bound to, or by its conversation's number. A row speaks for one conversation, its lead: the one that
stopped, is at work or waits, when that is what the row says, else the newest. The name, the face and
the side of a direct room are the lead's. How a resource stands is its program's to say, through its
link's standing. A piece of work waits on a person when its program's standing names an account
identity says is a user, as a task does that names whom it waits for. A question an agent only asked
in words is recorded nowhere and so stands on no shelf. A shelf with nothing in it is not drawn.

A shelf's number is of all it holds, so every piece is asked how it stands, drawn or not. A piece at
rest is on no shelf before its program has answered or refused, and the page opens once all have: until
then a thing that waits on someone looks the same as one that is finished.

What stopped and what waits on the reader stay until someone moves them, whatever day their
conversation last moved. The first is harness's list (`AllFinalErrors`). The second is asked of the
programs that keep such a list: the `notifications` trait's `Asks` for the reader, whose rows name
things by their links, and `working-view`'s `there`, which asks harness for the open conversations at each.
A program that keeps none, and a network where nothing fills that role, is seen by the day alone. What
waits on others or on something else is on no list this page may read, so it is told from the last day,
and the page says so.

### Everyone's page

`src/front.rs` is what the page tells and `src/ui/front.rs` draws it, in the order of who has to act.
Red is said only of what stopped until someone moves it. Whether a conversation its model does not
answer has stopped is harness's to say: where `WokenBy` names a wake that asks the model again, harness
goes on by itself, so it is among what is being worked on and says it is asked again (`Stands::Again`);
where it names none it stands first, in red, with why (`Stands::Failing`), and "Try again" sends harness
`Retry`. Why is said up to the first line break or the first `{` or `<`, where a provider's own answer
begins, and the whole of it is a press behind, where another press copies it.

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

The agent’s row names the newest work its calls started and how many more there are (`UnderWayOf`);
its open conversation’s usage page lists all of it (`UnderWay`). The shelves, session rows and
conversation itself use working-view’s `Stood`: the resource’s own wait first, then the wait its session names
(`Work.waits_on`), including a handoff or a scheduled return. An open session of a resource under way
that has neither work nor a wait says `Stopped`, not a model error. Without a resource an explicit
session wait still stands, but silence never means a stop. A wait is worded by
`working-view`'s `Hold` (`src/waits.rs`), as the cards in chat word it: by what its own program calls
the thing, or by that program's name where it named no address for it.

### A conversation's page

One page tells a conversation and a piece of work alike (`src/ui/conversation/`), so whichever row, link
or look leads to it, a person learns one page. Opened from a piece of work it is of every conversation
that moved there in the last day, the newest six (`record::RUNS`); opened from a conversation it is of
that one alone. It has two tabs, and a look decides only which stands first (`page::OnPage`).

**Progress** is read from the top: what the work is, by its own program's title and standing, or, about
nothing but a room, the words that were asked and who asked them; the agent's face with how it stands
and its act of this moment; the line last said of the work, whole; the hours it ran; what it made; and
what was before that, the newest first. The line is the one its program keeps of the thing (`link_said`,
`link_progress`), with whose words they are where those are not its agent's. Where no program keeps one,
the answer stands there once there is one, and until then the kinds of step taken so far. Nothing on
this page is summed up by a model: every word on it was said by somebody, or is harness's own word for a
kind of step. For a step an agent took by itself, `Gists` tells the call and its return together in
one frame, unlike a network tool call. Progress groups those steps by the same translated names as
Record (`src/entries.rs`), without asking for their inputs.

How it stands is `record::How`. It works while harness says it is at work (`AtWork`), and what it does
then is its turn's to say (`TurnsNow`), or that it waits for an AI account where none answers it. "Stopped" is said in red only of what stays
so until somebody asks its model again; one harness asks again by itself says that instead. It waits for
whom its thing's program names, else for the newest work its calls started that goes on, and work that is
over waits for nothing. A question an agent asked only in words is recorded nowhere, so it reads as the
answer it is. A conversation nothing was ever written in is at rest since no time, and says none.

The moments of the way (`src/way.rs`) are what harness marks as it writes each frame (`Moments`: asked,
posted, ended, made, refused), so a page reads some tens of rows of a conversation of thousands of
frames. What agents say among themselves folds into one line. A notice no person wrote (a check that
passed, a change that merged) is no line, nor are the words its agent ended on after one: they are in
Record. A moment says how long it took and in how many steps since the ask before it, unfolds to the
kinds of them (`Gists`, read as it is unfolded), and leads to exactly those in the record. A step is one
call of a tool, a refused one and each of a gather's among them, and an agent's own affairs, its topic
and its bookings, are none. A moment no step led to unfolds only where its words go on past the two lines
it stands in, which they are laid once to learn (`record::State::goes_on`); one that fits is whole, and
its links are pressed there. Every count of the steps is harness's (`StepsAt`, `src/steps.rs`): this library
takes one from another and never counts, so no two numbers of a page disagree. It keeps the kinds by
conversation, starting frame and end time (`Leg::span`): two moments can start at the same frame and
end apart. Only the steps so far (`BY_NOW`) grow as more frames come.

A conversation harness has yet to note answers `WhenNoted::NotYet`, for as long as its walk after an
upgrade takes to reach it. The page then says that its moments are still to come, on Progress and under
Asked and answered and Failed, draws no hours and no count, and keeps nothing from that answer: it stands as a row
of the listing (`src/moments.rs`), so the moments and counts are read by themselves once they are noted.
How a call ended is then told only where the record holds the frame that says it.

The hours (`src/hours.rs`) are at most the last twenty-four, and stand only from the seventh on. A hand
on one reads the page as it stood at that hour's end: its line and its moments, with nothing asked that
was not read before. What was made is left out then, since what stands is of now.

**Record** follows one conversation. Its first line opens to what the agent holds now (`Holds`):
who is waiting for a reply, which calls are running and what will wake it. Where the question itself
is in sight, its `owed` number identifies it, even if two came from the same person in the same room.
A stretch opened from Progress shows only what happened then. Back returns to the moment it came from.

Below that line, messages and news stand in the order they came (`Moments`). A message says who wrote
it, when, why it reached the agent and what it quotes. Where a reply was owed, the question says
whether it still waits, how long the answer took or how it ended without one. Old questions with no
recorded outcome say nothing about it. A post names the files it carried. Where the sender named
which questions it answered, only those count in matching it to an earlier speaker in the same place
or a linked thread. Words the agent wrote but sent to nobody stand apart, without a face. Several
notices of one event stand together, with each program's words inside (`src/groups.rs`). A summary
or a change to the instructions opens to the words the reader may see in that frame.

Between two such rows, one line counts the work by kind and says how much of it failed. The newest
work stands open while the agent works. A press opens any of these lines in place. Only the rows in
sight need their frames (`src/frames.rs`, `src/entries.rs`). An open question or a turn that posts
or reacts keeps its gist current while held. If the call is refused later, it stands as a failed step,
not an answer, even in a stretch that ends before the refusal. A thought with no words takes no row.
A call opens to what it sent and what came back. `CallEnd` finds the answer however much later it came,
and a kept result is read only then. A step an agent took by itself (model-wire's `OwnStep`) says its
kind in the reader's language, even while the answer forms. On a phone its title stands below it, so
the name of a page fits. A step filed as `other` with the title `write_todos` says it updated the
to-do list. A web address shows escaped letters and spaces as words. Open the step for the address
as sent. A hidden step says what stayed on the agent's computer. Record and Quickchat mark a running,
successful or failed step alike (`working-view`).

The choices beside the tabs narrow the record to the conversation or to what failed. On a phone
they open in a sheet. The first leaves the work folded; the second names each call and why it failed,
even a command that started well but exited with an error. While harness is still noting the work of
an older conversation, All draws its frames directly.

What only whoever runs an agent looks for stands on a page over this one (`src/ui/conversation/used.rs`):
how the conversation was opened, its agent's note to itself, what waits in it, what fills its context,
what each turn used, and the ways to open, copy and close it. It has two figures of the context, each
called by what it is: what the last model call held, as harness measured it (`ThreadRow::context`; of a
conversation run outside harness, which measures none, as its turns say it), and what it holds now, with
what has arrived since (`ContextReport`).

The rows that lead there (`src/ui/ways.rs`) are alike on every list of an agent's: what the work is, how
it stands, in the same words as its page or its shelf, and the last thing said of it. A list asks of
each conversation only what it was opened at (`LinksOf`, once, since that never moves) and its row.

Everything said is drawn through `conversation::document`, as chat draws it, so no mark of the
text is seen, and a link reads as its program calls it. A tool's refusal is the agent's to correct and is
told in Record alone. A thing made is a link one of its writes answered or its posts gave: not the work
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
shelves again.

What stands above an agent's tabs is the same over each of them, so a press on a tab moves none: one line
on a desk, and nothing but the title row on a phone, and under that how much is used of its person's own
plan, for an agent that has one ("A person's own plan"). Who the agent is and how it stands is said under the
tabs, on Work by its day and on every other page by its profile. The ways to the agent stand under that
profile on a phone, and in its sheet while Work is open. A page no tab opens, the list of every
conversation, stands under the tab that leads there (`Look::stands_under`).

Who is at work is harness's to say (`AtWork`), and no row says it: a conversation whose turn is over
while a call it made still runs is at work, and so is one a voice is being written down for, though
neither row asks a model. `Roll` asks it once for every agent for as long as it is there, and all take it
from there: the list and the shelves by an agent's card (`Card::at_work`), a conversation's page and rows
by `Roll::is_at_work`, which the root hands the record as it settles. The roll says each move of it
(`roll::Moved`), whether or not a card draws otherwise by it, since a row can be heard before it.

What one at work does is another fact. Its row says it while a model is asked, and otherwise its turn
does (`TurnsNow`), which the roll asks of those alone whose rows ask none. A tool is said to run only
where one of the two says so; an agent at work whose turn names no tool is thinking, as Now has it.

A face in the list of agents, on an agent's page and in its sheet says what its agent is at
(`Agents::at_work`): thinking, running something, waiting on a person (the newest work it started is a
person's to move, as that work's program says), or just
finished while the reader watched (`design::rimmed`), and the picture it wears says
the same (`design::stirring`): asleep with no work, awake as it is called, at work, asking while a
person owes it an answer, glad as it finishes and then asleep, stuck where its work failed or no node
answers it. One that is not set up wears its plain face.

### In a link's card

In a link's card (`view::Given::inline`) the card's own lines say which conversation it is, and a press on
them opens its page, so the card draws what that page tells first and nothing around it (`src/card.rs`,
`conversation::card`): what it is about, how its agent stands, why it stopped if it did, and the line last
said. Where the page has no such line, as while its agent waits for somebody, the newest thing said or
asked stands there. These are the page's own parts at the size of a message's words. Its tabs, its hours,
the steps so far, what it made, what was before and every press that writes or asks again stay on the page.

A link names a conversation or a piece of work, or a place whose conversation is looked up first; one that
leads to none says so in the card alone. Where the link led is the route's own to say (`Led`), never read
from a notice, which an act or a copy sets too. A link to an agent or to Stats opens that screen
(`PLACES` names Work and Stats, by which a link to either reads), and a
conversation opened from there has its own page, whose Back leads there. Until the host
has said what frames the view (`Agents::framing_heard`) it draws nothing, and a conversation's card draws
nothing until all it shows is read (`Agents::settle_card`), so it opens once. `src/tests/card.rs` holds it.

## Home

In the looks that open with Stats, wide windows put the list on the left and narrow ones stack the two
panes with Stats first. The list can be only 288 wide even in a wide window. On both a desk and a
phone the name and the reason an agent cannot answer each have the row's width to wrap in, between its
picture and the arrow that opens it (`src/ui/list.rs`). The state sits under the name, with a pause mark
for a suspended agent. When it last moved, or the number of an account with no setup, sits outside the
badge. Choosing an agent opens its details. Pressing the selected row in the docked list returns home.
On phones the list and Stats have separate tabs. Back from an agent or a form returns to the tab it
was opened from (`Agents::home`). Explicit links and restored details keep their destination.

Below the activity the row says how many calls the agent made in the last seven days. With calls it
also draws a small line, one point a day, faint until the agent works. With none it says zero, with
no line. While the count is being read the space for the line is empty, and an account with no setup
shows neither. The days are counted in whole hours that are over, so they are read again once an hour
and never because the agent called its model (`src/lately.rs`).

Each page has a name in its window's history (`Agents::where_it_stands`), which `return_to` opens again.
The first page, on whichever of its tabs, is the root, whose name is empty: the host takes it for the
root of the view, so Back leaves from there and leads there from anywhere else. An agent's page is its
number alone. The tab shown and its range are only how such a page stands (`Agents::place`): they are no
step, and a return shows the ones it was left on. What no tab of the look opens is a page and has a name
of its own: `<agent>/conversations`, all of an agent's conversations where a button leads there, and
`part/<agent>/<part>`, a part of its setup on a phone. A form that was sent gives its place to the agent
it made, so Back does not lead to it. An agent's tabs and their ranges are one item to the host
(`links::item_of`, answered to `host.items`), so the Desk keeps one row for an agent, wherever its page was
left; a conversation of its own is an item of its own. A form's place says whose it is and whether it edits or begins
(`Draft::place`). Back opens it again as it was left only while the draft held is that form. Otherwise an
edit's place leads to its agent, a new agent's to a form that begins, and that of an account still to be
set up opens as its link does.

## Stats

`src/stats.rs` answers, in this order: how much was used, whether that is more than usual, when, whose
and which model's it was, and whether anything is stopped. A figure that answers none of these stands
where it is asked for: an agent opened in its list shows its requests, how many tokens each took, how
much came from the cache and how many failed, over what the tokens went to, and those four lead to its
Metrics.

A chart whose hours are still being read stands as a faint frame in its place, so nothing under it
moves when it comes.

The day is the last 24 hours, a column an hour. The week is today and the six days before it, and the
month today and the 29 before it, each day from the reader's own midnight: a column a day, a month's
named by its date. A week has a map of its hours under them, since a column says which day was heavy and
only the map which hour; a month has none, for thirty rows of it are more than a reader takes in. The
hour or the day under a hand is told by the lists too, and a press or a lifted finger keeps it. What
stands under a head goes to its new height (`design::unfolded`) as it is told anew, and what follows
goes along with it, so no line is drawn over another on its way. What is kept stays until its reader
leaves it, for nothing here goes back by itself: `Show all 30 days` stands at the end of the line that
says which day it is, only while one is kept, and moves nothing as it comes. The same bar pressed again,
the range that is picked and Escape do the same (`State::tells_the_whole_range`).
Usual is the average day of the seven before, or of those the network had. A week and a month are measured by the
same hours as many days earlier, and where the network's first use came after those began, no number of
theirs is a whole one: the page says when use began in its place (`Usual`).

A day and a week are read by the hour. A month is read by the day, since no part of the page tells its
hours, and so is what any range is measured against, of which only the sum is told (`UsageStretches`,
counted from the reader's midnight): thirty days come in fewer rows than a week. The hours that are over
never change, so they are asked apart from the hour under way, and a block brings that hour alone. What
an opened agent's tokens went to is asked for the hours that are kept, not for each a hand goes over
(`src/pieces.rs`), all on one page, since harness sums every hour again for each: the work of several
conversations at one thing is one line, a room is one, and what is about nothing is its conversation.
Where each was opened never moves (`OpenedAt`), so a block sends none of it again, and only a line that
nothing else names asks the `Topic` of its conversation.

The estimated price is off until the reader asks, and then stays. It multiplies the hours' tokens by the
prices harness keeps (`Prices`), each hour by the one that held then (harness parts a day where a price
changes), and turns every amount on the page to dollars. Its switch says what the amounts are told in,
never what was asked for alone (`State::unit` is both), so the prices are read with the hours: where no
model used has one, `No price set` stands in the switch's place and the page keeps to tokens, and prices
that were refused leave it off. Until they are read neither stands there. A model with no price is said
to have none and is left out of the sum, never counted as nothing: what is usual is told in dollars only
where every token on both sides has a price, and else in tokens. What an opened agent's tokens went to
is priced by the model each conversation keeps now, since harness sums a conversation's hours without
it. The page always says what the number is, what the API would charge, since an account on a
subscription is not charged it, and how old the prices are, the oldest of them, with the page each was
read from behind a press.

What is stopped is counted as Work counts it. Beside Work it is one line that leads there, which says
why; a look without Work lists each.

## A prompt being written

What a person writes in the prompt of a new agent, or of one they edit, is kept in the device's
store until it is sent or the form is cancelled (`src/prompts.rs`, over the view crate's `Records`),
one a form: Back, another pane and the next run of the app find it there. Saving an
edit reads the file as it stands and writes the prompt over that, so its front matter and the lines
of the prompt someone else changed since stay as they left them (`both-edits`). What both
changed stands as each wrote it, and nobody is asked to choose. A file that changes while a save is on its way is read again and the
save goes round over it. A save that leaves the prompt as it was writes no file, and none goes over a
file its form was not opened from: another one at the path is said, and stays. The rest of the form,
its name and choices, starts from what stands.

An edit of the people an agent answers sends one `SetAccount`, which says of each who came or went that
they did (`Answering::One`), or of each named in place of anyone (`NarrowedTo`), so a list changed
elsewhere meanwhile keeps that change.

## A network with no agents

While harness runs no agent, the list, and on a phone the Work page too, offers "Set up the team":
chief, tech and reviewer with the founding's own faces, files and rooms, each room it opens filed in
the Workspace, sent as one bulk (`crates/sdk/starting-team`), then the notice that calls chief to
greet, in the language of whoever pressed. It is offered where a model account is ready; else the
page leads to Models. What the bulk rests on (`starting_team::Ground`: which programs run, which of the
rooms stand) is read as the page opens and kept, and the button takes a press once it is there: a press
lets the app ask its person for a few seconds only, and what a slow computer reads in between would
spend it. A network that runs no bulk yet (`view::bulk`) makes no part of the team, and the
page says so. If agents appeared meanwhile, the press goes back to the list. "Create an agent…"
stays beside it.

## What stands while the next is read

A press on a tab, a range or a link shows at once on what was pressed. What it leads to changes in one
swap: what stood there stays until all the next opens with is read (`Context::until_read` of the view
SDK), and only a read that lasts is shown over it. `src/ui/pages.rs` alone says which page stands and
whether it is read: a list with the words each piece of work is called by, a range with its hours and what
the agent opened in it spent them on, a form with the providers it offers. So a conversation is never
called by its number for the moment until its words come. What is not read of a page that stands
already, such as one more agent unfolded in it, stands as the shape of what comes.

What is still read is never said to be missing. A row whose title is on its way is blank, and called
"Still being read" aloud (`working_view::aloud`); one whose title was refused is called by its place, and
stays so as it is asked for again. The list of agents stands as placeholders until the app said who reads
as well, since whose agents are the reader's own orders it. A conversation that came to rest is "Answered" only where its answer is
read, "At rest" where it gave none, and neither until that is known.

A page of the phone is pushed by the app, which waits for none, so the phone's own pages open as they are.
A link that names an agent at a place, or an account to set up, says its page only once that is looked up.
Agents that were read stay until then. In a view the link itself opened there are none, so the link has a
page of its own (`Arriving`), one visit from the press on, which says where it leads nowhere or could not
be looked up; its conversation takes that place with no slide. Everywhere else a line over the page that
stands says that a link leads nowhere (`Agents::led_nowhere`). Nothing else there says it, so the line
stays until the reader puts it away or goes on.

## What is wrong in a form

A field of the forms that make an agent and change its setup says itself what is wrong in it
(`src/problem.rs`): as it is typed in, or, where it was left empty, once the form was sent so. What no one
field is at fault for, such as a refusal, stands over the form's buttons.

## What it follows

Every screen stands the questions it is drawn from and reads again when one of their answers moves
(`crates/sdk/view/README.md`); no table or key of harness, identity, model, files or ownership is
named here. An answer that moves crosses whole, so what moves alone is asked alone, and a list is
the numbers in it and one question for each row drawn:

- The list asks `Setups`, one question for how every agent is set up, since no work moves that, then
  each agent's `AgentNow`, all that moves as it works in one small answer, and one `UsageSums` for the
  lines of every row. Each agent is a read of its own (`src/roll.rs`), so the one that moved is the one
  read again. Whether an agent would be answered is harness's to say (`Serving`), asked once an agent, and
  nothing here works it out from accounts: a program that runs on its person's computer answers without
  one. The agents' names are read with the list, which is grouped and noted by them.
- A screen rests on the agents it draws (`Agents::rests_on`). In a window the list stands beside an
  agent's page, an open conversation and what it uses (`Screen::is_beside_the_agents`, which lays the
  panes too), so those rest on every agent. On a phone they rest on their one agent, as a page of an
  agent's setup or usage does everywhere, and ask nothing of the others however many there are. A link
  opened cold there reads that agent's setup by `Card`, and while a conversation's agent is not read
  yet, nothing is asked of any. What was read of the others is kept, so the list stands at once on the
  way back while each is asked again.
- Every other name is asked for by account as it is drawn (`view::accounts`), a room's by its id with
  what names it (`read::name_rooms`), and the Setup's room finder asks for the rooms a typed
  word begins (`rooms_trait`'s `Named`), a page at a time: no screen reads every account or every room. Whichever
  read came upon a room's name says it to `Agents::hear_rooms`, and every screen calls it by that.
- An agent's conversations are `SessionNumbers` and one `SessionRows` for each. More asks for more
  numbers, so every row shown is followed.
- An open conversation asks its own parts (`read::parts`) and the reply forming from after the pieces
  it holds (`PartialSince`). It lists the first page of the input waiting behind the loop and counts
  the rest. While it waits on its model, the page of what it uses says which one and when it last moved,
  in the colour of a warning where no account of that provider has taken what it asked
  (`Turns::unanswered`). How the call itself goes is on the screen of the program that asks the providers.
- The words of the reply forming are heard as they are written, where harness says the reply is said
  (`working_view::Heard`), and adding them asks the chain nothing.
  They are shown while the chain is at the same reply and holds no more of it (`Forming::partial`):
  what landed past them, or a reply that failed, stands in their place. A host that follows no lane
  shows what landed alone.
- The end of a record that the reader has before them goes on with no word lost. Once `PartialSince`
  tells no more of a reply its words stand as they were, since it may be over or go on where this reader
  may not read it. What came after the last row is then read as a whole (`talk::Newest`): first which
  reply is being written (`ReplyForming`), then the frames, so all that became of the replies before
  that one is among them. Then the rows are laid and the words go in one draw. A reply still being
  written keeps its words, and is asked about again when the conversation moves. The row
  of an answer that was read as it was written starts unfolded, and whoever reads up in a long one stays
  where they read. Where the end of the record is out of sight, or more came at once than a reader follows,
  the rows are laid as they are counted and read as they are drawn. `src/tests/ended.rs` holds it.
- As words of the answer itself come, not its thinking or a tool's input, the view sends
  `Haptic::Murmur`, which only a reader who turned it on feels. What had landed before the
  conversation was opened sends none; the words of an answer opened midway come at once and send
  theirs at once.
- Only the page of what a conversation uses asks about its context and newest turns. The latter
  reads again on a new input or a turn. Its count since the last message comes from those frames
  alone, never from what the reader opened in Record.
- Usage of the hours that are over and of the hour being spent are two questions. A table is the
  first rows of the hours that are over and, for each name `UsageNames` says is used now, one
  `UsageSums` (`usage::ranked`): a name in neither cannot rank above those rows. Only the open tab is
  followed: Metrics its sums, Calls its calls. Both count what a model and a tool were called, and say so,
  where Stats counts the requests to a model. Where models answered and nobody told what that took
  (`UsageStat::is_counted`), as for an agent that counts no tokens, both leave the figure out rather
  than say zero. Behind every tab stands the number of calls,
  which the Calls tab is labelled with (`usage::count`). Refresh moves the range up to now and says the
  figures are up to date once they are read, or why they were not, over the ones that stand.
- The day's work asks, of each agent that moved in it, `UsageThreadHours` for the hours that are over
  and for the hour being spent. The conversations those name are asked in blocks of neighbouring
  numbers, `OpenedAt`, `StandingOf`, `agents::At` and `LinksOf` for each block: hundreds move in a day, so one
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
- Each conversation of a page stands its `Thread`, its `UnderWay`, whether it stopped, and the `Moments`
  after the newest it holds; the ones before are read as the page is drawn further back
  (`src/run.rs`, `src/record.rs`). Counts at times that are past are asked once, since they never move
  once harness has noted the conversation, and none is asked before that,
  and the count of now with the conversation (`StepsAt`).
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
| The agents, as the list and an agent's page say them | `Roll` | the list, and one row for the agent that moved; the line above an agent's tabs and its profile under them, for that agent alone |
| The day's work, everyone's or one agent's, laid on its shelves as it lands | `work::State` | the shelves, and one row for the piece that moved |
| Everyone's page: what `work::State` laid, told as words (`front::Read`), and who is at work, which it follows itself | `Front` | that page, each line of which is a memo of what it says: a step an agent takes draws its one line |
| The day of the agent whose page is open, with the hour under a hand and the one it kept | `day::State` | that day and the page that holds it, whose head and shelves rest: its face and words, its columns and each line are memos of what they say |
| How each conversation stands and the way it came | `record::State` | a conversation's Progress, each part of which is a memo of what it shows, and the rows that lead to one |
| An agent's setup and conversations, and the plans its answers use up | `Detailed` | that agent's page, one row for the conversation that moved, and the plans alone as time moves their words |
| Usage and calls of one agent | `usage::State` | the open tab, and the tabs, which count the calls |
| What was used in the hours the Stats page tells, what is usual, the prices, and the hours a hand is on or left kept | `stats::State` | that page, each agent's line and each day of the map a memo of what it says |
| The conversation whose record is read | `Talk` | messages and folded work, the frames they open to, and the page of what it uses |
| The reply being written | `Forming` | that reply |
| Whose move it is at the newest thing each listed agent's calls started | `Standings` (`Agents::whose_move`) | the list, and one row for the agent whose wait passed to a person or back |
| What the words of a wait need: what the thing waited for is called, when a block comes | `Waits` | each part that says a wait, and `Front`, told of it anew |
| The models a provider offers | `Offers` | the picker |

A row is a memo of the few words it says (`lately::Listed`, `detail::Session`), so it is drawn from
those and from nothing else. An agent of whom nothing is on the screen draws nothing as it works: the
root tells the roll whom the page shows (`Roll::drawn`), and the shelves and waits that rest on every
agent hear `roll::Moved` instead. Whether the page that stands is read is one answer to the root, which
is drawn as that answer turns and not as the subjects it is made of move (`Entity::tells`, `tells_with`):
a task that moves draws its line. An "ago" is drawn again at the head by which it reads otherwise.

What follows from several of them, such as which conversations the record asks for, is said in one
place, `Agents::settle`, once all that landed together has (`cx.once_all_landed`). `src/tests/parts.rs` holds both: an agent
off the page at work for ten blocks, and one of the list that moved. `src/tests/roster.rs` holds what
the screens ask among three agents and among forty.

## By the keys, and unseen

Every list is one Tab stop, walked by the arrows (`Agents::walks`, over `design::options`): the agents of
a group, the rows that lead to a conversation, the pieces of a day, the rows of a table and the
columns of a chart. The agents of Stats are one too (`stats::State::walks`, over `design::rows`): up and
down go from agent to agent, left and right to what the unfolded one holds. `Walked` keeps where the
person stands in each by the row's name, so a list that moves under them keeps their place. A page
opened from a list takes the keys to its Back, but for an agent that opens beside the list. Coming back
owes them to the list the person left, or to the press that opened a form, until what that page draws is
read (a `design::KeysOwed` of `walked::Turned`, which `Agents::follow_the_turn` pays). What opened from
within a conversation's page, the steps of a moment or what it uses, gives them back to what opened it
(`Agents::turns_back`). Everyone's page (`src/ui/front.rs`) is no list: each line and press of it is a Tab
stop, and its sections are heads. `Front` keeps the press the person left it by, and that press is what
they are owed; one that is gone once the page is read gives them to its first press. A press the page
repeats says which work, agent or
section it is for (`Try again: Keep receipts for seven years`). A line in
large letters stands under its face and is read whole, and the cards of what waits on the reader take the
whole width with "Answer" under them. A press asked for again, which closing a conversation is, has the keys on
its Cancel and gives them back to what asked for it (`Agents::arm`).

A row is named by all it draws (`Listed`, `Way::heard`), numbers and state with their words: a new thing
on a row goes into its name too. An agent suspended or revoked says that where another says what it does
(`State`), and is called by its name alone beside it and wherever the name is what is written, as in a
rename (`words::name_alone`). Where nothing beside it says so its name does, as "Scout (suspended)"
(`Called::name`); a phone's title, which is cut at its end, leaves it to lead the line under it. What was said, sent, came back or went wrong can be long, so it is never
in the name of a folded message but in its description, which a person passes over to hear the next
row. A call says what it did and what went wrong. Each half of the open call says what a press on it
opens (`Half`). Each
part of a page opens with a head, and so does each day of a record, for a person who goes from head to
head. Words that hold links lie under no press: a moment that is unfolded is folded by the line under it,
and a step by its head, so a link in them is a press of its own.

What happens without a press of theirs is told once, by `src/unseen.rs`: a write on its way, its end
or its refusal, what a confirming press does, and, of the conversation or the piece of work that is open,
the line newly said of it, its answer, that it stopped or that it waits on the reader, numbered by when
that came, so what is only named or worded later is no news. The steps an agent takes are on the page to
be read and are never told.

## In large letters

Larger letters leave a phone's screen less room (`Ladder::narrow`, the view crate's README): there a
row's words go on and its parts go under each other, a table's row stacks its numbers under its name,
each with its column's word, and a line that opens whole when pressed stays cut.

A desk's lists turn by the room beside the list of agents (`side_fits`), never at one width for the whole
pane. A row's name and state give way first. The list of agents has one row at every width, and the rows
that lead to a conversation stack what they say at every width. `src/tests/narrow.rs` holds each.

On Stats a row stacks the same way, an agent's own hours go, and the amounts over the days are told under
a hand alone, as an hour's are: seven of them have no room beside each other.

## A write on its way

A create, an edit, a save of a setup, the first team and each act on an agent or a conversation is sent
by the view and heard to its end whatever page stands by then (`src/sends.rs`). One that got no answer
is followed on the chain, so its form waits until a block says how it ended. The form that sent it
holds it while it is open and says its refusal; once that form is out of sight the notice says it, with
what was asked for. A notice goes by itself once there was time to read it, and at once where the reader
puts it away, acts again or leaves the page. It and
the line that says what is on its way lie over the page and move nothing in it. The
press that was made says it is busy, and the ones beside it are shut meanwhile (`Sent::asks`,
`ui::asks`); a row of the phone's sheet pressed then closes the sheet, so what is on its way is seen.
The line stands from when the app has nothing left to ask the reader about it (`Host::under_way`), so it
never says that something is being done while they still decide. What they decline there they know of:
nothing tells them, and what they were at stays open with the words they typed
(`sends::Undone::Declined`). Taking an agent back, suspending and revoking it are identity's: the app asks before it signs one,
in the words identity gives it, so a press sends it and nothing here asks first. Closing a conversation is
harness's own, and that is asked here. What harness refuses for an agent kept outside it, a new
conversation, a claim and taking it back, is not offered (`words::runs_here`).
Only a reader who stayed where they pressed is taken on: to the agent they made, or to the list once
they took one back.

A save of a setup writes what was changed in the form and nothing else. It reads the file as it
stands then, lays each changed field on it, and each tool or room put to a list or taken off it, and
commits over the snapshot it read, so what another writer put in the file while the form was open
stays, and so do the file's mode and meta (`setup::Change`). A model and the provider that answers it
are one choice. A save or a rename with nothing changed sends nothing.

## Model accounts

The accounts agents are served with are the `model` program's, and they are shown and changed
in its own view, Models (`crates/app/model-view`). This view only reads them:
`src/read.rs` counts each provider's accounts and how many are ready now and reads its name, and how the
ids of its models tell which is the newest, by the `harness-provider` trait, and
`src/ui/model_pick.rs` is the one picker of what an agent answers with, a provider, one of its
models and how hard it thinks: a new agent, an agent's Setup and the first team all draw it. What is
picked is written as the trait says a new agent's settings name that provider, by the program that
adapts it (`Provided::in_settings`). A file that names it by its word is read alike and keeps saying so.

The picker draws the models harness keeps for its provider and sends `ListModels` once as it opens
on one and at every pick of one, so the provider is asked as someone chooses; its question about
the kept list stands, so the models that changed redraw it. In the create form the list only fills
the Model field, which takes any name.

An agent reads "Not configured" where its settings do not read or name no provider, and "Can't answer" where harness
says why nobody takes its turns (`Unserved`, by `Serving`), which every state, notice and press goes by. Where harness
says that an account is what it lacks, the way to Models stands beside those words (`ui::mends`): on the agent's page and
what its conversation uses, and on a line of everyone's page that stopped, in place of "Try again", which would stop the
same way. For any other reason the words are those of whoever would take the turn, which say what mends it, with no way to
Models, and a line that stopped offers no press until somebody takes its turns again. So it is with a coding agent on its
person's computer that nobody may start, and with an agent whose calls no computer that holds an account takes, though
the same account answers others. The picker says of the provider its file names that it needs no account,
where it says of any other that none is held.

What is said of a conversation goes by that conversation, since one that began may go on where no new one does: its own
page and a line that stopped each ask about theirs (`Talk::unserved`, `Card::unserved_in`). An agent that takes nothing
new reads "Working" all the same while one of its conversations at work goes on (`Card::goes_on`), and only of such an
agent are those asked about one by one (`Roll::asks_about`). Its own page says meanwhile why nobody takes a new one.

A revoked agent asks no model again (`words::asks_a_model`), so its pages ask nobody for one: no way to
Models, no count of ready accounts, nothing about a file that does not read, no Edit and no Edit front
matter. Its Setup keeps the model, the provider and the file as what it was set to.

## A person's own plan

An agent that runs in a person's own coding agent uses up that person's plan with its maker, which no account in Models
stands for. `read::done_whole` asks the program its settings name for its provider who takes its turns (`Through`, of the
`harness-provider` trait) and asks that one of the provider for this agent (`Of`), whose answer names the plans. Nothing
here knows which program or product that is. One that fails at it leaves the rest of the page.

`src/ui/plans.rs` draws each over the tabs: whose plan it is, and its limits as Models draws an account's, by the same
words and bars (`crates/sdk/limits-view`). The limits of one part of a plan stand together, the shortest first. A plan
nobody could read, or whose product doesn't say what is used, is told as that and shows no figure. `src/tests/plans.rs`
holds it.

The same answer says whether the agent hides what it reads and thinks (`hides_steps`), or nothing where that program can
hide none. `src/ui/hiding.rs` draws it as a switch on the Setup tab, for whoever manages the agent and nobody else, since
only they may send the trait's `HideSteps`, which goes to the program that answered. `src/tests/hiding.rs` holds that,
and how a hidden step reads.
