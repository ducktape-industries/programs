# metrics

Every figure this network has, in one place: how the network, each program, each computer and what a
program keeps are doing now, how they went, and what they were a week before. Each is read every five
minutes and kept, so that a slow minute somebody was not looking at is still there the next morning.

A program that nobody here has seen before has figures as soon as it runs, and prepares nothing for it:
the computers that run it count its ops, its tables, its queries and its time by the names in its own
code. What only that program knows, such as how many orders wait, comes with its code where the code
says so, and anybody makes a figure of it from outside, with one op.

metrics judges nothing and wakes nobody. Whoever wants to be woken sets a condition on a figure where
the network has a program for that; each reading is announced for it ("What it announces").

## See how something is doing

Mina says: "the shop has felt slow since yesterday." The shop runs on `acme/orders`.

1. **Ask what is known of it.** `{"program": {"program": "acme/orders", "page": {"limit": 50}}}` answers
   everything there is of one program: each of its ops with how many ran, how many were refused and how
   long one takes, each of its tables with the rows added, written and deleted, its time in blocks, each
   of its queries with how many were answered and how much work one takes, and the figures somebody made
   of its answers. Each says what the newest reading was, what it is over the last hour and day, and what
   it was over the same hour and day a week before. Read `op-time@95` beside `op-time`: it is what 95 of
   100 ops stayed under, so a few that take seconds show there while the mean looks fine.
2. **See how one went.** `lines` answers one value a step from one time to another. A bend is a time to
   look at: `landed` of programs says which code went live around it.
3. **Look beside it.** Where the program itself is as it was, something else holds the network up:
   `standings` of `blocks-a-minute` and `behind-now`, then `moved`, which answers what changed most on the
   whole network, largest change first.

You need no name to begin with. `figures` lists what there is, and `moved`, which answers of yesterday unless
you name a day, is a good first question on any morning. Where it answers nothing, `compared` says whether the
day had another to be laid beside at all: on a network's first day none has.

**A null is a time in which nothing was read, never a zero.** So what is younger than a week has none for
the week before, and 0 means that it was read and there was none. How one is taken over an hour or a day
depends on its `takes`: what stands is the mean of its readings, what grows is how many came, a mean is the
mean of all that came then, and of a time it is how long ago that was. Where a span has a gap in it, what
grows is as many as would have come at that pace. What came before the first reading nobody knows, so what
grows has no `day` until it was read for a whole one: until then `hour` and `newest` say how it goes. Things
stand in the order of the longest of the three that each has, so what grows stands in the order of the number the
Metrics screen says beside it.

**A figure that `takes` a spread knows more than its mean.** Its id with `@` and a number from 1 to 99 after it is
what so many of 100 stayed under: `op-time@50` is the middle one, `op-time@95` what one in twenty was past. It
goes wherever a figure's id goes, `figures` and `moved` name the `@95` of each by themselves, and any other figure
has none. What is answered is the upper end of a bucket, less than a tenth above what was measured.

Three figures say why others stand still. `unread-for` is how long a figure made of an answer was not read,
and such a figure says why itself, in `trouble`. `silent-for` is how long a computer told nothing. Both count
the rounds that were held, so five minutes is as it should be also after a night in which the network slept.
`stood-still` is how long no block came once a round was due.

## Make a figure

Mina asks how many orders wait in each shop. Only `acme/orders` knows, and nobody ever fitted it to metrics.

1. **Look whether there is one.** `program` answers all there is of `acme/orders`.
2. **Find where it says so.** `network_schema` of the program lists its queries with what each answers. Ask
   the likely one once with `network_query` and look at the reply:

   ```json
   {"shops": {"items": [{"name": "Quay", "waiting": 7}, {"name": "Mill", "waiting": 2}], "next": null}}
   ```

3. **Try it.** `try` takes the same definition as `define`, answers what it would read and keeps nothing.
   What does not read is told with what is there in its place.
