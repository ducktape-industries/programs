# tally

One count anyone adds to, kept in total and for each account. It is the smallest whole program:
its ops, two queries, two tables and the view that rides it (`tally-view`).

- `Add { by }` adds to the count as the account that signs, and returns the new total. An add that
  would overflow is refused `invalid_input` and changes nothing.
- `Total` answers the count; `Added { account }` answers what one account has added.

A query answers any reader. Nothing takes an add back.
