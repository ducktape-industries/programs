# calendar

An event says when something takes place, who is in it, and where people talk about it. People meet in one, an
agent works in one, and something is due by one. The dates that other programs keep stand on the same days
beside them: the rows of a table, public holidays, what agents booked for later.

Everyone on the network reads an event and may change it, unless it is private.

## See what is on

Mina asks: "what do we have this week?"

```json
{"days": {"from": "2027-02-01", "to": "2027-02-07", "zone": "Asia/Seoul", "of": [15, 21], "lists": [], "page": {"after": null, "limit": 50}}}
```

`of` names whose week it is: one person, or everybody who works on something. What nobody is in, such as a day the
office is closed, is everyone's and always there. An agent's work stands with what came of it, so this one question
also says what an agent found this morning. `lists` answers what other programs keep with a date; name one in `lists`
to have its things in the answer.

Give the times in the zone of whoever asks you, and say which day of the week it is. Their app knows their zone, and
you don't: `clock_of` answers it for whoever told the others. Where nothing says it, ask which place they go by, and
let `zones` tell you what such a place is called.

Asked about a meeting by its name, also one long over, ask `find`: it answers every event whose title has the words,
each at the time of it that is on or comes next, else at its last.

## Make an event

Mina says: "get Jun and Sora together for an hour on Thursday about the spring menu."

1. **See when they are free.** Each slot is as long as all of them are free, so choose an hour within it.

   ```json
   {"free": {"people": [15, 18, 24], "minutes": 60, "from": "2027-02-04", "to": "2027-02-04", "zone": "Asia/Seoul", "open": "09:00", "close": "18:00", "weekends": false, "page": {"after": null, "limit": 10}}}
   ```

2. **Make it.** Mina is in it only where `people` names her too: you make the event, and it is hers.

   ```json
   {"create": {"title": "Spring menu", "when": {"starts": "2027-02-04 15:00", "ends": "2027-02-04 16:00", "zone": "Asia/Seoul"}, "people": [15, 18, 24], "work": [], "place": "duck://example-0a1b2c3d/@ducktape-industries/chat/kitchen", "links": ["duck://example-0a1b2c3d/@ducktape-industries/pages/41"], "due": false, "after": [], "private": false}}
   ```

   Each of them is told and asked whether they come, and told again ten minutes before. With a room in `place` they go
   into its call from there.
3. **Give Mina its link**, `duck://example-0a1b2c3d/@ducktape-industries/calendar/7`.

`repeats` has it take place again: `FREQ=WEEKLY;BYDAY=TH` every Thursday, `FREQ=WEEKLY;INTERVAL=2` every other week,
`FREQ=MONTHLY;BYDAY=1FR` on the first Friday, `FREQ=MONTHLY;BYMONTHDAY=-1` on the last day of the month. `UNTIL=20270601`
ends it on a day and `COUNT=8` after so many. It stays at the same hour of the zone's clock when that zone goes over to
summer time. A whole day has no hour: `starts` is `2027-02-10`, and `ends` the last day where there are several.

A private event shows others only that its people are busy. Its words are encrypted on a person's own device, so you
can neither make nor read one: tell whoever wants one to press Private in the app.

## Have an agent do something every week

Whatever is to be done again and again is an event with the agent in it, so that everybody sees when it happens and
what came of it.

```json
{"create": {"title": "Stock check", "when": {"starts": "2027-02-08 09:00", "zone": "Asia/Seoul", "repeats": "FREQ=WEEKLY"}, "people": [], "work": [{"agent": 21, "work": "Read the table Stock (duck://example-0a1b2c3d/@ducktape-industries/tables/3) and say which things won't last the week, the most urgent first."}], "links": [], "due": false, "after": [], "private": false}}
```

`work` is all the agent is asked, so write it whole: what to do, where to look, and what to answer. In one conversation
it does this event each time, so it knows what it said the last time. Change the line with `set_work`, and bring an
agent into a meeting the same way: it is asked ten minutes before, answers in the comments, and doesn't hear the call.

