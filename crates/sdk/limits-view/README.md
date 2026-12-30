# limits-view

How much of a limit is used, drawn: what Models says of the accounts the network holds and what Agents says of
the plan a person's own coding agent runs on. Both read their limits from another program, and both hand them to
this crate, so a limit has the same words and the same bar on either page.

A view makes a `Limit` of each one: what it is called, how much of it is used, in millionths, and when it is full
again. `Said::of` words them at one time of the network's:

- A limit is a bar with how much is used, and when it resets. Where nobody told that time it says so, unless
  nothing is used of the limit, which then has nothing to reset.
- A limit that was reset since it was read is a line of words in place of a bar, since how much of it is used by
  now nobody knows.
- `Since` says what happened after the read, and stands beside its time.

What a limit is called is its view's to say, and `lasting`, `lasting_months` and `of_a_part` word a length and the
part it holds for: "5 hours, Gemini Models".

`meters` draws it: for a pointer each limit is a line whose bar is as long as the next (`Meter::in_a_line`), and
under a finger the bars stand under their words. Two of them share a line there, unless what they are called
needs all of it (`Drawn::a_line_each`).

The words change with time alone, as a limit resets, so whoever draws them follows the network's time: Agents by
`cx.timed`, and Models by reading its accounts again at the soonest of those times.