4. **Make it.**

   ```json
   {"define": {"program": "acme/orders", "figure": {
     "title": "Orders waiting",
     "meaning": "Orders each shop has taken and not sent yet.",
     "also": [],
     "unit": "count",
     "of": {"things": {"name": "shop", "title": "Shops", "also": []}},
     "takes": "standing",
     "source": {
       "query": "{\"shops\": {\"page\": {\"limit\": 500}}}",
       "at": "/shops/items/*/waiting",
       "thing": "/shops/items/*/name",
       "per": null
     }
   }}}
   ```

It is read then and there, and every five minutes from then on. What comes back is its number, such as
`17`, by which everything else names it. No other figure ever gets that number, so a condition somebody set
on 17 never comes to measure something else.

- **`at` is a place in the reply**, by the names `network_query` shows. A number there is itself, a list is
  how many it holds, a yes is one and a no none, and nothing there is nothing to say. `*` is each of a
  list, and a place that ends in `/*` counts them, whatever they are.
- **`thing` says what each of the list is called**, through the same list. Two called alike are added up, so
  `/orders/items/*` by `/orders/items/*/state` is how many orders stand in each state. Without `thing` all
  are added up and `of` is `network`.
- **`takes`** is `standing` for what is so now (orders that wait), `growing` for a total that only grows
  (orders ever sent: you then read how many came), `mean` for two totals that only grow, of which `at` is
  told for each one of `per` (time spent and answers given), `spread` for such a mean of which it is known how
  many were how large, and `since` for a time (the oldest order that waits: you then read how long ago, in
  microseconds).
- **A spread is worth having for a time people wait.** The program keeps a `Spread` of core's `abi::spread` beside
  its sum, calls `took` on it with each one it counts, and answers both. `at` is then the sum and `per` the
  spread, a list of `[bucket, count]`, whose counts are how many there were.
- **One figure asks one question.** Write the query's page as `{"limit": 500}`, which is as many things as a
  figure may have. An answer that goes on past its page is refused, since following it would have metrics
  walk another program's whole list every five minutes. Where there may be more than that, have the
  program keep the total and read that.
- **`is_whole` false** in `try` and in the figure's `from` says that a list came which is no page, so nothing
  tells whether it is all there is. Look in the program's guide before you trust such a count.
- **Nothing about one single person** belongs in a figure, since everybody reads all of them.

Whoever made a figure, or a member of the network's owners, puts other words on it with `reword` and ends it
with `end`, which takes away what was kept of it.

### When one is not read any more

The program changed and the place is gone, it refuses the query, or its list outgrew the page: the figure
stays, with why and since when in `trouble`. What was kept stands, and the time it was not read is null. It is
asked for again in each round, and goes on by itself once the program answers as it did.

A total that only grows and fell all the same is told there too: nobody can tell how many came since the
reading before, so that time is null, and what comes is counted on from the new total.

Where reading it broke off, because the query uses more than a run may, the figure rests (`is_resting`):
nothing asks for it again before it is mended.

`mend` says where the same thing stands now, or a cheaper query for it. The figure keeps its number, and
`changed` says since when it is read so. One that reads well cannot be sent elsewhere: once it reads something
else it is another figure, so make that with `define`.

## Put charts beside each other

Mina looks at the same three numbers every morning and says: "put them on one page for me."

1. **Look whether it is there.** `{"dashboards": {"page": {"limit": 50}}}` answers every dashboard with its charts.
   One that only lacks a chart gets it with `put_chart`, and Mina has one page fewer to look at.
2. **See what a chart would show.** `chart_lines` draws any chart, on a dashboard or not, from one time to another:

   ```json
   {"chart_lines": {"chart": {"most": {"figure": "op-time@95", "how_many": 4}},
     "from": 1798440000000, "to": 1798454400000, "step": 300000}}
   ```

   `most` draws whichever things of a figure are most in the time that is looked at, so a program that is new
   tomorrow stands there by itself. `things` draws those it names, called as `standings` calls them, and names
   none for a figure of the network as a whole. A chart has 8 lines at most.
