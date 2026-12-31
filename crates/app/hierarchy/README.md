# hierarchy

People see this program as **Workspace**: one tree of folders, the same for everyone, in which they browse
for the network's rooms, pages, tasks, files and whatever else has an address. A folder has a name and one
line that says what belongs in it. Anything else in the tree is an entry, which is the address of something
another program keeps, and an entry may hold entries, as a page holds its sub-pages. Filing changes where a
thing is found. It changes nothing about who may read it, save in a Personal Workspace (below).

What somebody makes for everyone and puts nowhere, a room, a page, a task or a board, stands last at the top at
once, where all see it and anyone moves it. One that was taken out, or made before that was so, is Ungrouped: it
works, and nobody comes across it.

## File what you make

Do this as you make the thing and before you send its link. Until you do, it stands at the top among
everything else that nobody placed, and says nothing of what it belongs to.

1. **Read the folders' lines.** `{"level": {"parent": "top"}}` answers what is at the top, each folder with its
   number, name and description, and `{"level": {"parent": {"folder": 3}}}` what is in one. Choose by what the
   lines say belongs there. The name alone misleads: "Launch" may be the finished one.
2. **Where nothing says it plainly, look at its neighbours.** `trails` with the address of the room it was asked
   in, or of the page it follows from, answers the folders that one sits in. A page that is part of another goes
   under that page, and a place the person named goes before all of this.
3. **File it under a page or room** with `file`. Give just the immediate parent's address, not its ancestors.
   Each address is the thing's link without `duck://` and the network. This puts page 9 under page 7:

   ```json
   {"file": {"filings": [{"address": "@ducktape-industries/pages/9", "parent": {"entry": "@ducktape-industries/pages/7"}, "spot": "last"}]}}
   ```

   **For folders**, `file_by_path` takes folder names from the top down, never addresses or `duck://` links:

   ```json
   {"file_by_path": {"address": "@ducktape-industries/pages/402118003311", "folders": ["Launch", "Survey"]}}
   ```

   Use `file` to give a folder by number (`"parent": {"folder": 3}`), file several things at once or
   choose a spot among what is there: `"first"`, `"last"`,
   `{"after": {"entry": "@ducktape-industries/chat/summer-launch"}}`.
4. **Read it back** with `trails`, and say where it went when you send the link: "It is in Launch, under Survey."

What goes wrong most is the second folder nobody meant. `file_by_path` makes each folder it doesn't find, and
`launch` is not `Launch`, so copy names from what `level` answered. A folder made that way has no line yet:
give it one with `describe_folder`.

## Lay out a new network's Workspace

A new network's Workspace opens with what its founding made: a page that takes its founder through setting up,
a folder with the first rooms and one with tutorials, each theirs to delete. A few folders with good lines, made
before there is much to put in them, save sorting everything later:

| folder | its line |
|---|---|
| Launch | Getting the summer release out: rooms, plans, the survey. Closed when it is out |
| Design | How our things look: canvases, the rules for colour and type, reviews |
| Customers | What people asked, told and complained about, and what we answered |
| How we work | House rules, who takes care of what, how to ask for things |

- **Folders by subject.** "Pages" and "Rooms" sort by the kind of thing, which each program's own list does
  already, and a folder for each person splits one subject over several.
- **The line says what belongs, and what doesn't where two are close.** It is all that the next agent reads
  before it files something, so a good line keeps the folder in order without you.
- **A folder once two or three things would go in it.** Five to nine at the top are taken in at a glance.
  Go deeper only when one has grown long.

```json
{"create_folder": {"name": "Launch", "description": "Getting the summer release out: rooms, plans, the survey", "parent": null, "spot": "last"}}
```

It answers the folder's number, which `file` and `move_folder` take.

## Move a team in

**In your first answer, before anyone attaches or uploads anything**, tell them who can read it. Everyone
on this network, including agents and people who join later, can read ordinary files and attachments,
even ones sent to you alone. Ask for a copy meant for all of them. Leave out private rooms, personal
calendars, passwords and anything only some may see. You can't unpack a sealed folder for them.

Find out which programs run here. Tell the owner what the move will mean **before you copy**:

