# days-view

A task, a page or anything else with a screen of its own has no date. By when it is due, and which meetings
are about it, is kept by the program in the `calendar` role, whichever that is, and asked of it by the
`calendar` trait (`crates/traits/calendar`). This crate is how such a screen says it: the same lines on every
one, each opening its day in the calendar.

A view keeps one `OnDays`, says where it is through `HasDays`, and calls `read` with the thing's `duck://`
link as it opens one. The answer is read again as the calendar changes, so a day that is moved there moves on
the screen of the thing too. `ui::lines` draws what there is and nothing where there is none, and `ui::due`
only by when it is due, for a head with room for one line; `ui::begins` is the press that opens the
calendar's form with the thing in it. On a network with no calendar, all three are nothing. Each of them is a
press that opens a link, so a view that draws them declares `Link`, beside the `Program` and `Chain` it reads
with.

A clock is said as it is kept, in the event's own zone, since a view knows how far the reader's clock is from
UTC today and not on that day. Where the two differ now, the place it is said for stands beside it.

The view passes each chain head's time to `cx.time_is`, at least while `has_days()` holds. An open
deadline turns red as it passes, a meeting quiet as it ends. Until the first head neither is known to
have passed. A deadline already settled goes by the thing's own word, never the clock.
