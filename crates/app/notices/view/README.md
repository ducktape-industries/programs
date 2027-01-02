# notices-view

The list of the notices a device holds for its person on a network, the newest first: what opens under
the bell on a computer and what a phone's Notifications tab shows.

The device holds the notices, for it raises their banners and counts them, the words of a sealed room
are read on it alone, and the list stands with no node in reach. It says each to this view as it comes,
is read or goes (`notify.held`, `src/held.rs`). What is listed, in what order and in which words is
decided here (`src/folds.rs`, `src/ui.rs`, `src/row.rs`), so a network changes it by shipping this
program and no app. A press goes back to the device: `notify.open`, `notify.read`, `notify.clear`.

The notices of one thing on one day stand in one line, that of the newest still unread, or of the newest
once all are read: a press opens what its reader has not seen, and the next unread one takes its place.
The line shows the others beneath the newest as its reader asks; what asks for its reader has a line of
its own.

The app seats the program that the view in the network's `sidebar` role names with `View::NOTICES`, where
the network lists it (`ducktape-industries/notices` here). It carries a copy of this one for a
network that names none, so the list is never missing; after a change here that a phone or a computer
on such a network should have too, the app's copy is built again (app's `assets/notices/README.md`).

With every notice let go, the duck comes up in their place, nods once and is still (`src/emptied.rs`).
Like the duck in the guides, it is printed in black and white. The page shows through around the
portrait in both themes. `assets/look.webp` lies over `assets/blink.webp` and vanishes for the blink,
so only the eye differs between the two. `Nod` (`src/nod.rs`) sets how far the head goes down and
the way back up.

To list notices another way, start from this crate and name yours in your sidebar's view: a view
whose manifest asks for `Capability::Notify` and `Capability::Host` and follows `WatchNotifyHeld`. Where
the app did not seat it as the list, in a pane, an embed or an app from before `notify.held`, it hears
nothing and says where the notifications are on the device it is read on.

Two layouts, told by how the app frames it: under the bell it stands as tall as what it holds, up to
the room there is (`FrameLayout::Fit`), and in a phone's tab it fills its place (`FrameLayout::Fill`). While
nothing draws it, it follows nothing, for a console keeps it seated behind its closed bell; drawn again, it
hears everything anew (`Notices::shown`). Open in a window behind another it is drawn, and read, so there
it goes on. An age is told by the chain's time, as in every view, since the network dates its notices
(`HeldNotice::at`); until a head is heard, by the device's clock (`HeldNotices::now`), which is read again
as the person comes back to the list (`Notices::person_is_there`). One that no network dated, the app's own
among them, has the device's time, and its age is off by as much as that clock is.