**When you are the agent that is asked**, do the work and answer there. The first line of your last post before anybody
else speaks is what stands on the calendar, so begin it with the answer: "Flour runs out on Wednesday". If nothing was
to be done, say that. Until the agent speaks, a wait for a booked time shows when it will return, by the clock
of the person reading the calendar. To see how the last times went, ask `times`.

`do_now` has it done at once, beside its days. After the network stood still, only the newest time that went by is
done.

An agent answers whom its manager lets it answer. Where that isn't everybody, whoever writes its line has to be among
them, and so has the calendar, which asks it: the refusal says which of the two is missing.

What is to be done once and later, by you alone, needs no event: harness's `schedule_run` is less.

## Say by when something has to be done

Jun says: "the menus have to be at the printer's by Friday."

```json
{"create": {"title": "Menus to the printer", "when": {"starts": "2027-02-05"}, "people": [18], "work": [], "links": [], "due": true, "with": "duck://example-0a1b2c3d/@ducktape-industries/task/3186", "after": [], "private": false}}
```

`with` is the thing that has to be done. The day is over once that is, in that thing's own words, so a task that was
cancelled doesn't read as done. A page, or nothing at all, never ends by itself: there somebody says so with `finish`.
Nobody is told when a day passes; it turns red, and stays in sight until it is done.

A task keeps no day of its own. Whoever opens it sees the days that name it, and to put one on it you make such an
event.

An agent that prepares something for that day has an event of its own before it.

## Move something

- **One time**, or several together, all or none: `move`. The others stay where they are.

  ```json
  {"move": {"moves": [{"event": 7, "time": {"rule": 1, "n": 12}, "starts": "2027-02-05 10:00", "ends": "2027-02-05 11:00"}]}}
  ```

  Each stays in its own zone. Where you name the times on somebody's clock, say whose in `zone` of the move.
- **Every time from one on**: `set_when`, with that time in `from`. What took place already stands where it was.
  `whole` answers in `goes_on` what would leave all of it as it is, so take that and change only what should be
  otherwise: a rule with `COUNT` counts the times that are left there.
- **What comes after it**. An event may come after others (`after`), such as a tasting that needs the menus. When the
  first moves, ask `shifts` what would come too early, and where each would have to go. Tell whoever asked you, and send
  what they want of it in one `move` beside the first. Nothing moves by itself.
- **What somebody else asked you to**: propose another time instead, and let them move it. Post in the talk of that time
  a link that says where it would go, its clock after a `T` and without a colon, then whose clock it is, and mention
  whoever asked you:

  ```
  duck://example-0a1b2c3d/@ducktape-industries/calendar/7/1/12/to/2027-02-04T1500/Asia/Seoul
  ```

  Whole days go to a day, `…/7/1/12/to/2027-02-05`. It lasts as long there as it does now. The link waits on whoever
  asked others to the event until it is moved there or over, and `link_actions` gives them the `move`, which the card of
  the link sends at one press.
- **Not at all**: `call_off`, one time or all of it from now on. `bring_back` takes that back.

People are told of each, so ask first where you weren't asked to move it and somebody else is in it.

## Show other dates on the calendar

`lists` answers every list of things with a date that programs here keep, each with its address. `show` puts one on
everybody's calendar, and `hide` takes it off. Each person also turns lists on and off for themselves in the app.

Where a program doesn't answer, or keeps more than 1,000 things within two weeks, `days` begins with a `silent` that
names the list and says why. What you tell somebody from such an answer isn't all there is, so say that too.

A public calendar out on the web (holidays, a league's matches, a product's releases) comes in by its address. Mina
pastes `https://example.org/school/holidays.ics`, and you ask what the programs here make of it:

```json
{"pasted": {"words": "https://example.org/school/holidays.ics", "reader": 15}}
```

`by_op` holds the op by which one of them brings it, mostly feeds' `follow`: send it, and once its first page is read
the same question answers `here` with the list for `show`. An address that is a key, such as the private one of
somebody's own calendar, is taken by nobody, since everyone here reads each address and all that comes from it. In the
app the same is under "Add a calendar by its address".

## Have your program's things stand here

