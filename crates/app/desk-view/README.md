# desk-view

Desk: the asks waiting on you, as their own view (a tab on the desktop and the phone).

It reads chat's `Asks` for the reader: every thread holding an ask put to them that they have not
answered, with its open asks and its newest replies. Each thread is a stack, blocked stacks first,
then the oldest, and stacks waiting on their asker (the reader asked back) last. A stack opens as
cards, one ask each: pick an option, answer in your own words, ask back, or put the stack off with
Later. Once every card of a stack is answered, the answers post as one reply in the ask's thread;
Ask back posts there too, mentioning each asker of the thread so their asks stay open. What was
picked, worded or asked back stays until chat takes the post; a refused post keeps it, and the
card says why. A sealed room takes only sealed posts, which Desk does not make: its card sends the
reader to the thread (chat's `Sealing`).

It re-reads `Asks` when a chat block touches it, room names from chat's `Channels`, names from
chat's roster and faces from identity. It changes no program: posting is chat's `PostMessage`.

The push for each ask and the app badge are chat's notifier's (chat-view `notifier`), not this
view's: a view that rides no program has no notifier.

Empty, it says "Nothing waiting".