3. **Make it**, with its charts in the order they are read:

   ```json
   {"make_dashboard": {"title": "The shop in the morning", "charts": [
     {"things": {"figure": "17", "things": ["Quay", "Old Town"]}},
     {"most": {"figure": "op-time@95", "how_many": 4}},
     {"things": {"figure": "blocks-a-minute", "things": []}}]}}
   ```

   The title is what people read, in their words, and stays as written in every language.
4. **Send Mina its link**, `metrics/dashboard/<number>` under this network's.

Every account may change every dashboard, so that nobody waits for whoever made it. `dashboard_changes` keeps
what was changed, newest first: by whom, when, and what stood there until then. To put something back, send what
it says:

| It says | Put it back with |
|---|---|
| `took` a chart, `before` another | `put_chart` with that chart and that `before` |
| `moved` a chart, `before` another until then | `move_chart` with that `before` |
| `put` a chart | `take_chart` of its number |
| `renamed`, `from` a title | `rename_dashboard` with that title |

A chart that stood in front of one that is gone too goes to the end, with `before` null. On the Metrics screen the
same list stands under the charts, with a button at each. Ending a dashboard, which only whoever made it and the
network's owners may do, is not in it: it takes the list along.

A dashboard keeps which charts were chosen and nothing of what they show, so one costs nothing while nobody looks.
It has no limits that tell somebody: that is a trigger's.

## Have your program say its own

Jun wrote `acme/orders` and knows which of its answers are worth following. He says them in its code, and
every network that runs it has them, in every language its `pack` brings, with nobody setting anything:

```rust
impl figures_trait::Figures for Orders {
    fn figures() -> Vec<Own> {
        let said = || (say!(orders_waiting), say!(orders_waiting_means));
        let (title, meaning, also) = Tongue::each(&PACK, said);
        ...
    }
}
```

The program lists the trait among those it implements (`program::implements!(Orders: figures_trait)`), and
each figure is a definition as `define` takes it, under a `word` of its own. metrics asks for them within five
minutes of new code landing. It is called by the program and that word, `acme.orders:waiting` for the word
`waiting` of `acme/orders`, which is the same on every network and known before the program runs anywhere.

Under the same word it is the same thing in the next version, wherever that version reads it from. A word the
code says no more, or says of something else (other things, another unit or another `takes`), is read no more
and says so in `trouble`. What was kept stands, so code that is put back and brought again goes on where it
was, with a gap. Give what is counted otherwise a word of its own. A `mean` that becomes a `spread` is no such
change: it keeps its word and all that was kept, and counts anew once, since its second total comes from elsewhere.

Nobody mends one from outside. A member of the network's owners takes away what was kept of one with `end`,
and while the code says it, it begins anew at once.

`figure` answers any of those a program says whole, which shows how one is written:
`{"figure": {"figure": "acme.orders:waiting"}}`. Pick what the program keeps as a total or a short list: each figure is a
query of its own, every five minutes, on every network that runs the program.

## What comes by itself

For every program, by the names in its code:

| figure | of | what it says |
|---|---|---|
| `ops`, `ops-refused`, `op-time` | each op | how many ran, how many of those were refused, how long one takes in a block |
| `rows-added`, `rows-written`, `rows-deleted` | each table | rows that were not there before, all that were written, and those taken out |
| `block-time`, `state-time` | each program | its time in blocks, and the part of it spent on its rows |
| `stored`, `rows` | each program | the bytes its rows take, and how many there are |
| `queries`, `queries-cut-off` | each program | queries answered, whoever asked, and those that used up all they may |
| `query-time` | each program | how long one takes that a person or a computer asked. What a program asks, for an agent or for work of its own, is left out, since no screen waits for it and it may take a second by design: `query-work` has what it costs |
| `queries-by-name`, `query-work` | each query | how many were answered, whoever asked, and how much work one takes: in fuel, which a busy computer doesn't change as it does the time |
| `memory` | each program | the most one run held |
| `placed-runs`, `placed-runs-refused` | each program | runs of its own code on the computers that tell, and those that ended refused |
| `placed-asks`, `placed-asks-refused`, `placed-ask-time` | each thing it asks, on each computer | how many were answered there, how many of those with a refusal, and how long an answer took |
| `placed-asks-waiting`, `placed-ask-longest` | the same | how many wait for their answer now, and how long the one that waits longest has |