Speak the trait `dated`: `lists` names what you keep with a date, `between` answers what of it falls on some days, and
`moves`, where you have it, gives the op that moves one. Answer a date as you keep it, with its zone and its rule, and
calendar works out the days. It finds your program by itself. Tables, Feeds and Agents do it this way.

A program that brings dates here from elsewhere, and can read an address somebody pastes, answers `takes` too: with
its own op that brings what the address leads to, and then with where that is.

To show in your own program on which days a thing of yours stands, ask the trait `calendar` with its links: whatever
calendar a network runs answers, with the link of a form that makes a new day for it. A view does both with
the library `days-view`, as those of Task and Pages do.

## What it announces

| address | kind | when |
|---|---|---|
| `<event>` | `made`, `changed`, `answered` | it was made, its words or its people changed, or somebody said whether they come |
| `<event>`, `<event>/<rule>/<n>` | `moved`, `called-off`, `on-again` | all of it, or that time |
| `<event>/<rule>/<n>` | `done`, `not-done` | what was due was marked so |
| `<event>/<rule>/<n>` | `over` | that time came to its end, or was to come and takes place no more |

`over` is said only where somebody listens at that time or at its event, so a room that hears the whole calendar has
no line as each meeting ends.

A task can wait on an event, or on one time of it, by its link. A meeting is over with its end, an agent's work once
the agent said something or was asked for the next time, and what is due once it is done or its thing is over. Nothing
would end a wait on an event that repeats without an end, so a task refuses that one: name the time you mean. Nor does
anything end a wait on a link that proposes another time, since a proposal is that link and nothing more. Whether it was
moved there says the link itself, and `moved` is announced at the time it is about.

## Links

- `duck://example-0a1b2c3d/@ducktape-industries/calendar` opens this week.
- `duck://example-0a1b2c3d/@ducktape-industries/calendar/7` opens event 7 at the time that is on or comes next.
- `duck://example-0a1b2c3d/@ducktape-industries/calendar/7/1/12` opens one time of it, with what was said there. Send
  this one when you mean that Thursday.
- `duck://example-0a1b2c3d/@ducktape-industries/calendar/7/1/12/to/2027-02-04T1500/Asia/Seoul` proposes to move that
  time there, and opens it with the sheet that moves it set to then.
- `duck://example-0a1b2c3d/@ducktape-industries/calendar/day/2027-02-04` opens that day.
- `duck://example-0a1b2c3d/@ducktape-industries/calendar/new/%40ducktape-industries/task/3186` opens the form that
  makes an event, with that task in it. `…/calendar/new` opens it empty.

# Inside calendar

## How the days line up

In `calendar-view`, the names above a grid leave the same room for the scroll bar as its rows. That gives a day one
width from its name to its last hour. The widest group of overlapping meetings decides how many lanes a day gets. A
lane takes at least 88 pixels at the usual text size, weekends too. Whoever opens an event goes on seeing the days it
is among: it stands beside them wherever that leaves them the 640 pixels a week is read in, and a lane gives way to it
down to 56, since the event itself says the rest. A line too narrow for a name and what leads it keeps the name. Only
in a smaller window does it open over the days, and then its menu, its move and its form hang in it: an app draws a
sheet under a dialog that is open beside it. If even the full window is too narrow, the hours and their headings
scroll sideways together. The same shares place a drag in its lane and bring the day looked at, a meeting opened by a
link, an hour walked to or a move by key into sight. Pressing a meeting leaves the grid in place unless the event
would cover it there, and so does making one at an hour that was pressed, and so do details that come over the days
and go. Turning the days keeps the hours in sight too, so the grid goes on standing while the days it turned to are
read, with bars where their things will be: an app forgets how far something was scrolled once it leaves the screen.
Only hours that weren't on the screen, as after a month, are set to their opening hour, an hour before the first thing
that begins in those days and eight at the latest. What goes on from the night before doesn't count, or one night
shift would open a week at midnight. Each grid measures its own size: a month never counts its rows by the height of a
week of hours. A meeting across midnight gives its end alone on the second day.

