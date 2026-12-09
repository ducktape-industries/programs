# sidebar

The app's global sidebar. The `sidebar` program keeps nothing on chain: it takes no op and answers
no query. It exists so its view rides its code and the network's `sidebar` role can name it
(`crates/sdk/founding/founding.toml`). The view is `crates/app/sidebar-view`.

## What the view does

The app seats the view of the program in the `sidebar` role in its sidebar slot. The view declares
`Capability::Slot`, and only a view seated there is answered on `slot.*`:

- `slot.windows`: every window and its panes, each pane as its program, its item and its title.
  The item is what the pane's view answers `host.item` for its `host.showing`, else that
  `host.showing`; the title is the view's `host.title`, which names the place its
  `host.showing` reports by the end of the same turn. While a pane's item is still asked it names none.
- `slot.opened`: one item each time a pane comes to show an item (its window, program, item and
  title), and each time the title of the item a pane shows changes (`retitled`), in order.
- `slot.showing`: `slot.opened` whose item also names what that pane showed until then (`before`,
  empty when it showed none and on a retitle). The view follows this one; a host before level 54
  refuses it `unknown_request`.
- `slot.close`: the view closes every pane of its network, in any window, that shows an item.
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
- `slot.folder_listed`: the programs on this network whose notifier answers its list a level at a
  time; a notifier declares it by following `notify.folder_lists`. A host before level 48 refuses it
  `unknown_request`, and every list stays flat.
- `slot.folder_list`: `slot.list` of one level of a program's list, its top or one folder's by path
  (`notify.folder_lists`, answered with `notify.folder_list`). Its rows are items, and folders with
  their path, title and the item of the folder's own row, if it has one.
- `slot.titled`: the programs on this network whose notifier answers titles; a notifier declares it
  by following `notify.titles`. A host before level 48 refuses it `unknown_request`, and the view
  asks no titles.
- `slot.titles`: a subscription to the titles of some items of one program, an item each time some
  move. The host opens an ask with that program's notifier (`notify.titles`), which answers every
  title it holds with `notify.title` and again each one that moves. The ask stays open while that
  notifier is replaced: the host hands it to the next one, which answers it afresh.
- `slot.endings` (level 56): a subscription to which of some items of one program have ended, such
  as an archived room, an item each time more do. The host opens an ask with that program's
  notifier (`notify.endings`), which tells each asked item that has ended with `notify.ended`, once.
  A host before level 56 refuses it `unknown_request`, and rows then stay as before.

From these the view keeps the user's rows on the device, in the view's store, which is their one
owner: a row is added only by an opening `slot.showing` tells or a notice, taken over only by an
opening that turns a pane away from the row's item (the new item takes its place; a starred row
stays, and the new item gets a row of its own), renamed only by a
retitle of its own item or a title its program's notifier tells (`slot.titles`), and removed by
the user, or when its program's notifier tells its item ended (`slot.endings`), unless the row is
starred. The view asks each program `slot.titled` names for the titles and the endings of the rows
it holds of that program, asks afresh when those rows change, and lets the ask go when the program leaves
`slot.titled`.


- `open/<hex program>.<hex item>`: an item the user opened, with its title as its view, a notice or its program's notifier
  last gave it, its place in its section, whether it is starred and whether a notice marked it. A notice marks its item's row, one already there or a new one, unless that item is the front pane of the focused window; the mark shows until the item is opened or comes to the front of the focused window.
- `pushed/<hex program>.<hex item>`: the newest notice handled for that item, so a relaunch does
  not push it again.

The rows show Starred, then Open, each in the order the user put them, with the item in front
highlighted: a new row goes last, and a row dragged onto another of its section takes its place. Below
them, Programs lists the programs `slot.rail` names, in its order. The programs of one group (their
view's `GROUP`) stand as one row where the first of them stood, folded at first, showing their
unread badges summed while folded; unfolded, they show one step in. A group named `Settings` is left
to the app's Settings, as the view SDK's `GROUP` says. Programs folds the list of each program `slot.listed` or `slot.folder_listed` names. An
unfolded list follows `slot.folder_list` for its top where its notifier answers by level, else
`slot.list`, for as many rows as the column fits, and More follows that many more in its place. A
folder row folds too, starting folded: unfolded, it follows its own level the same way, under its
row, with its own More, and its name opens the folder's own row where it has one. Which groups,
programs and folders are unfolded is kept with the view's state on the device. Chat's notifier lists
the account's rooms as Chat's room list holds them (its seats and the rooms holding what is meant
for it, under the folders a `/` in a name files, direct rooms newest first), by level and flat
from the same tree, Pages' its trees in reading order, Files' the reader's home and
`/shared`; a list that fails or whose notifier stops says so in the fold, and an ended or restored
unfolded list is followed again once `slot.listed` names its program. A row shows its program's icon, as that program's view manifest names it (its code from the
programs roster, read with `blob.manifest`), its title, Star and ✕; ✕ removes the row and closes every pane of this network
showing it, in any window, as a browser closes a tab. Clicking a row opens its link, which
raises the window that already shows the item or opens one, and the window shows the item alone.

The rows are per device and per network (spec D2). `crates/app/sidebar-view/src/model.rs` holds them as one state machine:
what the store holds, what each opening, retitle and notice adds, and the order the rows show in.
`slot.windows` says which row is in front and which copy files notices: the copy in the focused
window, else, while no window of this network is focused, the copy in its lowest-numbered window.
