# subscriptions

How one program hears what happens to another's things (`Op`, `Query` and `Announced` in
`crates/app/subscriptions/contract`). A program announces at its own addresses what happened there, in
a word of its own (`kind`), and every program subscribed at the address, above it or to one the
announcement names as related is handed it. Whatever program a network seats at the role speaks this
interface, and so does any program that announces, one written elsewhere and added later included.

## What was asked for

Much of what is announced is something one party asked of another: a build, an approval, a task, an
answer. All of it is announced in the same five words, whoever asked and whoever does it, so that who
hears one kind of thing hears them all, and what was asked and is not over in time shows by itself. Then
nobody has to watch the computers, accounts and links that do the work: one that stopped, for whatever
reason, leaves what it was asked open.

| Kind | It says | Settles and closes |
|---|---|---|
| `asked` | it was asked for, and whoever asked waits | no |
| `started` | whoever does it took it up, said again each time it goes to another | no |
| `ended` | whoever asked has it, or an answer to it: a no and a red test are answers | yes |
| `errored` | it is over and could not be done | yes |
| `withdrawn` | whoever asked took it back, or nobody needs it any more | yes |

`Went` in the contract crate is these words, and `Went::at` makes the announcement, so what settles and
closes is decided once. A program adds what is its own to it: `by` where an account did it and Now is
to say so, `asks`, and its `event`.

A program announces so where all of this holds:

- An account asks for it, and it goes on after the op that asked. What is over within the op says so in
  its answer.
- It has an address of its own, one for each time it is asked, so one that is over ends no other's wait.
  Where many are made, they are kept apart from the addresses others listen above.
- It is what was asked for, not a step on the way. A build is announced by what runs it, and the
  requests it sends for that are not: whoever was asked answers for its steps, and says `errored` where
  one of them kept it from being done.

`asked` is announced as it is taken, so what is refused at once was never asked for, and only of what
everyone may read by then: whoever hears of it may write down what it is called. Exactly one of the last
three follows. A thing whose program will say no more of it, such as a task that one account alone
reads from then on, closes its address with whatever word it has.

Who says it today: `compute` for each run, `forge-ci` for each check, `harness` for each answer an
agent owes, `approvals` for each request, `task` for each task one account has another do and
`crosspond` for each packet sent to another network, each in its README under "Announced".