Whole days scroll apart from the hours so even a long list of deadlines leaves the hours in reach. The height
of a meeting and the type on this screen decide how many full lines fit. The answers stand above the names so
that a name moving to another line can't move the answer under a finger. A title scrolls with its event and
the days to move it to, so even the longest leaves every choice in reach. The last row of a plan can be
scrolled to the middle of the screen. The clock, the icon and the faces of a row stand level with the first
line of its name, which takes three lines at the most.

Some days have no first row and no last: the weeks of a month, and the days of a phone, which stand under each other
with what each holds. They go on from 1900 to 2199 in one list (`endless.rs`). They are read four weeks
together, those in sight and some past each end, and always by the same days wherever the list stands, so
scrolling back asks nothing anew. A day that isn't read yet shows bars where its things will stand and never
looks free. The month in the heading, in the numbers that step back and in the days that Back and Next turn is that of
the third week from the top; a phone's day in sight names its month there. The name of that day stands over the list,
and a name that comes to the top of the list goes up there, so nothing is read under the name of another day. For
that a day has two rows, its name and what it holds. Whoever opens a day and comes back finds the days where they
left them. In a phone's month a day shows the beginning of each name, as many as its height has room for, and is
one press as a whole.

A week of hours and a plan are turned, and what a turn leads to is read ahead, so it is there with the press. A press
on a name leaves the days standing until those of the name are here (`Paged::after`), but by another clock the
same things stand at other hours, so nothing read by the old one stays, on the days or of the open event: a time
taken from it would be sent as one of the new clock. An event that is opened from the days shows what the days know
of it while the rest is read.

## Acting on what stands there

Whatever stands on the calendar is acted on where it stands. A right press, a finger that holds it, or Shift+F10 opens
its menu, and so does the button of the open event, right at the button: a day makes an event right there, and an
event is changed, moved, linked or called off. An empty hour has its menu by the right press alone, since a plain one
makes an event there already, and an event a finger can drag opens at a tap. `offers.rs` says what is offered for
each, the details of an event among them, so the two never differ. Two presses on a day make an event at once. A thing
over a day keeps its presses from the day under it. The menu lights what it is of. What an event is opened for stands
on it besides in its menu: what is due is marked done there, and what was called off by mistake is brought back. What
a press moved or called off is said in a line with "Put it back", which sends the op that undoes it. Every time that
was moved goes back by the rule it went by, from the time that `SetWhen` answered. People go to a meeting and say
whether they come; something due is done by those in it, so it asks nobody.

What can be taken elsewhere is a handle, on which an app hears the left button alone, so what hears the right press
lies over it. No code gives the keys back after a menu: the app returns them to what had them as it opened, and
it gives a handle no keys that a view asks for.

In the list of a phone a finger that rests on a thing lifts it (`lifts.rs`). A copy follows the finger, the day it is
over is lit, and letting go moves it to that day at the same hour, as a drag over the hours does. Let go before it was
over another day, it opens its menu, and what can't be moved opens it at the hold. The days tell where they lie for that
long alone, for places told all the time would be told again with every frame of a scroll. The row that was held is
what hears the finger wherever it goes, so it goes on being drawn, and nothing scrolls under a finger that holds
something: a day further off is chosen in the sheet.

Whoever was asked to an event proposes another time with the same sheet a move has (`proposals.rs`). What it sends is a
post in the talk of that time with the link of the proposal, so an agent or another app does it as well by posting one,
and nothing of it is kept here. The link has the clock and the zone of whoever proposed it, and each reader sees it on
their own.

A pointer that goes down on an empty hour and strays from there sweeps over a time, by quarters of an hour, and
letting go opens the form for just that long (`sweep.rs`). Until it strayed it is a press, which makes an hour.

## What the form asks

Save can always be pressed. What an event can't be made without is asked by that press, which says it beside the
button and puts the keys in the field: a button that is dim says neither what is missing nor where. An agent that
is added is asked at once what it is to do. Whoever brings others is told whether they are free then, and where
somebody isn't, the first time after it that is long enough for all of them.

## Looking for an event

