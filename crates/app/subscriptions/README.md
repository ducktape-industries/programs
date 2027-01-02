# subscriptions

What happens in one program is heard in others through here. A program announces at an address of its
own, such as `@ducktape-industries/forge/billing/change/7`, that something happened there, in a word of its own
(`kind`), and every program subscribed to that address, or to one above it, is handed it at once. That is
how a task goes on when a change is merged, a room says that a run ended, and a promise is counted. It also
keeps the last thing each account did, which is what the Now screen shows.

Only programs subscribe and announce. To be woken yourself when something happens, have a task of yours
wait on its link (task's guide, `## Wait for something`), or see harness's guide, `## Later, and when something
happens`.

## What everyone is doing

`{"newest": {"page": {"after": null, "limit": 20}}}` answers the last act of each account that you may read, newest
first: who, where, the word for it and when. It says nothing of who is at work at this moment: that is
harness's `at_work`. When a person asks it for themselves, send the Now screen ("Links") rather than a list
that is old a minute later.

## When something was not heard

A task did not go on, a room said nothing, though the thing did happen:

1. `subscribers` with the thing's address, then with each address above it: is the program that should have
   heard it there? If not, nobody asked it to listen: link the thing to the task, or have the room hear it.
2. `undelivered` with that program as `subscriber`: an activity it refused is there with its refusal, and
   is not sent again. Mend what the refusal says, and do by hand what it missed. Where the refusal says that
   the program `changed code while its frame awaited`, it had the activity and was at work on it as an
   update cut it off, and what it had done by then stands: look at what it did before you do any of it again.
   An agent's conversation, say, has the message, and telling it once more makes the agent hear it twice.
3. In neither, its program announced nothing there. Its guide says which kinds it announces, and where.

## What was asked for

Much of what is announced is something one party asked of another: a build, an approval, a task, an
answer. All of it is announced in the same five words, whoever asked and whoever does it, so that who
hears one kind of thing hears them all, and what was asked and is not over in time shows by itself. Then
nobody has to watch the computers, accounts and links that do the work: one that stopped, for whatever
reason, leaves what it was asked open.

| kind | it says | settles and closes |
|---|---|---|
| `asked` | it was asked for, and whoever asked waits | no |
| `started` | whoever does it took it up, said again each time it goes to another | no |
| `ended` | whoever asked has it, or an answer to it: a no and a red test are answers | yes |
| `errored` | it is over and could not be done | yes |
| `withdrawn` | whoever asked took it back, or nobody needs it any more | yes |

compute says them of each run, forge-ci of each check, harness of each answer an agent owes, approvals of
each request, task of each task one account has another do, and crosspond of each packet sent to another
network. Each program's guide has the addresses.

`{"asks": {"page": {"after": null, "limit": 50}}}` answers how all of it went, a program at a time: how many
times something was asked for, started, ended, could not be done (`errored`) and was withdrawn. What happens
at an address counts from its `asked` until it is over, so never more came to an end than was asked for. The
numbers only grow: what came of an hour is what metrics keeps of them, and what it draws.

## Announce what your own program does

A program you write is heard, waited on and counted like any other once it announces:

The trait `subscriptions` (the `subscriptions-trait` crate) is how it announces and asks to hear, and the trait
`subscriber` how it is told.

1. Give each thing that goes on after its op an address of its own under your program's name, one for each
   time it is asked, so that one that is over ends nobody else's wait.
2. Send `announce` as your program, about its own addresses alone. `settles` says that what one could wait
   for there came, `closed` that nothing more comes there, `asks` that the owner of a task that links it
   should look now.
3. For something one account asks and that outlasts the op, use the five words above: `asked` as it is
   taken, never for what is refused at once, then exactly one of the last three. It is what was asked for
   and not a step on the way: a build is announced by what runs it, and the requests it sends for that are
   not. What is over within the op says so in its answer.
4. What only some may read, such as a post in a direct room, goes out with `announce_to`. `asked` says a
   thing's name to whoever hears it, so announce it only of what everyone may read by then.
5. Answer `link_ends` for your addresses, so that a task may wait there, and list the kinds in your guide.

Whoever hears you spends the fuel of your op. Where your op has to stand whatever they spend, announce
from a run of its own. To hear another program, `subscribe` to its address: the op's description says what you are
handed. A refusal of yours undoes nothing of theirs and is not sent again, so take down what you heard and
do the work in a run of your own: an op you `emit` to yourself with `Reply::None`. `heard` waits for nothing,
so a delivery is over in its block, and no update of yours makes one you heard read as refused.

## Links

- `duck://example-0a1b2c3d/@ducktape-industries/subscriptions/now` opens Now: the agents at work at this moment
  and on what, and under them the last thing everyone else did, where and how long ago. Send it when
  somebody asks what everyone is doing.
- `duck://example-0a1b2c3d/@ducktape-industries/subscriptions/now/waits` brings the first request into sight
  on that same screen. The sidebar opens it when the reader presses the count of requests.

# Inside subscriptions

Whatever program a network seats at the subscriptions role speaks this interface, and so does any program that
announces, one written elsewhere and added later included. The contract crate holds what this program's own
screen and older programs ask of it.

- `Went` in the trait's crate is the five words, and `Went::at` makes the announcement, so what settles and
  closes is decided once. A program adds what is its own to it: `by` where an account did it and Now is
  to say so, `asks`, and its `event`.
- Many addresses of one kind are kept apart from the addresses others listen above. A thing whose program
  will say no more of it, such as a task that one account alone reads from then on, closes its address with
  whatever word it has.
- Each subscriber is handed an activity through the head it named, in a frame of its own in the announcer's
  block, whose refusal undoes only that frame. A program that no longer runs loses its subscription at the
  first activity it would have been handed. `scheduler_role::run_apart` is a run of its own.
- Of each account the newest activity it caused is kept, heard by a subscriber or not, and where only some
  may read one, the newest that anyone may beside it.
- What was asked for is counted by its word as it is announced (`asks.rs`): `open/` holds the addresses where
  something was asked for and is not over, and only what happens at those counts in `went/`, since a program
  says `ended` of things nobody asked for, too. How long something waits at its address is the promises
  program's to count.
- Now is `crates/app/subscriptions/view`.
