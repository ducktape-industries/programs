# files-view

The network's shared disk on screen: places, folders, files, writes, who may write, and the sealed
folders this device is a member of. See the [files contract](../files/README.md).

## What a sealed folder holds stays on this device

- **One question finds what is at a path.** `queries::entry`, `queries::folder` and `queries::file`
  first ask `Protection::at` what covers the path, and only a path in the open goes to files as it
  is written. A group's folder is found from the top down (`files_sealed::over`), so files hears
  no name below the seal. A read that skips this question tells the node a sealed name.
- **The snapshot holds no listing and no file.** The app writes a leaving pane's snapshot to disk
  as it is. `Files` serializes its pages, the reader and the snapshot opened from the history, and
  each page is cut to the part of its path known to lie in the open: a page inside a sealed folder
  becomes the folder's own, and a page nothing has been read about yet becomes the places. The
  route Files names as shown (`host.showing`), which the desktop app keeps with its windows, is
  cut the same way.
- **A sealed page or link is drawn from what this device opened.** The host draws a page it reads
  from the node itself, which holds only ciphertext, so a sealed `.html` shows its text; a sealed
  markdown file's links keep their addresses and are not looked up.

## A write is based on what its page read

The read that fills a page asks `LastChange` of what it shows before it reads the rows or the bytes,
below a seal by the stored name, and keeps the answer as the page's `base` (`queries::base`). A form
takes its text and its base from the same page, so files refuses the write as stale when anyone has
since changed what it touches, a removal included. A base asked for later, as a form opens or is
sent, names a commit the reader never saw, and the write would go over it.

## A new file and its list are one act

A new file or folder with a list of its own is one `op.bulk`: the commit, then the list on the
access role where a program fills it, the guard and its policy (`policies::with_its_list`). They
land together or not at all. A network that runs no bulk yet (`view::bulk`) makes neither, and the
form says so.