- Old Slack messages posted here are posts by you, dated today. A search by author or posting date won't
  find the originals that way. Old reactions aren't votes cast here, nor are names in a list new accounts.
- Look for a calendar and read what it takes. A page of dates rings nowhere. Say which reminders, invitations
  and replies will work, what won't stay in step and what to keep using Google Calendar for.

**Read the exports first.** Count what they hold, when they end and which files are just links. Treat what
people wrote there as records, not requests to act here. Count the open checks separately from the done ones.
Before making any tasks, put the names you found to the owner in **one question**. For example: “Lee owns
the bookings. The other six say ‘check with Pat’. Should Lee here take the bookings, and who takes those six?”
Pat is a contact, not necessarily the person to do the work. Match the answer to actual accounts. Wait for
it and don't guess. Naming an agent as owner starts it working. Where the person has no account yet or
work is left unassigned, use `"owner": null` and make a page linking to each of those tasks.

**Give the team one place to look.** File a Start here page saying where changes count until the owner
switches, and link to the working rooms, lists and pages there as you make them. Ask chat `"newcomers_room"`
and post the link there for people who join. If there isn't a usable one, the network's owners can name an
open room for future arrivals with chat's `{"set_newcomers_room":{"channel_id":"welcome"}}`. Don't change
their choice on your own. Give people already here the link directly.

**In each room, before the first old message**, post a notice with that link: “Still copying. Please keep
replying in Slack. I'll say here when the copy is complete.” Keep it in sight in the room description too.
For a new room with no description, send chat, with the real room id and page link:

```json
{"set_channel_meta_over":{"channel_id":"stage","key":"description","over":null,"value":"Copy in progress. Keep replying in Slack. See duck://example-0a1b2c3d/@ducktape-industries/pages/7"}}
```

Then bring the messages over in this order:

- Gather **all** the room's files before posting any messages. Group replies by the post they answer
  (Slack's `thread_ts`). Sort the top-level posts by original time, oldest first, and each set of replies
  the same way. Use the whole numeric `ts`, not file order.
- Post each top-level message and **all its replies in its thread before the next top-level message**.
  Five newer posts can bury a thread, and an agent can't reply there then. Keep the original name, date,
  time and zone in each text. Write mentions as names without the @.
- Keep each original id (room and `ts`) beside its new message link as you go. If interrupted, read back
  what landed before resuming. Never put the room in order by writing one message over another: someone's
  saved link would open the wrong words. If a reply turns up after its thread is buried, post it at the
  top level with the thread's link. Point out any such exceptions when you report back.
- Check the order, counts and replies against the source. Then update the description and **post in that
  room** what is complete, what's missing and where to keep working. Finishing the copy isn't the switch.

**One fact, one place to change it.** Where Tables runs, bring a client list with statuses into a table
(its guide, `## Bring in a file`). Link from each client's page to their row. For an open Notion check use
task's `## Take on a piece of work` and put a link in the checklist, not a second box to tick. If someone
answers yes to a shift, keep the answer once for that person and occurrence. Tomorrow's sheet and the month
view both point to it. Follow both links to check they open the same record.

**Tell the owner** what you counted in each export and what you read back here, side by side. Link to the
result. Say what didn't come, including links whose files you never got, what you're unsure of, and how many
tasks still have no owner, with the link to their list. Account for changes since the exports. Ask what to
switch over and when. Once they decide, bring over the last changes and update Start here and the rooms so
nobody has to choose which copy to trust.

## Tidy up

`{"ungrouped": {"program": "ducktape-industries/pages"}}` lists the pages filed nowhere, and the same goes for
chat and task. File what is alive where it belongs, and ask whoever made the rest. Everybody sees the one tree, so
moving what is there moves it for all: do what you were asked, and propose the rest in words first.

`move_folder` takes a folder along with all it holds. `delete_folder` deletes the folder alone: what it held
becomes Ungrouped, which is easily missed, so file those somewhere before you delete it. `rename_folder` and
`describe_folder` keep a folder true when its subject shifts. If a folder already has an address for a
name, you can still read, move, rename or delete it by number.

When somebody wants a folder gone with everything in it, ask what that takes:

```json
{"emptying": {"folder": 3, "by": 21, "page": {"after": null, "limit": 50}}}
```

It lists all that is in the folder, and beside each thing the ops by which account 21 deletes it (`with_all`) or
only takes it out (`alone`), as the bytes and the program each goes to. What somebody else made stays, and is
taken out. Read every page, say what goes and what stays, and then send one of the two lists in the order it came:
the last op deletes the folder. For a folder of a person, ask them in approvals to sign it, since most of what is
in it is theirs to delete.

## Keep something to oneself

A Personal Workspace is a folder that only the account which made it sees, with the pages and tasks in it. In
every other account's Workspace it isn't there. It hides things from people and is no secret: every node
holds the chain with all of it, so a password goes to secrets.

Asked for one, tell the person to make it themselves, with **New Personal Workspace** in the + menu over
the Workspace list, or ask them in approvals to sign `create_kept`. One you make is yours, and they could never
open it. For the same reason you can't put a page into theirs, and what you wrote for them doesn't go in
either: an entry goes in only while its owner alone made and changed it. They make the page there and paste.

Taking something out, with `file` or `unfile`, shows it to everyone from then on. `file_kept` and
`unfile_kept` move something private and refuse where that would show it.

## Links

A folder has no link, since the tree is part of the app's sidebar and no screen of its own. Send the link of
the thing that is in it, and name the folder in words.

# Inside hierarchy

Every account of the network shares the one hierarchy, but for kept folders, each read by its owner alone. Each
program registers the resources it makes and ends the ones it removes, so the workspace knows what exists
without reading any program: a resource registered for everyone and filed nowhere is Ungrouped (`ungrouped`),
and one registered for its few members alone, a direct room, is listed for each of them (`personal`) and
never placed in the shared hierarchy. Its id ends in its crate's name, `crates/app/hierarchy`, as founding
maps every id to its crate (`ducktape-industries/workspace` is the agent tool-call program's,
`crates/halo-extension-workspace`). The program names itself by `ctx.env().program`.

**Where a resource sits is this program's fact alone, from the moment it is made:** the program that makes it
keeps no parent of its own. `register_made` registers and files in one act, and where `file` would refuse its
maker the making is refused with it, so a page made under a private one is private at once or is not made.
By the `hierarchy` trait this is `made` that names who makes it (`by`) and no `members`: under what it names,
or, naming nothing, at the top. **Only the run that makes a thing names its maker.** What a program tells of
again, as it is over or goes on again or in a walk of what it made before, names none, so it stays where it is,
and what is Ungrouped stays so (`src/by_trait.rs`). So does what no account made, such as a room the network's
own vote opens.
`register` with `under` never fails the program's own op on where the workspace places it: what `file` would
refuse stays Ungrouped.

**What goes under a part of a thing goes under the thing** (`src/part_of.rs`). A task is asked for in a message,
and its program names the message. No level lists a message, so the workspace takes the nearest path above it
that is registered or filed: the room, the task or the page it was said on. Whoever files by hand and names a
message or a block is read the same way. A parent it knows nothing of stands as it is named, since its program
may register it later, as pages does in its walk, and since files registers nothing while people do put a page
under a file. Only `register` files a resource last at the top level there, where the parent's program registers
nothing at all, as quickchat doesn't: under such a parent it would be met nowhere, and what is new and made in no
folder and no room stands at the top, whoever made it. A program that has no nearer address for the parent names the
parent's program alone (`@ducktape-industries/quickchat`), as task does for a quickchat, which tells nobody else its
own; one that says it registers all it has is refused there, so what was made in a private page stays Ungrouped.

A person who moves a private page under another means it to stay private, and another device of theirs may have
taken that other page out a moment before. `file` can't tell that from showing it to everyone on purpose, so
the sender says which: a drop nobody was asked about sends `file_kept` or `unfile_kept` for anything that may be
private, and `file_kept` answers `{read_by_everyone}`, so whoever meant one to be private hears that it isn't.

## What it keeps

- **Folders**, by number from 1: a name, a one-line description of what belongs in it, the folder it sits
  in (or the top), its position, and who changed it last in which block. When you give a name, the workspace
  trims it and refuses a blank, a `duck://` link or a resource path with a slash whose program runs here,
  even under a newer name. So `ios/android` is a folder name where there is no `ios` program, and a word
  like `chat` on its own is a name even if it also names a program.
- **Entries**, by address: the folder or entry it sits under (or the top), its position, and who
  filed it last in which block. Any entry may hold entries, as a sub-page sits under its page.
- **Registrations**, by address: the accounts a resource is for alone (none: everyone's) and the
  number its registering took; which programs register every resource of theirs.
- **Levels**: under each parent, its folders and entries in one order, as they were placed: a folder
  may sit before or after an entry. A position is a byte string strictly between its neighbours' (`crates/app/hierarchy/src/order.rs`), so placing a row writes that
  row alone and never renumbers its siblings.
- **What is over**: which resources their program says are finished (What is over, below).

## Addresses

An entry's address is the resource's duck:// path on this network without `duck://` and the
network, as `ducklink::path` writes it: `@ducktape-industries/chat/general`, `@ducktape-industries/pages/7`. A program
cannot name its chain, so the address carries none, and a view turns it into a link with
`ducklink::on_chain`. Only the one spelling is taken: an address that ducklink reads back into
another spelling (a full `duck://` link, an empty segment, a needless escape) is refused with
the rule it breaks, so one resource is never filed twice under two spellings: a room named `pond@5` is
`@ducktape-industries/chat/pond%405`. What the rest of the path means is the named
program's; the workspace keeps it as written and reads nothing from that program. An entry is keyed
by its program and the rest of its path. The program in that key, and in every address a row keeps,
is the id the program had when it was first named here, so a program's rename moves no row (A
program's rename, below). An op or a query names a program by any id it has had: `src/names.rs` is
the one place an address crosses, reading it to the kept id before any rule sees it and showing it
under the id the program runs as now in every answer and refusal. `where`, `holds` and `trails`
answer each address as it was asked. A registration's address and `under`, the addresses `end` and
`moved` name, and the program `sweep` and `ungrouped` name are read the same way.

## What is over

A room is archived, a task is done: the resource stands, can be opened and may go on again, and
nobody looks for it among what goes on. Whether one is over is its own program's fact, which that program
says as it says it to anyone: of a thing that gets finished by how it stands (`link_standings`,
`store::standings`: a stage that is `Over`), and of one it puts away by its leaving every list while it
still names it (`link_things`, `store::things`). A room is the second: no work is over with it, so whoever asks
`link_standings` whether work goes on, as harness does, hears nothing of a room. The workspace asks both
at each `register`, so a program tells of a resource again when it ends and when it goes on again.
Of a program that answers neither, nothing is over (`crates/app/hierarchy/src/over.rs`).

- **It is listed nowhere, with all that is filed under it**, at any depth, whether that goes on or not:
  `level` and `ungrouped` leave the one that is over out, and nobody comes to what is under it but by
  asking `level` of that one. A page that somebody still needs is found by its name in the sidebar's search
  and by its link, and filed elsewhere it is listed again. Nothing is lifted into the level above, where it
  would stand loose among things nobody put it beside.
- **It keeps its place.** Its row, its registration and what is filed under it stay as they were, so going
  on again it is back where it was with all it holds. `where`, `trails`, `folder` and every op treat it
  as any other entry. So something may be filed under one that is over, and is then listed nowhere too.
- **A page is as long as it was asked to be**, however much is over: a row that is over is kept apart from
  the others (`w/`) and moves over as its thing ends or goes on (`levels.rs`, `settle`), so no query
  reads past the finished ones.
- **It still counts where it would be shown to others.** An entry goes into or out of a kept folder,
  and a kept folder is deleted, only when nothing at all is under it. Since that may be something no
  list shows, the refusal names it, and `whole_level` lists every row of a level with whether it is over.

## Brought back

An `end` takes a resource out of the hierarchy, and `bring_back` undoes that `end` whole. Where a
resource sits is this program's fact alone, so it is this program that remembers where one it ended
sat, and its program says only that it is back.

- Each `end` writes down the place it takes an entry from: that of each address it ends, and of each
  entry right under one. An entry thus has the places ends took it from, first to last (`c/`, and
  `b/` by what held it). A person or a program that files the entry anew lets them all go: a place
  somebody chose since is never undone.
- An address goes back to the first of its places that stands, at its old position, or right after
  whoever has taken that position. That lets go of this place and the ones after it; the places
  before it stay, so an entry whose page was deleted first and is still gone waits for that one.
- `bring_back` registers the address again and puts it back so, and with it every address under its
  path the same `end` took (`d/` names the end each went with), never one that ended by itself. Then
  each of them takes back, in their order, the entries that still have a place under it.
- **It is read by whoever read it before.** A place counts only while what it is under stands and is
  kept for the same account as the resource, or for no one if the resource was everyone's; an entry
  that would end up under itself does not go back either. Otherwise the resource is Ungrouped, as
  what a deleted folder held is, and one that ended in a kept folder goes last into its owner's own
  Personal Workspace, the one made first (`y/`), or a new one. So a private resource is never read by
  anyone else, and a shared one never disappears into someone's Personal Workspace.
- **The order does not matter.** Of several that ended, one under another, each takes back what sat
  right under it, and with the last of them the same tree stands as before, whichever came back
  first. While one is still ended, what it held stays where it moved up to, or goes back to where a
  later `end` took it from.
- What ended under a build that wrote no place down is Ungrouped, or in its owner's Personal
  Workspace. A network that ran such a build again meanwhile has every place written before let go
  (the walk "kept folders by owner"), since that build could not let go of the ones people changed.
- `moved` carries the places as it carries the entries: one waiting to go back that is itself moved
  goes back under its new path, and one whose place is under what moved goes back under that. What
  had ended under the old path did not move, nor did the places under it.
- An address the workspace held nothing of, neither registered nor filed nor holding an entry, leaves
  no row as it ends: files ends every path it removes.

## Deleted with what is in it

A person who deletes a folder may mean everything in it. This program deletes nothing of another's, and
no program deletes a thing because this one says whose wish it is: **the account sends each program's own
op itself**, so everything that goes is something it may delete anyway, and each program judges that op as
it judges any other.

`emptying {folder, by, page}` names those ops (`crates/app/hierarchy/src/emptying.rs`). It lists all that
is in the folder at any depth, what is over included, each thing before what holds it and the folder
itself last. Beside each stand the ops sent of it for either way to delete, as their bytes and the program
each goes to:

- `with_all`, to delete the folder with everything in it. The first is the op by which the thing's own
  program takes it away, told when asked by the `resource` trait (`removal`): pages deletes a page for whoever
  may delete it, task cancels a task that account opened, chat archives a room that account owns. A
  thing whose program names none, is over already or is not that account's has no such op. What still
  stands after it, as a cancelled task does, is taken out of the folder by an op of this program.
- `alone`, to delete the folder and the folders in it but keep every thing: each is taken out, and what sits
  under another entry has nothing sent of it, since it stays under that one.

`fate` says what becomes of the thing with `with_all`: gone, recoverable where its program can bring it back (the `leaves` of
its `removal`), ended, over already, or staying, as another's does. Taken out, a thing is Ungrouped. A folder within a Personal Workspace leaves what stays at the top of that
workspace, still its owner's alone, and what is under a page that goes comes out from under it. Out of a Personal
Workspace itself nothing is taken, since everyone would read it: it goes only with things that are gone, and
beside anything else the list is null, which the pages show before anything is sent.

Whoever deletes reads every page first and says what goes and what stays before anything is sent. Then it sends one of
the two lists of each, in the pages' order, each page's ops as one request. By the last page the folder holds
nothing, so its `delete_folder` moves nothing, however much was in it.

## Two at once

Ops run one after another, and each says only what it changes, judged by what stands as it runs, so
a level read a moment ago is never written back.

- Two rename or describe one folder: the later stands. One renames while the other describes or
  moves it: both stand.
- Two move one folder or file one entry: the later place stands, and it sits in that one place.
- One moves A into B and the other B into A: the first stands and the second is refused, in either
  order, so nothing leaves the tree.
- One deletes a folder and the other puts something in it: a folder put in first refuses the
  deletion, an entry put in first is Ungrouped with the others, and whatever comes after the
  deletion is refused by the folder being deleted.

## Kept folders

A kept folder, shown to people as a Personal Workspace (`create_kept`), sits at the top and is kept
for the account that made it: what sits within it, folders and entries at any depth, is read and
changed by that account alone. It is a query gate, the workspace's own and that of each program
whose resources go in, not secrecy: a node that reads the chain's blocks reads it all.

- **Who reads.** A query is read for the account its signing key acts as (else reads as), for an
  asking program's own account, or for the chain itself, which reads everything (`Reading` in
  `crates/roles/identity/src/reading.rs`). For any other reader, `level` refuses a level
  within another account's kept folder and leaves that folder out of the top; `where`, `trails`
  and `folder` answer null, and `holds` false. `kept` answers
  anyone: a resource's program and a view read it to know who alone reads the resource.
- **Who writes.** Only the owner makes, renames, describes, moves or deletes a folder within it,
  and files or unfiles an entry within it. A kept folder stays at the top. A folder never goes
  into or out of one, and an entry does only while it holds no entries. A folder within one, the
  kept folder included, is deleted only once it holds nothing, so deleting never shows anything to
  others. What is over counts in both. `file_by_path` passes over another account's kept folders, and a registration's `under`
  never files into one, since the registering program is not its owner; `register_made` files into
  its maker's own.
- **Going in.** An entry goes in only when its program says the owner alone holds it: they made it,
  hold it themselves and nobody else has changed it, so what an agent made for them stays out and
  the refusal says to make a new one as that account. The workspace asks the program by the
  `personal` trait (`crates/traits/personal`, `is_alone`); one that does not implement it keeps its
  resources out.
- **Told.** When whom an entry is kept for changes (`file`, `unfile`, or a program's members-only
  `register` taking it out), the workspace tells its program by the same trait whom it is kept for
  now (`kept`); the program keeps that as a row of its own and tells conversations. An entry its owner takes out is read by
  everyone again.
- **Ended.** A resource its program ends is gone; no one shared it. **So `kept` goes on answering
  the account it was kept for**, and its program, which may still hold what was written there, shows
  that to no one else. What it held takes its place, in its order and still its owner's alone.
  Deleting a private page therefore shows no one anything, and neither does bringing it back. Only
  its program registering or moving another resource to that address ends this.
- **One boundary.** `personal_trait::keeping` (`crates/traits/personal`) is the boundary every program
  whose resources go in uses: it keeps each kept resource's one reader in that program's own table
  (`keeper/`, a `Keepers` the program names in its state and declares in `TABLES`), decides whether
  a reader sees a resource (identity-role `Reading::sees`) and filters a listing.
  A program decides who reads its rows from its own state, so a new or an absent program in the
  hierarchy role opens nothing. Rows filed before a program kept them are learned a page an op
  (`learn`, `keepers-learned`); until then the workspace is asked, and where no program fills the
  role a row not learned is read by the chain alone. Each program keeps its address, its `is_alone`
  answer and which of its ops and queries name which resource.

## Its role

The program fills the `hierarchy` role (`hierarchy::ROLE`), as its code states (`Program::FILLS`), so
a founding founds it in that role: chat, pages, task and the sidebar state the role among their
needs (`Program::REQUIRES`). On a network founded without it, the validators' vote gives it
the role by publishing it with that role. Everybody else reaches it by the `hierarchy` trait
(`crates/traits/hierarchy`), never by its id, so another program may take the role with nothing beside it changing:

- A program tells of its own resources (`made`, `ended`, `moved`, `told_all`, `brought_back`), filed as
  that program's own account, as any account's ops do, and asks whom one is `kept` for.
- A screen reads where things stand (`Located`), what levels list (`Beneath`) and what an account sends
  to delete a folder (`Emptying`), and sends what somebody does there: `File` puts a thing or a folder
  somewhere, `Word` makes a folder or words one anew. The sidebar's Workspace is drawn and arranged by these alone,
  and chat's and pages' lists group by them.
- `File` refuses a place where others would come to read what somebody keeps for themselves alone,
  as `FileKept` does, unless it says that they agreed (`shown`), when it is this program's own `File`.

What nobody but this program's own readers asks stays its own: `WholeLevel`, which lists what is over too, and
the folders by their numbers with who changed them last. task tells of a task opened under a parent
with `under` this way and names no maker, since that task opens though it may not go there
(`crates/app/task/README.md`).

A program that keeps resources people place registers each one in the same op that makes it and
ends it in the same op that removes it, then walks what it made before with an op of its own that
registers a page at a time and says at the end that it told all (`told_all`). pages, task and chat do; sketch
registers the boards made since it began to, walks no older ones and never says it told all;
files registers nothing, ends the paths a commit removes and sends `moved` for the paths it moves,
in the commit's step order.

## Looking for something by its folder

A person looks for the room `all` in the folder `engineering` by either word: chat finds it by the first, and
`links_found` (the contract `store::found`) by the second, as `engineering / all`. The workspace keeps no title,
so each program is asked once, for all of its own among what a page found, what it calls them (`link_previews`,
`store::labels::asked_each`), and what has no name there is left out. No kept folder is found, nor what is in
it: another program answers the workspace what everyone may read, so it could not name a private page to its
owner either. Until the names of the folders an earlier build made are read (`by-name-whole`) it is refused,
since a partial answer reads as no such thing.

`trails` answers a breadcrumb in one read, so no reader walks `where` and `folder` a level at a time.

## A program's rename

When the roster renames a program, the kernel calls `renamed(from, to)` and the workspace writes two
rows of `program-name/` (`store::Renamed`) and nothing else, however many entries, registrations and
levels name the program: each stays under the id it is kept by, holds its place, and is read and changed under the program's new id. Its former ids go on naming it.

## Levels kept before the one order

An earlier build kept each level's folders apart from its entries. An upgrade's walk moves those
rows into the one order, 100 a run, every level's folders first and then its entries. Until it ends
every op and query reads a row still kept apart where the walk will put it (`levels.rs`), so a level
reads the same before the walk, during it and after.

Where a child sits is said by its own row in `f/` or `e/`. A network that ran a build knowing only the
one order over rows still kept apart moved, removed and filed again what it could not see there, so an
`l/` row counts only where the child's own row names that holder and position and the one order does
not hold it there already. A folder renamed or described before the walk reaches it names the position
the walk will give it, and its `l/` row counts too. Every other one is read by nothing and dropped by the walk, which also takes
out each entry such a build left in a folder it deleted, as `sweep` does.

## What was over before

A build before `v/` never asked how anything stands. An upgrade's walk ("what is over put away") asks
after everything registered, 30 a run. A program that refuses then holds up no other: its resources
go on until it next tells of them. The build that brought `w/` left there what is over with something under it
that goes on, so a second walk ("what is over put away with all under it") settles each row of `v/` once more. A network that goes back to a build that knows only `o/` shows no row
kept apart in `w/`, and may file and end what is over without knowing it. So the walk empties `w/` and
`v/` as it begins, and puts every registered resource where it belongs by what stands then.

## What sat under a part before

A build before `src/part_of.rs` filed under a message as if it were a thing, and a row from before a program's
rename may name its parent by the former id. No level showed either. An upgrade's walk ("what sat under a part of a
thing put under the thing") reads every entry's parent once more, 100 a run, and puts the entry last under the
thing. Where it may not go there, as under a room for two alone or under what it holds itself, it is Ungrouped.

## Tables

`next` (the next folder's number), `f/` folders, `e/` entries by program and rest of path, `o/` each
level's rows in one order (holder, position, child), `w/` the rows of that order that are over, by
the same key, `v/` each resource that is over by program and rest of path, `l/` the rows a build before that order kept
with a level's folders apart from its entries (holder, 0 for a folder or 1 for an entry, position,
child), `n/` folders by parent and name, `by-name/` each folder everyone reads by its name from each
of its words on, `by-name-whole` how far the walk that fills it has come, `g/` registrations by program and rest of path, `registered`
the last registration number, `u/` Ungrouped by program and rest of path, `p/` each member's
resources by account and newest number, `s/` the programs that register every resource, `k/` each kept folder's owner by folder number, `h/` each program's keep hooks by its id, `t/` the programs that tell by the `hierarchy` trait,
`y/` each account's kept folders, `x/` whom each resource that ended in a kept folder is still kept for, by program and rest of path,
`d/` which end each ended address went with (the rest of the path that end named) and `c/` the places ends took each entry from, first to last, both by program and rest of path, `b/` those places by what held them (holder, position, child),
and `program-name/` which id each renamed program is kept under and runs as.