What a program asks of the computer its own code runs on goes by the names of the host calls: `http.open` is
the wait until a server begins to answer, `http.while` the same for a request that is let go once the network
ended what it was sent for, as egress's and model's are, `http.next` the wait for each next piece of that
answer, and `submit` an op it sends. A request let go so counts as refused. Two are no calls: `http.connect` is
the computer's own way out to a server, from the name to the handshake, and `submit.landed` how long an op it
sent took to be in a block. So a server that is slow shows at `http.open`, `http.while` or `http.next` on every
computer, and a computer's own connection at `http.connect` on that one. An answer that never ends counts
nowhere until it does, and shows in `placed-ask-longest` meanwhile. An ask that is there to wait, such as a
lock, a lane or a watched key, waits long with nothing wrong, so set a condition on the asks you mean and not
on all.

`op-time`, `query-time`, `placed-ask-time`, `work-a-block` and `write-time` take a spread, so each of them has its
`@95`. A computer whose core is from before there were spreads tells their means alone, and `@95` is null.

For the network and its computers:

| figure | of | what it says |
|---|---|---|
| `blocks-a-minute` | the network | by the clock of one of its computers, and a gap where the network stood |
| `signed-behind` | each validator | how many blocks its signature is behind the newest |
| `work-a-block`, `behind-now` | each computer | how long its node works on a block, and how old its newest one is |
| `blobs-kept`, `blobs-to-free`, `disk-free` | each computer | what files and code take there, what nobody uses any more, what is left |
| `memory-used`, `memory-left` | each computer | what the halo there has in memory, with its node where the two run as one, and how much more that can take: up to the least of the limits set for it there, or what the computer has left. Both are null from an older core, and from a computer in an app |
| `asks-open` | each computer | requests its node is answering |
| `write-time` | each computer | how long what a program there sent, and waited for, took to come back in a block |
| `halo-behind`, `halo-started` | each computer | how old the newest block is that its halo knew as it told, and how long ago the halo started |
| `links`, `links-relayed` | each computer | other computers it is linked with, members or not, and those only over a relay |
| `links-lost`, `links-broken` | each computer | links that ended, closed in order or not, and those of them neither side let go |
| `bytes-received`, `bytes-sent`, `round-trip` | each computer | what went over those links, and how far the member is it goes through |
| `blocks-followed-anew` | each computer | how many times its halo began to follow the blocks: once as it starts, then each time they broke off |
| `silent-for` | each computer | how long it told nothing of all this, while the network ran |
| `stood-still` | the network | how long no block came once a round was due |
| `unread-for` | each figure made of an answer | how long it was not read, while the network ran |

A thing of a program is written with a space: `acme/orders place_order` is the op `place_order` of
`acme/orders`. A computer is its key in hex: its node's, or its halo's where it runs no node. What is told of each
computer apart ends with that key: `acme/orders http.open <key>`.

The `subscriptions` program says figures of its own that hold for any program that announces how what was
asked of it goes: how many things were asked of it, done, could not be done and were taken back.

A new network has all of these from its first five minutes. What the computers count comes from each of the
network's own computers that metrics is placed on: its members, which every node of a new network is, and any
other that the network sends metrics' work to. On a network that added metrics later, Computers runs it on a computer
of yours: Software leads there, and so does the computer's own page. Somebody's laptop, with metrics on it or
not, tells nothing: its silence would tell everybody when it is off, and its owner could have it say anything. What
a program does there is in that program's own figures alone, where it says them of each thing it finished, as
`harness` does of each model's answer. A computer that runs only a halo tells what that did, and what every node
counts alike where no other computer tells it.

**A computer that works for everyone and is no member** tells nothing until somebody says so: one that builds,
answers the agents or sends the phone notices, and that nobody would hear of when it dies. Its owner puts metrics
there with halo's `place_within` (`submit` and `counts`), and then the network sends metrics' work to it: valset's
`Propose` with halo's `send_work` for this program and that computer, or that op alone from an account that
halo's `placers_of` names for metrics. From the next round on `silent-for`, `memory-left`, `disk-free` and the
rest have it among their computers. The same op with `sends` false takes it out again.

