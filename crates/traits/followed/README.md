# followed

The `followed` trait: a program says which of its rows an answer was read from, so that whoever keeps the answer hears
when it may be another. Code on a computer is woken by the rows of a program (a halo's `follow`), and with this trait it
needs to know none of them: another program may fill the role and keep what it knows in rows of its own.

## Implement it

Link this crate, say `const ASKS: Traits = program::asks!();`, and name `followed_trait` in `Program::IMPLEMENTS`. That is
all: the SDK writes down each key and each range that a question reads while the program answers it
(`program::followed`), so the rows are right for any answer, and stay so when the program is changed.

What an answer is read from in another program comes with it, since that one is asked by `followed` too. Where that
program doesn't implement it, or the answer rests on something that no row says (which node answers, a blob that isn't
there, a whole program's rows), `from` says so in words and the question can't be followed. A program that fills a role
which answers pass through can't leave it out for that reason (`docs/roles.md`, "Rows read as they are stored").

An answer that changes by the clock alone moves no row. Have it say until when it holds. One that turns at a height
known ahead, as a booked change of code does, is written by its program in that very block, so that a row moves with it.

## Follow a question

Code on a computer asks in place of a plain query, each time it runs for this:

```rust
const TERMS: u32 = 1;

let starts = matches!(event, Event::Placed { .. });
if starts || followed_trait::is_of(&event, TERMS) {
    let slots = followed_trait::follow::<halo_role::Contract>(&ctx, TERMS, &query).await?;
}
```

`follow` asks whichever program fills the role now, and `follow_of` the one an address names. Either follows the rows of
that answer, who fills which role, and which code runs. `follow_each` asks one role several questions under one number,
which costs hardly more than one of them, where each says a part of the same thing, as of each computer in a list. The
number is the question's own: asked again under it, with
the same words or others, the rows of the new answer take the place of the old one's. A few of the old may still wake
the code where they were many more, which only has it ask once too often. The number tells apart the questions of one
piece of code and nothing else, and never meets the numbers of what that code follows by itself.

A computer has 200 follows for all that is placed on it, and an answer takes one for every hundred rows its program
read one by one; a scan of a table counts as one, however long. So a question about many things asks for a page of them.

The event says that the answer may be another, not that it is, and what moved isn't in it. So compare, or do again only
what does no harm twice. A change that comes between the answer and the follow is heard as well, because a follow begins
with the rows as they stand.

`follow` fails where the answer can't be followed, and where the program refuses the question it hands that refusal on
and follows it still: a computer that is nobody's today may be somebody's tomorrow.
