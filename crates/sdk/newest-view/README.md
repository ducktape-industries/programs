# newest-view

What each account did last, in words: the one reading and wording of the subscriptions role's `Newest`, for
every view that shows it. The sidebar's Now shows three of them above Desk, and Now's own screen
(`crates/app/subscriptions-view`) shows them all, so the same act never reads two ways.

- `page`: one page of `Newest` after a cursor, of as many rows as the view says or a whole page, as subscriptions
  keeps it, newest first, each with its time. A view that shows a few asks for a few: each activity moves the page. An
  activity subscriptions kept before it recorded one is timed from its height by the chain's own pace
  (`BlockClock::came`), so no line stands without its time. subscriptions answers each reader the newest act they
  may read of each account, so an account whose last act was in a direct room keeps its line for everyone else.
- `worded`: those activities as `Did`s, in their order, as many asked about at once as the view says, a message's
  words from as many of its lines as the view says. An
  activity is no line where its account is a program's own (`Kind::System`: what a program did by itself),
  where its address is no link, or where the program whose thing it is does not name it to this reader. What a
  reader may not see therefore leaves no trace, and a view that counts lines counts only these.
- `Did`: who, by account (the view that shows it draws the name and the face through `view::accounts`), `what`,
  where, the link a press opens, and `at`, the time of its block.
- `What` keeps what happened and no sentence, since a view holds a `Did` longer than its reader may hold a language:
  `What::words` says it where it is drawn, in the language read then (`crates/sdk/view/README.md`, The language a
  view speaks). A verb is said in that language where `ACTS` has it, and as announced where it has not, since any
  program may announce one of its own. A program's own word for how a thing stands ("Done") is as it said it.
- The words come from the thing's own program. A posted message is its lines that say anything, run on as one
  (`view::preview::words`, which names what it links), in its room's name (`Place::Named`, from the program that keeps it), or in its room's program where
  the room is called by those very words, as a quickchat is by its first message until it is named. An account that
  answered under its own post, where nobody else has, is told by that post, its words and its link: a "Deploy details"
  that hangs under what was deployed says nothing alone. A link into a room's thread names the thread
  (`message:<root>/<seq>`), so chat opens it at once and needs not find the message first; a reply on a page, a task or a
  change is read in its whole conversation, so its link names the message alone. Anything else is what was done to it, where the announced word is a verb
  (`merged` reads "Merged programs #9 · A calmer sidebar"), or how it stands (`link_standings`: "Done: Ship the
  film") where the word is no verb or says that what was asked for is over (`Went`), since "Declined" says more than
  "Ended", and its place is that program (`Place::Program`), which each view names as it names programs.
- `beat`: the dot beside Now, which swells once as a newer activity is heard.

Whom to leave out is the view's to say: the sidebar leaves out the reader's own acts, the screen shows them.

A view that links this declares `Chain`, for the time of what was kept with none, and `Program`, `Blob` and `Store`: the words are read by each program's own interface,
which the SDK keeps on the device (`labels` and `schema::read` in `crates/sdk/view/README.md`).

Feature `testing` is a fake network whose accounts did things (`src/testing.rs`), which both views' tests run
against. The words are held by the sidebar's tests (`crates/app/sidebar-view/src/now/tests.rs`).
