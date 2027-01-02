# files-view

The network's shared disk on screen: places, folders, files, writes, who may write, and the sealed
folders this device is a member of. See the [files contract](../README.md).

## What a sealed folder holds stays on this device

- **One question finds what is at a path.** `queries::entry`, `queries::folder` and `queries::file`
  ask `Protection` what covers the path, and only a path in the open goes to files as it is written.
  The account's own folders are known by their rows; any other seal is found from the top down
  (`files_sealed::over`), so files hears no name below it. A read that skips this question tells the
  node a sealed name.
- **What is shown unsealed is read beside that question, anything else after it.** A place (the
  reader's home, `/shared`, the whole tree), a row of the open folder on the screen that is not marked
  sealed, that folder itself and those it is in have every name in the open already (`Files::as_shown`),
  so `queries::holds` asks what is there without waiting for `Protection::at_once`, since far from the
  node each wait is felt. Nothing is drawn before both are answered, and a seal wins. A sealed row, a
  folder seen from inside its seal, a row not read yet and a path from a link wait for `Protection::at`.
- **Every sealed folder has a page.** One of a group opens for its readers and the account's own
  folder for its devices. The folder an app keeps the account's settings in, and another account's
  folder, never open here: their page says what they are (`Stands::Settings`, `Stands::Anothers`).
  In its parent's list each is said to be sealed (`Folder::seen`, from `SealedTo`), never counted, and
  offers no rename or delete, which files refuses for a sealed folder, and no link.
- **The seal says who can read, not the edit row.** Each pane uses its own answer, `Folder` or
  `Opened`, including below a seal. Only an open personal folder or a file actually opened under its
  seal can say only you: `Protection::Account` is personal too but never opens here. A shut folder
  keeps its status card. A group seal explains read and recovery access, not a list of current devices;
  audit alone gives no file contents. The badge and explanation have one spoken label.
- **The snapshot holds no listing and no file.** The app writes a leaving pane's snapshot to disk
  as it is. `Files` serializes its pages, the reader and the snapshot opened from the history, and
  each page is cut to the part of its path known to lie in the open: a page inside a sealed folder
  becomes the folder's own, and a page nothing has been read about yet becomes the places, unless it
  is a place itself. The route Files names as shown (`host.showing`), which the desktop app keeps
  with its windows, is cut the same way.
- **A sealed page or link is drawn from what this device opened.** The host draws a page it reads
  from the node itself, which holds only ciphertext, so a sealed `.html` shows its text; a sealed
  markdown file's links keep their addresses and are not looked up.

## An artifact is a file open here

A link to an `.html` file, as a card in a chat, opens this view like any other link to a file, and
nothing of it is the app's but the page itself: the app confines it and hands it the bytes its
addresses name. The path, the actions, Preview, Code and Copy code are drawn here. On a desk the page
says it takes its room whole (`min_h_full`, `ui::file::room`), so the head stands still over it and what
the page pins to its own edges stays there. A phone shows its card, whose press opens the page over
the whole screen.

Files knows a zip and nothing in it. A path that goes on past one (`/shared/site.zip/index.html`, as a
chat links a site someone sent) is read through the host (`zips.rs`, `link.read`): it has no
guard, no writes and no Download of its own, and its path leads to the zip.

## Every page has a visit of its own

The window's Back and Forward know a page by the bytes Files names it with (`Route::visit`), and two
pages with the same bytes are one page to them: a press from one to the other is no step, and Back
passes over it. A folder or a file is its path without the leading slash, and Places, the first page,
is empty. A name that starts with a slash is then free for the others: `/` is Everything, `/history`
the history under a finger, `/snapshot/<id>` a snapshot and `/beside/<path>` a file opened from a list,
which returns beside its folder's and not as the page a link to it opens. A new page takes such a name
too, and `Route::visited` reads it back as the pages it stands on. On a phone a file fills the screen
however it was opened, so there it is one page under its path, and what it was opened from is how it
stands (`Stands::visit`).

Under a pointer the history is the other tab of the first page, and a tab is no step. So it is only how
that page stands there (`Files::where_it_stands`), and the first page is returned to on the tab it was
left on.

A link to the file already on the screen is no step either: it takes the list away at once, since nothing
is left to look up, and stands in the same visit (`stands_alone`). So does a link into a pane that starts
from the snapshot another pane left on that file, which stands there before the link comes.

The route Files says it shows (`host.showing`) is another thing: what a link to the page holds, so it
is the path alone for a file opened from a list and empty for the others of these.

## A write is based on what the person saw, or writes over nothing

The read that fills a page asks `LastChange` of what it shows before it reads the rows or the bytes,
below a seal by the stored name, and keeps the answer as the page's `base` (`queries::base`); of a
file it keeps the whole commit, since its page says who changed it last. A form
takes its text and its base from the same page, so files refuses the write as stale when anyone has
since changed what it touches, a removal included. A base asked for later, as a form opens or is
sent, names a commit the reader never saw, and the write would go over it.

What such a refusal means is read again and said in the form, which then goes on from what stands
(`standing.rs`): a removal says who changed the thing and the next press deletes it as it is now, one
gone already closes as done, and an upload says beside each file what it would replace now.

A text edit refused so is not the person's to begin again (`again.rs`). The form reads the file as it
is now, puts both edits into one text (`both-edits`) and commits that over what it just read, so what
each wrote stands and nobody is asked to choose. A file removed meanwhile is said, and
the next commit puts it back. A sheet closed while its bytes still go up stops
there, before any commit. One closed after its commit left goes on the same way, and one that holds a
text and did not land comes back once no other sheet is open.

A form that makes or moves something names no text the reader saw, so it goes by what stands at the
press: the newest snapshot, then whether the folder is there, what is moved is there, and the name is
free. A folder is there where files list it, so a home nothing was written to yet counts. It writes
over nothing, and one that asks for a name alone makes no folder again that somebody removed; the
folders a typed path names are made with it in the open. What moves between that look and the
commit is refused as stale and looked at again. Below a seal the same is asked by the clear names,
which only this device reads: a sealed name is its own path, and files cannot tell a new file from
the next version of one. A save below a seal whose readers changed brings them up to date first, so
nothing typed waits for a press elsewhere.

## A link and a copy are made where the reader may write

Make a link and Make a copy are offered on whatever the reader can see in the open, whoever may write it
(`Files::made_of`): what another keeps to themselves is just what a link is for. So where they go is not taken
from what they are made of. The form names a full path, beside the original where the reader may write there and
in their home otherwise (`Files::suggested_path`), and the person types another if they want one. A copy names the
chunks files hold already, read at each press, so it is the file as it stands then and nothing goes up again. It
takes none of the original's meta, which may let a program take that file out again (`source.taken-out-by`).

Neither is offered below a seal. files takes no link there, and a path typed on a page in the open tells files
each name on its way. So a typed path, a rename's too, asks `Protection` first how far it lies in the open, and
one that would go into a sealed folder is answered here, before any name below the seal is sent
(`Names::leads_below_a_seal`).

A link opens what it leads to, at that path, so its own row is where it is renamed or deleted: a right press or
the Menu key under a pointer, and a finger held on the row on a phone. One that leads nowhere opens itself and
says what it pointed to. A row knows which it is from `queries::marks_of`, which asks what the links of a page
lead to in one question beside which of its folders are sealed.

A write acts on a name, not what the name leads to. `Names::at` reads the entry itself, even for a link
that leads in a circle or into a folder the reader cannot see. In the open `Find` seeks to the name and
lists it before any longer name. The same read checks what would be replaced by a picked file past the
last row shown or after a stale write. To check that a new link leads somewhere, the form asks
`Entries` instead: that read follows the links.

## A drop is an upload begun from the folder

Files dropped on a folder from the computer open the form Upload files opens, with them in it
(`Files::upload_to`): the drop names the folder, and the form says what would be replaced before
anything leaves. The folder takes them where it offers that write (`Files::made_in`), and lights
while they are held over it. Any other is left without the listener, so it does not light either.

A full folder is rows from top to bottom, so a row keeps no part of the mouse from the folder around
it (`block_mouse_except_scroll` would leave a drop nowhere to land). The one press both hear is the
right one, and there the row's menu is the answer (`Files::open_menu`).

## A new file and its list are one act

A new file or folder with a list of its own is one `op.bulk`: the commit, then the list on the
access role where a program fills it, the guard and its policy (`policies::with_its_list`). They
land together or not at all. A network that runs no bulk yet (`view::bulk`) makes neither, and the
form says so. Who can edit it is typed by name or number, with commas between. Each is found before
the commit leaves (`Form::find_writers`), and a name nobody or several go by stops it in the form.

## A file shown outside

A file is shown to somebody with no account by a link that opens it alone (the files program's guide).
`outside.rs` names it to `shareable-view`, which draws the sheet of its links and, while one opens the file,
a line over it that says so to everyone here. A link that ends in the sheet's name (`shareable_view::SHEET`) opens the
file with the sheet over it, where no file of that name stands (`queries::linked`). A folder, a symlink, a file a sealed folder holds and one out
of a zip name none. The passwords of the reader's own links are the one shared setting files-view keeps.

## What plays says how far it is

A video, once it is played, and a picture that moves say how far they are on a line that is dragged to take them
elsewhere (`design::play_line`): on the file's page in a row under them, with Play and the times, and in a card on a
line that hangs from them and takes no room (`ui/file.rs`, `how_far`). `Video` keeps that by the file's content, so
a file that is written again begins anew. A video at its end stays there, held, to be taken back; an app that tells
no length shows no line, and there the video goes back to its first picture.

## A phone plays elsewhere what its page cannot

An app that draws video may not play this file. On a phone `Video` keeps the tap until the player's first state after
`Starting`, another press or a press elsewhere on the page. If the player answers `Failed` or `Unsupported` while the
tap stands, that tap opens the device's viewer (`file.preview`) and no error is shown first. If the app wants a
fresher press, or the video stopped after it showed a picture, the next press on it opens the viewer. A desktop has no
viewer to hand to: it says why and offers Play again. A still speaks for a video only while nothing plays and the
viewer does not have it.

## The page left stays until the folder gone to is read

Opening a folder takes nothing off the screen before there is something to put there: its path, its
buttons and its rows come together, in one drawing. `Files::pages` is where the reader goes, at once;
`Files::on_screen` is what is drawn, the pages as they stood (`Left`) until the folder of the page
gone to has landed or was refused (`arrives`). So a view of a page and everything it offers ask
`Files::page()`, which is the one on the screen, and only the loaders read for `pages.top()`. The
folder and the file work the same way: a slot emptied to read another hands what it showed to `Left`
(`turns_to`), which draws it (`folder_shown`, `file_shown`) and gives it back to a reader who goes back
before the read is over. So what lands for the page gone to, a refusal too, is drawn on that page alone.
A page opened meanwhile is opened from the one on the screen, and Back goes back from the one gone to. A read
that lasts is said by a bar over the page (`coming`), and the pointer and the keys stay where they are.
The note of a page goes with it: a line that takes room is gone in the drawing that takes its place
back, or it would lie over the next page's path as it fades.

A path a link names is a file or a folder, which only a read tells. Where the reader stands at a page
that was read, it stays until then. Where nothing was read yet, as in a Files the link itself opened, the
path has a page of its own from the press on (`Route::Linked`), which says that it is read and, where it
is refused, why, with a way to ask again. The file or the folder takes its place at the same depth and in
the same visit (`land_where_it_stands`), and that page is what `Left` keeps until a folder's rows are read.

## A list stands beside a file only where the file was opened from it

Who opens a file by a link came to read it, so it has the whole pane, however wide, and its path leads to
its folder. A file pressed in a folder or among what was found keeps that list beside it. The pages under
the file say which it is (`Files::is_from_a_list`): the list is the one right under it, or there is none.
So whatever opens a file gives it the pages it was opened over, and nothing else keeps that fact. A link
in a file's own text takes the list along where one stands (`land_followed`) and brings none where none
does. A file opened from a snapshot, or in a window the app opens again by its route, is opened by its
path, as a link opens it, and stands alone.

History records who changed which paths and when. A snapshot lists those changes, not copies of
what was there. The list says before the first row that added and changed paths open their current
contents. Each such row says it aloud too. Removed paths have no action.

## A folder stands still as a file opens beside it

In a pane wide enough for two columns each is the page its path has alone (`folder::folder`,
`file::file`): the folder keeps its path, its buttons and who can edit it over its rows, and the row of
the open file is marked. So nothing over the rows may ask whether a file is open. What stood there only
while none was would move the rows under a hand that is on one, and its next press would open another
file.

Two paths are then on the screen, so a page asks what a path offers by that path (`Files::offered`,
`guardable`, `file_to_save`), and a button both columns hold says aloud what it acts on
(`words::called_aloud`, `guard_aloud`, `copy_aloud`). Where one guard governs both, its policy is read
once for both rows (`Files::policy_of`), so the sheet either row opens is that one policy's. A folder
renamed or removed takes the page of the file open from it along (`Route::after`). The column that
waits for a pick asks for one only while the list beside it has a row to pick.

## In a link's card

The card's own line names the file or the folder and a press on it opens it, so in one (`view::Given::inline`)
the view draws what the file holds, or the folder's rows, and nothing of the screen around that (`card.rs`):
no path, name, kind, size, policy, choice of source, zoom or write. It is as tall as that is, with the words
at the card's own sides. A file it cannot show keeps its Download, which is all one can do with it. A row and
a link in a file open in the app, for nothing leads back in a card. Until the host has said what frames the
view (`Files::framing_heard`) it draws nothing, and neither until what the path names and all that follows from it
is read (`view::CardOpens`), so the card opens once; a path that is refused or gone says so at once.

## What was found is a page over the one it was typed on

The field over the pages asks `FindByName` at each letter (`finding.rs`), and what it answers is the
page `Route::Found`, over the page typed on: the first letter opens it, another letter takes its
place and its visit, so Back returns to the folder in one step however much was typed, and an
emptied field does the same. Its visit names the page it was typed on too (`Asked::typed_on`), so a
search the window returns to stands over that page again, and leaves for it. The hits on the screen
stay until those of the next letter answer. The field shows what the page looks for
(`Files::settle_field`), so after Back, Forward or a restart they say the same; text being typed is
of its page at once, so nobody's letters are taken. On a phone it is no deeper page either: the
title and the field stay where they are and the list alone changes, or the keyboard would close at
the first letter.

It looks in the folder it was typed in and all below it, and two buttons over the hits choose
between that folder and everywhere. A page of a sealed folder has no such field
(`Files::finds_from`): what is typed there names what files must not hear, and its own field
(`Searching`) looks on this device or on the company's node. Nor has a path still read
(`Route::Linked`), which may prove to be one.

## A press is over once its page was read with it

An op that landed has not moved the page yet: the read that shows what it did is still to come. So a
press on a page (Limit who can edit, Remove this limit, or an act of a sealed folder's card) is out until a read that
began after it landed has answered (`Out`), and until then its button alone is busy and the page's
other acts are off. That read asks the program itself (`ask_anew`): the answers a page has standing are
as they were until the node says that they moved, which it may say after it says that the op landed. A
card's page also hears nothing meanwhile (`Files::act`), or it would show each
step of an act that takes several. Starting a new personal folder lands when this device holds the
new folder's key (`Sharing::shared_started`), not when the old one is closed.

What deletes a folder asks first: the button becomes a knob to slide, for the very folder it was
pressed on (`Deleting`).

While this device is still finding out whether it holds the folder's key, the page says that it
reads the folder; that it waits for another device, or that none can open it, is said once it is known
(`sealing::finds_its_key`).

## Parts, and what each may touch

`Files` is the browser: its pages, the reader, and what is read for the page on top, which every
other part is opened from and which the snapshot keeps. What a person does beside browsing is a part
of its own, an entity that owns its state and what it asked, so no answer finds another's state:

- **`Form`** (`write.rs`), one write being filled in and sent. It says how it ended (`Wrote`), to the
  end though its sheet was closed or another form opened since.
- **`Sealing`** and **`SealForm`** (`sealing.rs`), the presses on a seal and the sheet that seals a
  folder (`Pressed`, `Sealed`).
- **`Searching`** (`searching.rs`), a sealed folder's field and what it found.

`Sealing` and `Searching` stand while this device sits for a reader, and another session starts with
new ones. What one reader sent is told to nobody once another reads: a part carries whose it is
(`view::Whose`), and a session that names no account is nobody else.

A page opened through a path that has to be looked up first is the one `Opening` at a time: a page
opened meanwhile ends it, and a session that changes looks it up again as its reader.

A folder's entries and a snapshot's changes are drawn a hundred at a time, and Show more draws the
next (`Files::rows_of`, `Files::changes_of`), whether files answer them in pages or a sealed folder's
were all opened here to be put in the order of their clear names. One file of a sealed folder is asked
for by the paths its name is kept at (`Opened::find`), never by listing the folder.

**The history stands still while it is looked at** (`Paged::stays`). Somebody commits every few
seconds, and a list that took each one in would put another snapshot under the pointer. So the
history and the Latest of Places say "Show 3 new" at the end of their head, and a press takes them in
(`Files::show_newer_snapshots`). Going between Places and the history opens the list anew, with
the newest. Coming back from a snapshot does not: beside a wide pane's snapshot the list never went
away. On a page of a folder or a file the history rests and asks nothing, so opened from there it
waits, as a folder does, until it is read. The history's row on a phone's Places names the newest
snapshot as it comes, since it moves nothing.

A draw only reads. What follows from a change (the title, the place shown, whose policy the row
names, the names links go by) is settled once by `Files::settle`, after the update that moved it.

## Keys and a screen reader

- **A folder's entries and the history are one Tab stop each** (`keys.rs`, on `design::options`). The
  arrows, Home and End walk them, Enter opens the one they are at, the Menu key or Shift+F10 opens
  its menu, and a shortcut (Backspace, unless the person gave it another key) goes up a folder. A row added as a Tab stop of its own would put a hundred
  stops before what follows it.
- **The list stands where the person was.** `Files::stands_in_the_folder` takes it to the file just
  opened, or to the folder just left, and a page a key opened hands the keys to its list
  (`Files::settle_keys`). A folder still being read draws its list with no rows, so the keys have
  where to stay.
- **A row says all it draws** (`design::heard`), since a name replaces what is under it.
- **What happens elsewhere is told in one place** (`aloud.rs`): a write that was refused, a file or
  snapshot opened beside its list, how a sealed folder stands, what a search found. A line it tells is
  not a `Status` or `Alert` as well, or it is read twice. What a press did (a write that landed, a file
  saved, a link copied) is told by its own line, which passes (`Files::did`). A form tells its own refusal
  inside its sheet, which hides the page behind it.
- **A form scrolls whole**, its title and buttons with it (`ui/form.rs`): the sheet gives a scroller its
  height only as its one child, and in large letters the buttons are far past the window's end.
