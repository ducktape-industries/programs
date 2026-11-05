# desk-view

Desk: the asks waiting on you, the asks you answered and the messages you saved, as their own view
(a tab on the desktop and the phone), under three tabs: Waiting on you, Answered and Saved.

It reads chat's `Asks` for the reader: every thread holding an ask put to them that they have not
answered, with its open asks and its newest replies. Each thread is a stack, blocked stacks first,
then the oldest, and stacks waiting on their asker (the reader asked back) last. A stack opens as
cards, one ask each: pick an option, answer in your own words, ask back, or put the stack off with
Later. Once every card of a stack is answered, the answers post as one reply in the ask's thread;
Ask back posts there too, mentioning each asker of the thread so their asks stay open. What was
picked, worded or asked back stays until chat takes the post; a refused post keeps it, and the
card says why. A sealed room takes only sealed posts, which Desk does not make: its card sends the
reader to the thread (chat's `Sealing`).

Every message's words read through chat's `document` (`one_line`), a mention as its roster name,
as chat and forge show it. It re-reads `Asks` and `Saved` when a chat block touches them, room names from chat's `Channels`, names from
chat's roster and faces from identity. It changes no program: posting is chat's `PostMessage`, saving chat's `SaveMessage`.

The push for each ask and the app badge are chat's notifier's (chat-view `notifier`), not this
view's: a view that rides no program has no notifier.

Saved lists the messages the reader saved in chat (chat's `Saved`), newest saved first: each row
shows its author, its room, when it was saved and its text, and opens the message in its room. Its
bookmark, or Remove from saved in the menu a right press opens beside Open in the room and Copy
link, takes it out (`SaveMessage`); Undo stands in its place until the tab is left. A deleted
message keeps its row. Saved has no badge and no push.

Answered lists the asks the reader answered (chat's `Answered`), the newest answer first, read a
screenful a page: each row shows who asked, the room, when it was answered, each question and the
reader's answer, and opens the answer in its thread. Show more reads the next page while the
listing goes on, and a chat block that touches it reads again the pages read so far.

Empty, Waiting on you says "Nothing waiting", Answered "Nothing answered" and Saved "Nothing saved".