An older node or halo does not count all of it yet. What it does not count is not there, and nothing says 0
in its place.

A network has one dashboard from its first round on, called "Speed" in the reader's language: how many blocks a
minute came, which programs held them longest, and what 95 of 100 ops, queries, writes and pieces of work stayed
under. Charts are put on it and taken off as on any other, and once it is ended it does not come again.

## What it announces

| address | kind | when |
|---|---|---|
| `<figure>`, such as `ops` or `17` | `read` | it was read, whether or not anything is there or changed |

The announcement goes out in a run of its own and holds no value: `standings` answers those. It is made only
where somebody listens at that address. What several computers count is announced as each of them tells.

## Links

- `duck://example-0a1b2c3d/@ducktape-industries/metrics` opens the first dashboard, beside the list of all
  figures. Send it when somebody asks how the network is doing.
- `duck://example-0a1b2c3d/@ducktape-industries/metrics/dashboard/2` opens one dashboard.
- `duck://example-0a1b2c3d/@ducktape-industries/metrics/17` opens one figure: every shop, and how
  each went. Send it beside a number you name, so that whoever reads it sees where it comes from.
- `duck://example-0a1b2c3d/@ducktape-industries/metrics/17/Quay` opens one thing of it. A thing that
  holds a `/` or a space is written encoded: `.../metrics/ops/acme%2Forders%20place_order`.
- `duck://example-0a1b2c3d/@ducktape-industries/metrics/op-time%4095` opens what 95 of 100 stayed under.
- `duck://example-0a1b2c3d/@ducktape-industries/metrics/program/acme/orders` opens all there is of one
  program. Send it when somebody asks how a program does.
- `duck://example-0a1b2c3d/@ducktape-industries/metrics/moved` opens what moved most yesterday.

# Inside metrics

## Who counts what

A figure is counted where it is known, and metrics only keeps it.

- **The computers** tell theirs with `Tally`, from metrics' own code placed there (`src/halo.rs`). It asks its
  node for `/v1/health` with the lists it needs (`health.counted`) and its halo for what that did
  (`halo.counted`), and takes a refusal of either for the answer of an older build, which it then asks for
  what every build answers. It needs only `Submit`, and can do without `Counts`, by which the halo tells it
  what every program there did: where the computer's owner did not place it with that, it is told its own runs and
  asks alone. `Tally` asks the validators' role whether the computer is a
  member and the halo role whether its slot takes the work that names none (`Terms::reserved`), since what a computer
  says of itself its owner can change: who tells is for the vote to say. Totals and spreads come in one op, so that a
  mean and its percentiles are always of the same round. `Tell` is the same without spreads, which a computer that
  still runs older code sends.
- **Which computer tells** (`Computer` in `src/told.rs`) is asked of the halo role. A computer that keeps the
  chain has two keys: its node is the member, and placed code runs and signs under the key of the halo beside it.
  Both sides ask `Beside` for the node of the key that signs, and name the computer by that; a key with no node
  beside it names a halo alone.
- **Which node answered** is said in its health (`node`), since a halo asks whichever node it is linked with. What
  that node counted of itself is told only where it is the node of the computer that tells (`src/halo/health.rs`);
  what every node counts alike is told whichever answered. Of a node from before health named it nothing of its own
  is told: the queries it answered, its blobs, its open requests, how long it works on a block.
- **A program's answer** is read by the schema its running code carries (`src/asked.rs`, `src/place.rs`), as
  `network_query` reads it. So metrics names no other program anywhere in its code, and a figure goes on for
  as long as its place is there, whatever else the program changed. The programs role keeps that schema
  (`ctx.schema_of`), so no code is read for it, but it is up to a hundred kilobytes to take in, most of it about
  other questions. It changes with the code alone, so a figure is settled against it once: `settled/` keeps the question as it is sent and only
  what reads the one answer the figure's places are in, beside the code both are true for. A figure read while
  another code runs is settled anew, and one that is told to read something else forgets what it was settled
  as. The whole schema is read again only to say which other answer came instead.
