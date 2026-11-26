# sidebar

The app's global sidebar. The `sidebar` program keeps nothing on chain: it takes no op and answers
no query. It exists so its view rides its code and the network's `sidebar` role can name it
(`crates/sdk/founding/founding.toml`). The view is `crates/app/sidebar-view`.

## What the view does

The app seats the view of the program in the `sidebar` role in its sidebar slot. The view declares
`Capability::Slot`, and only a view seated there is answered on `slot.*`:

- `slot.windows`: every window and its panes, each pane as its program, its item and its title.
  The item is what the pane's view answers `host.item` for its `host.showing`, else that
  `host.showing`; the title is the view's `host.title`.
- `slot.notices`: the notification centre's rows for this network, each naming the program, the
  item it is about and that item's title (`notify.about`).
- `slot.rail`: the programs the app offers, with their labels, groups and unread badges.
- `slot.findable`: the view hands the host its rows, which Search shows under Items.
- `slot.listed`: the programs on this network whose notifier answers lists.
- `slot.list`: a subscription to the first rows of one program's list, an item each time they move.
  The host opens an ask with the notifier of that program running for the person here
  (`notify.lists`), which answers it with `notify.list` and again whenever those rows move, until
  the subscription drops and the ask closes. An item is the rows and whether more follow, why the
  notifier could not read them, or `Unlisted` or `Gone` (the notifier stopped), which end it.

From these the view keeps the user's rows on the device, in the view's store:

- `open/<hex program>.<hex item>`: an item the user opened, with its title as its view or notice
  last gave it, when it was opened, whether it is starred and whether a notice pushed it. A row a notice pushed shows an @ badge until opened.
- `pushed/<hex program>.<hex item>`: the newest notice handled for that item, so a relaunch does
  not push it again.

The rows show Starred, then Open in the order opened, with the item in front highlighted. Below
them, Programs folds the list of each program `slot.listed` names; an unfolded list follows `slot.list` for
as many rows as the column fits, and More follows that many more in its place. Chat's notifier lists
the account's rooms as Chat's room list holds them (its seats and the rooms holding what is meant
for it, direct rooms newest first), Pages' its trees in reading order, Files' the reader's home and
`/shared`; a list that fails or whose notifier stops says so in the fold, and an ended or restored
unfolded list is followed again once `slot.listed` names its program. A row's menu offers Star and Remove from sidebar. Clicking a row opens its link, which
raises the window that already shows the item or opens one, and the window shows the item alone.

The rows are per device and per network (spec D2). `src/model.rs` holds them as one state machine:
what the store holds, what each host update adds, and the order the rows show in.
