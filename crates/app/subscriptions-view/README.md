# subscriptions-view

Now, the screen: the last thing each person and agent on the network did, where, and how long ago. It rides
subscriptions, whose fact it shows, and is opened by Now's head above Desk (`crates/app/sidebar/README.md`), from
Resources, or by its link, `@ducktape-industries/subscriptions/now`.

It is one line an account and no log: subscriptions keeps only the newest activity each account caused
(`Newest`), so an account's next act takes the place of its last. The words are `newest-view`'s, the same the
Desk says. The reader's own line is here, though the Desk leaves it out: it is what everyone else sees of them.

- **Order and motion.** Newest first. When someone acts, their row moves to the top and the rest slide down; an
  account not seen before comes in. A first drawing and a scroll move nothing.
- **How long ago** is counted from the time of the activity's block, which subscriptions keeps with it, to the
  chain's newest block (`chain.heads`). A head draws the screen again only when a line would read otherwise, and
  no timer runs. An activity kept before subscriptions recorded its time says no time.
- **Where** is a room's name, or what the program's own view is called in its manifest.
- **Pages.** A page is read as the list's end comes into view, and each page held stays current (`view::Paged`).
  A page the reader may see nothing of is passed over, so the end of the list is never an empty page. While a page
  moves, an account may stand on two; the screen draws the newer.
- **Width.** A row in a pane from `width::COMPACT_BELOW` up, two lines in a narrower one and under a finger.
- Nobody did anything yet: the duck by its fire. A refused read says why, with Try again: in the rows' place
  where nothing was read, and under them where the next page was refused.