- **A program's own figures** come through the `figures` trait (`crates/traits/figures`), because what an answer
  means is known where it is made. `src/looked.rs` asks each program that `landed` of the programs role names
  since it looked last, one in each run, and every program the first time and after metrics itself changed: a
  figure an earlier metrics could not read was left out, and its program need not change again to be asked.
- **Another program's screen** asks how such a figure went by the `metrics` trait (`crates/traits/metrics`,
  `src/by_trait.rs`), by the program that tells it and that program's own word for it. How a figure is called here
  stays out of it, so whichever program keeps the figures of a network answers.
- **What went silent** (`src/unread.rs`) metrics says itself, first in each round and before anything else is
  read in it: a source that told in every round stands at one round, and one that missed it at a round more than
  before. A round begins with the first block after it is due, so how late it is says how long the network stood.
  Where whole rounds were skipped, `Shelf::Alike` of the network counts anew: the blocks since the last round over
  a time in which none could come would read as slow ones.

Everything a computer tells is a total since it began to count, which it says beside it (`began`). `Whose` in
the contract says how the totals of several come together: `Its` is each computer's own; `Everyones` are parts
of a whole, such as the queries each node answered, and are added up; `AnyOnes` are the same on every node,
since every node runs the same blocks, so one tells them (`leads`) and another takes over once that one missed
a round. `OnIt` are parts of a program again, but each computer's stays its own, since what they tell is where
the time goes: one that waits is not halved by another that does not. A computer leads by telling them: one
that held them back because another led as it looked does not, since its silence would read as a count that
began anew.

A placement tells only what is new, because an op's body stays in its block for good. A program of which
nothing is new is named with no counts, which says that all of it stands as it did, and of a spread only the
buckets that hold more than when they were told last are named.

## The round

The scheduler begins a round every five minutes (`Work::Round`), which puts its number in `round`, and every
placement follows that key, so all computers tell of the same five minutes with no clock of their own. A round
that was refused books the next all the same. Where none is booked yet, a placement begins one as it starts, and
so does `define`.

Everything metrics does itself is a piece of `Work` that books the next one a block later: `Unread`, then a
`Read` for each figure that this round has not asked for; `Changes`, then a `Look` for each program that
changed; and once a day `Compare` for each shelf. So metrics asks one question in a block however many figures
there are, and never holds one up as what it is there to show would. The scheduler tells of a piece that was
refused (`WorkRefused`), and the work goes on past it: a figure whose reading broke off rests with the reason,
since asked again it would break off again. Work needs nobody's leave, because a piece sent by a stranger does
only what was due.

## How it is kept

A shelf holds what one teller says at once: a figure made of an answer, a computer, or for a program what its
computers count together or alike, or what it does on one of them. Each reading of a shelf is one row with all
there has been until then at each of its places (`at/`), so what came between any two times is one row less
the other, at the cost of two rows however long the time is, and a mean over a day is the sum of that day over
its number and not a mean of means.

What came since a teller said something last is told by two things, who it is and when its count `began`. The
same count goes on, and what came is the difference. A count begun anew after that, as by a restart, came whole
since then. Of a computer itself that is all there was. Of what every node counts alike (`Shelf::Alike`) it is only
a part where the count began within the round it is told in, since the blocks went on before that: what grows adds
nothing and has a gap there, as the part would look like a network that stood nearly still just as it was updated,
while a mean of the part is as true as any and stands. What several computers add up lacks what the one that began
anew did before. Another teller, or the first one, has nothing to go on from: its first reading adds nothing, and the
time before it is a gap. So it is with a count that began before what was told last, which is another node's: the
halo asks that one now, and its total holds what was told already. For a figure made of an answer nobody says when a
count began, so one whose total fell goes on as if another teller had taken over, and says so in `trouble`.

