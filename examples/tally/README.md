# tally

What people here keep count of: cups of coffee, books read, days without an accident. Each thing has a
name, a note and a count, and stands in a list that everybody here reads and changes (`tally-view`).

- `Add { name, note }` adds a thing, its count at 0, and returns its id. A name has at most 80
  characters and a note 500; an empty or a longer one is refused `invalid_input`.
- `Count { id, by }` adds to its count and returns the new one. Nothing takes a count back.
- `Change { id, name, note }` changes what it is called and its note, and `Remove { id }` takes it away
  with its count, for good. Either is refused `not_found` for a thing that is not there.
- `Things { page }` lists them, the first added first, and `Thing { id }` answers one.

Any account here does all of it. What is written can be read by everyone on the network.