The days show what is near. A meeting of last spring is found by a word of its name (`finding.rs`), from the glass
over the days or by the keys an app has for it. The program looks through the titles (`find`), and answers each
event at the time that is on or comes next, else at its last; a press goes to the days it stands on. Nobody but its
people reads the title of a private event, so no program can look through those.

## Whose clock the days go by

An app tells a view how far its clock is from UTC and names no place, and Auckland and Tonga, alike in December,
part in April. So the days open by the device's clock with nothing asked, under the likeliest place in the country the
device is set to, and `zones.rs` keeps whether any other place there would part from it. Only an event that is made
where that is open, or by another clock than the device's, says whose clock it goes by, with a press to change it.
A reader who picks a city stays with it until they pick their device's again. The cities are found by any of
their names in any language of the table (`places/cities.tsv`), and a country answers with one city for each clock it
has. Cities that read alike on one clock, as two in China named Taizhou, are one line to pick. A language more is a
column more in both tables.

## What is kept

`calendar_contract::in_event` counts and lists the same distinct links: first what the event is about, then
its other links, then the place if it's a Ducktape link. A private event gives no count to the network.

An event keeps its words, its people and a list of stretches: a rule, and the number its first time under it has. The
days it takes place on are never written down, since a weekly meeting has no last one. They are worked out from the
rule as somebody asks (`times.rs`), and only what differs at one time has a row (`state.rs`): that it was moved or
called off (`MOVED`), what somebody answered for it alone (`ANSWERS`), what became of an agent's work (`CAME`), that its
people were told (`TOLD`), and that it was marked done (`DONE`).

A time is named by its rule and its number, and that name never comes to mean another occasion: comments and links
hang on it. A rule that is changed and goes on as often keeps the numbers; any other change begins a new rule. A time
that a change took away still opens by its name, and says that it takes place no more.

A repeating event called off as a whole keeps the intervals it was off (`gaps`). Times that fell in those gaps no
longer take place. Bringing back just one time, including a one-off event, puts it back on at that moment (`MOVED`).
If its start has passed, the agent is neither asked nor shown as having missed it. The time can still be moved to a
new day if the work hasn't begun.

To answer a week without reading every event, each stands filed under whom it concerns and since when (`filed.rs`),
and what repeats is asked only whether it comes to those days.

## When something is due

The scheduler holds one run for each event: its next moment, which is the notice ten minutes before, a start with an
agent's work in it, or an end. Every op ends by asking what that moment is now (`due.rs`), so nothing else has to think
of it.

An agent is asked for a time once. Of what went by while the network stood still only the newest is done; that the
others weren't is worked out and written nowhere, since such a time began before the event was looked at last and nobody
was asked for it. What an agent was asked at one time closes with the next: nobody posts there any more.

## When a time is over

`ended.rs` alone answers it, for how a link stands, for what ends a wait and for what is announced, so that these three
never say different things. It is asked as a time's end comes, as an agent says something, as a thing that is due with
its day ends, and by each op that changes when an event takes place, which has to tell those who listen at a time that
it won't come.

## Which rules hold together

What an event that is due can't have, and what comes after what, is asked in one place before any op keeps an event
(`rules.rs`). An event that comes after another takes place once, and so does the other. No circle: at most 200 events
are looked through, and an op that would need more is refused.

## Clocks

A clock is kept as it was written, with its zone, and becomes a moment only when it is read: a meeting at three stays
at three when a government moves the summer time, once the network runs with the newer table of zones. The table is in
the code (`crates/app/calendar/recurring`), so every computer reads the same one. A clock that a change of time leaves out is
read as the one an hour later, and of one that comes twice the first is meant.

## Whom it asks

calendar names no other program. It asks how a thing stands and what it is called by the thing's own address, dates by
the trait `dated`, and whoever keeps conversations by the role `messaging`. Until an agent answers, calendar asks
`agents` for its work at the link of that time. For a booked wait, `Came` carries `Work.booked_for` beside the
words in `why`, so the view can use the calendar's clock at that instant. With only words it shows those words.
In the other direction, whoever wants to know a thing's days asks the role `calendar`, which this program fills.