How a mean spreads stands in rows of its own (`spread/`), since most places have none and one of a program's ops
takes as much room as a hundred totals. They hold all there has been in each bucket, as `at/` holds each total, so
the percentile of any span comes of one row less the other too, and never of percentiles of its parts. What a teller
said of a spread stands and falls with the total it said beside it: another count or another teller begins both anew,
and a place where that total is still none has its first spread known whole. A place that told a total before it told
a spread begins at its first one, since nobody knows how many came since. The buckets are those of `abi::spread`,
eight for each doubling.

Each row begins with how many rounds were read until then, by which a span that was read in part is told from
one that was read whole.

Rows thin out as they age, and none is ever folded: each reading stays for two days, one an hour for ninety,
one a day for good. A spread is kept by the hour for nine days, which is enough to lay an hour beside the same one
a week before, and then once a day. A figure that ends leaves its shelf at once, and `Sweep` takes the rows out some at a time.

A thing of a figure made of an answer is there until an answer is read that names it no more. Its place stays
for when it comes back, and on a shelf of 500 a new thing takes the place of the one gone longest. A thing the
computers count is gone once nothing came of it for eight days, such as an op a program no longer has.

Once a day is over it is laid beside the day before and the same day a week before (`src/moved.rs`), over all
shelves first to add up how much there was of each figure and then again to keep what moved, for eight days.
Where the first pass found no thing with either of the two, the day is kept as one that stood alone, since an
empty answer of `moved` looks the same as that of a day on which nothing moved (`compared`).

## Dashboards

A dashboard is one row: its title, whose it is and its charts in order (`src/dashboards.rs`). Each change of it is a
row of its own beside it with what stood there until then, written by the op that makes the change. They are never
dropped while the dashboard stands, and once it ended they are swept 500 a block. The one that comes with metrics
is made in the first round and never again. Its title is no title but a sentence of the pack, so it is worded in
each language until somebody gives it another, and once more when that one is taken back.

What a chart of `most` shows is chosen as it is asked for: the things that had most over the time asked. A chart is
refused as it is put on where it could show nothing: there is no such figure, or nothing was ever read of a thing it
names. One whose figure ends later stays, since whoever put it there should see that it is gone. A program that is
renamed takes its charts along, but what was changed before keeps the names of its day, so a chart of one of its
things that was taken off before is put on again under the new name and not by what the change says.

## Rows

| Table | Key → value |
|---|---|
| `round` | the round begun last, which the placements follow |
| `leads` | the computer that tells what every node counts alike, and when it last did |
| `last-number` | the number an account's figure got last |
| `made/` | figure → `Made`: the program, the definition, whose it is, and why it is not read |
| `of/` | (program, figure): the figures made of a program's answers |
| `settled/` | figure → `Settled`: its question and what reads the answer, by the code that ran when it was read |
| `asked/`, `last-asked` | figure → the round it was asked for in last; one that rests has none |
| `read/` | figure → when it was read well last; one its program's code says no more has none |
| `looked`, `to-look-at/` | the height up to which changed programs are known, and those still to be asked |
| `last-shelf`, `shelf/` | (sort, name) → shelf |
| `places/` | shelf → its places in order: figure, thing, how their totals are kept and since when |
| `on/` | (figure, shelf): the shelves a figure stands on |
| `at/` | (shelf, round) → all there was at each place until then, packed |
| `said/` | (shelf, teller) → what it said last, since when it counts, and what its answer left out |
| `spread/` | (shelf, round) → all there was in each bucket of each place until then, packed |
| `said-spread/` | (shelf, teller) → the buckets it said last |
| `last-dashboard`, `dashboard/` | the number given last; number → its title, whose it is, and its charts in order |
| `dashboard-change/` | (dashboard, change) → by whom, when and what, with what stood there until then |
| `comparing`, `compared`, `alone`, `moved/` | how far the day being laid beside others is, the last that was, the last that had no other, and (day, largest first) → what moved |

Nothing here is owned in the ownership program: who may change a figure is said in `src/figures.rs`. When a
program is renamed, its figures, shelves and charts go on under its new id, and what its own code says is called by
that id from then on.
