# feeds

feeds follows what happens at services outside this network: a repository's issues, a group's events, any calendar, RSS feed or public list. Someone gives an address, one of the network's own computers reads it as anyone could without signing in, a person says once that each part of the real things it lists is right, and from then on it is read every so many minutes. What moved is announced at the thing's own address, so a room hears of it (chat's `Hear`) and a task waits on it (its links).

Every service is read into one shape, a thing (`crates/halo-extension-feeds/contract/src/thing.rs`): id, title, words, who, at, created, changed, state, over, link. How a service is read into it is a recipe (`crates/halo-extension-feeds/contract/src/recipe.rs`), which is data, so a service nobody has read before needs no code here.

feeds only reads. It holds no key and signs in nowhere, and its computer sends `GET` alone. A service that takes a key is brought by whoever holds one, to a feed they opened with `Open`.

## Where each fact is

- What is followed, how it stands and what came of it: this program's rows.
- How a service is read: the feed's own copy of a recipe, as it was confirmed. `Teach` adds recipes under a name, and `known.rs` beside it has those every network has.
- Which computers read, and for whom: halo's placements of this program and their terms. `Terms.callers` on a slot narrows it, and feeds asks it at every look for who gave the address and for who taught its recipe.
- Who hears of what moved: subscriptions. feeds announces and holds no list of rooms or tasks.

## Rows

- `last`: the number of the feed opened last. `feeds/` id → `Feed { id, name, by, source, state, things, steps }`. `source` is `Read(Address)` or `Brought`.
- `samples/` id → the real things a feed waits to be confirmed on.
- `looked`, the number of the look handed out last; `looks/` id → the look a feed waits for; `handed/` (node, id) → what a node has in hand, among it a look another was handed since, until that node answers; `holds/` node → how many that is.
- `things/` (id, n) → `Held`, the newest of each thing with how it was before its last move; `numbers/` (id, the service's own id) → n; `moved/` (id, step) → n, each thing at its newest step alone; `ahead/` (id, ms, n), what is still to take place.
- `told/` id → the step up to which its moves are announced; `news/` id, where how it stands is still to be announced.
- `leaving/` id → a feed followed no more, until all that came of it is taken away.
- `recipes/` name → `Taught`; `at-host/` (host, name), so an address asks the recipes of its own host alone.

## Ops

A feed is the network's, as a task is: whoever has an account here acts on any of them, so one an agent followed for a person is that person's to put right.

- `Try { address, recipe }`, any account: opens a feed and hands its address to a computer. Returns its number at once and ends when it was read (awaits `Later`): done with its sample to confirm, or failed with why.
- `Confirm { feed, name, parts, every }`, any account: refused unless the feed's sample waits. The parts become the feed's own recipe, and all it lists already comes in without being told.
- `Change { feed, name, every }`, any account.
- `Again { feed, address, recipe }`, any account: has it read anew, by another address or recipe or, with neither, to look at the parts again. It is not followed until someone confirms the new sample. Ends as `Try` does.
- `Look { feed }`, any account: reads it now, and is how one that stopped starts again. Where a computer has it in hand, another reads it too, if there is one, and the first to answer the newest look counts.
- `Unfollow { feed }`, any account.
- `Teach { recipe }`, any account; the same name again, only the account that taught it. A name every network has is refused.
- `Forget { name }`, the account that taught it. Feeds confirmed with it keep their own copy.
- `Open { name }`, any account, a program's among them: a feed no computer reads.
- `Bring { feed, things }`, the account that opened it. What it brings first is told to nobody.
- `Read { feed, look, got }`, the node that has that look in hand, by its own key. An answer to a look that was taken back or handed on only frees the node.
- `Due { feed }`, `Tell { feed }`, `Sweep { feed }`, any account, or a node an account claimed, and the program's own booked runs: each does nothing before its time or with nothing left to do.
- `Lost { node, limit }`, any account, or a node an account claimed, and halo's own run as a node stops running feeds: hands on what that node had, and nothing while it holds a placement.
- `Hear`, any account, or a node an account claimed: names `Lost` to halo. The placed code sends it as it loads.

## A look

1. `Due` runs at the feed's time, books the next one and hands the address to the computer with the fewest in hand of those whose terms take who gave the address and who taught its recipe. One that has not answered by the next time stays counted to its computer, so a computer that is switched off is not taken for the freest, and another gets the feed.
2. The placed code (`crates/halo-extension-feeds/halo`) reads its own hand from the chain, opens the address by HTTP `GET` and follows where the server sends it on, five times at most. It reads by the recipe, or for an address no recipe takes by what the answer is: a calendar, RSS, Atom or a CSV with a heading row, or the feed a page names.
3. The first look after `Confirm` brings the first page. Every later one asks the service for what changed where the recipe can (`since`, the `ETag`), asks `Known` what the feed holds, and lands only what is otherwise, turning pages as long as they bring something. Pages that hold only what the recipe leaves out are turned at every look, the sample's too.
4. `Read` lands it, from the end of the list to its start: what a service lists first, and a calendar's soonest event, stands first in the feed and is told last. A look that is not whole brings nothing.

A computer makes all the looks one block hands it in one run, and where that run breaks off none of them may stop for it. If one alone was left, it is the one the run broke off at, and says so (`BrokeOff`). Of several nobody can say which it was, so each is given back (`GivenBack`) and handed out again in a block of its own, to a run that makes no other.

`landing.rs` says which of it is news. A thing the feed never had is new, unless its service made it more than a day before the last whole look (`created`), as happens where a service lists by what was touched last. A thing it has moved when its title, date, state or being over changed; other words, another author or link are kept without telling. A repeating event is one thing at its next date and moves on by itself; one that repeats by a rule or by dates the reader does not read stands at its first, and is never taken as gone by. An event still ahead that its calendar lists no more, though it lists later ones, is over with the state `removed`.

What a person confirmed once is watched at each look: a part that every thing had and none has any more was taken away or renamed, so the feed stops there and takes nothing in.

## How a feed stands

`Reading`, then `Asked` (its sample waits for someone) or `Unread` (why it could not be read); after `Confirm`, `Following`. One look that is not whole shows there and is told to nobody. From the second in a row it is `Failing` where that may pass by itself (no answer, asked to wait, no computer, one that broke off), and is read on at its times; or `Stopped` where a person has to act (gone, asks to sign in, a part gone, unreadable), and is read no more. `Why::may_pass` decides which. Failing, stopped and reading again are each announced once.

## What is announced

By subscriptions `Announce`, each from a run apart and eight moves at a time, so what subscribers spend never undoes a read. At `<feed>/<n>`: `came`, `changed`, `ended` (settles and closes), `reopened`. At `<feed>`: `fails`, `stopped`, `reads_again`, `left`. The text is the move in words. A thing's title is its link's label and is not repeated there, but a title that changed, an author and a state stand in it as people outside wrote them, so whoever tells it on puts it where no mention in it is read, as chat and task do. After `Unfollow` the things are taken away twenty at a time, and one's end is told only where somebody hears exactly that thing, since a room that hears the feed would else be told of each.

`Feeds`, `Feed`, `Sample`, `Things`, `Moved`, `Ahead`, `Thing`, `Known`, `Recipes`, `Fits` and `Common` answer anyone, as do the link queries (`LinkPreviews`, `LinkStandings`, `LinkEnds`). Each row an answer holds stands in an `Open`, so a field at its end or a new kind of recipe or reason costs a reader built earlier that row alone. Everything here is read by everyone on the network, the address with whatever was written into it.

## Its view

`crates/app/feeds-view` lists the feeds, the one joined last first and each with how it stands, beside the one that is open; where there is room for one it shows the list, then the feed. Join takes an address and shows, once it was read, three real things with each part named, and a part that is wrong is picked from the sample's other fields. Follow sends `Confirm` and then chat's `Hear` for the room to tell; if chat refuses that, the feed is followed all the same and the view says so. What a feed offers comes from how it stands: read now, check the parts, change the address or, for a service nobody has taught, ask an agent, which opens a quickchat with the address in it. A link to a thing opens it with every part and how it was before.
