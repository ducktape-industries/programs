# files

Every account of the network shares one disk. A path begins at `/`, and a change to one path or to
fifty is one commit, kept whole or not at all, which says who made it, when, why and what it touched.
The network keeps the newest contents of each path and that record for good, never an older version.

Anyone may write a path until its owner guards it, and guarding stops writers, never readers: whoever is
on the network reads every file. What must not be read by all of them doesn't belong here in the clear. A
password or a key goes to secrets, and a person's private files go into a sealed folder (below), which no
agent opens. Code that is reviewed belongs in forge, and a text people edit and comment on together
belongs in pages.

## Lay out a network's shared files

A new network has `/home`, where each account has a folder, and `/shared`, which starts empty but for
what its agents were set up with. Nothing sorts it for you, and a disk where everybody drops things at
the top is soon one nobody looks through. This has worked for people and agents both:

```
/shared/README.md                  one line for each folder here
/shared/launch/                    a folder for each subject, not for each person or kind of file
/shared/launch/README.md           what this is, who keeps it, which file to open first
/shared/launch/prices.csv
/shared/launch/2026-12-28-survey/  what one errand brought in, by its date
/shared/agents/mika/memory.md      what an agent keeps from one conversation to the next
/shared/tools/                     tools every agent has (harness, "## Tool files")
/home/haeun/                       somebody's own things, which everyone can read too
```

- **Look before you make a folder.** `find_by_name` with one word of the subject says whether it has one.
- **Give a file one job and a name that says it.** `prices.csv` beside `prices-2026-11.csv` can be opened
  without asking. `final_v2_new.csv` can't, and neither can one file that is notes, a list and a log.
- **Put the folder in Folders** as you make it, since that is what people browse:
  `{"file_by_path": {"address": "@ducktape-industries/files/shared/launch", "folders": ["Launch"]}}`, sent
  to hierarchy. The entry follows the folder when it is moved.
- **Say whom it is for while you make it.** Whoever writes the first file of a folder owns the folder, so
  one you make for a person is yours until you let them in or hand it over (below).

Ask `homes` for somebody's folder and never build its path from a name: two people may have one name,
and a home stays where it is when its owner is called something else. `/home` and `/shared` themselves
take no write, only what is beneath them does. `/chat` and `/pages` hold what was attached to messages
and put in pages.

## Keep a file

In a conversation, `files_write` with a path, the text and a `message` that says why is the whole of it.
The message is what people read in the history a year later, so "New prices from the December survey"
serves them and "update" does not. Then answer with the file's link (below), which opens it.

Without that tool, or for a picture or anything large, it is two steps:

1. Put the bytes as blobs of kind `chunk`, 1 MiB each and the last one shorter: `blob_put` in a
   conversation, or `ducktape blob put` from a computer (blobs, "## Put something large on the network").
2. Name them in a `commit`. `size` is the file's bytes in all:

   ```json
   {"commit": {"base": null, "message": "New prices from the December survey", "changes": [
     {"put": {"path": "/shared/launch/prices.csv", "exec": false, "meta": [],
              "content": {"chunks": {"size": 28, "chunks": [{"sha256": "e10e71…"}]}}}}
   ]}}
   ```

   It answers the new snapshot's id. Folders above the path are made on the way.

Several files that belong together go in one commit, so nobody ever reads half of them.

## Write over a file

A commit with no `base` writes over nothing and is refused where a file already is. `base` is the snapshot
you read the file at: every read names one, and `last_change` answers one for a path. If somebody changed
the file since, the commit is refused as stale and says who, when and why. Read it again, bring your change
into what stands there now, and send that. Giving a newer base without reading wipes out their work, which
is the one thing the refusal was for.

- **Change the part you mean.** `files_edit` replaces a span and leaves the rest, so nothing is lost that
  you didn't have in front of you.
- **Copy it first if the old version may be wanted.** Older contents are gone after the next write. A copy
  costs nothing, whatever the size: `stat` names the file's id, `spans` with that id names its blobs, and
  a commit puts the same blobs at `/shared/launch/prices-2026-12.csv`.
- **Read a long file by the slice**: a heading, some lines, or a `files_grep` for the word. All of what
  you read stays in front of you for the rest of the conversation.

`changed_since` with the path and the snapshot you read answers whether it still stands, without reading it again.

## Take a file to a computer and back

A command you run on a computer (workspace) reads and writes files as you, so a workbook there is worked on
and brought back without a byte of it passing through your conversation. This is the whole of it, for Python
3.8 or newer. Save it there as `carry.py`:

```python
import json, subprocess, sys, tempfile

FILES, MIB = "ducktape-industries/files", 1 << 20

def ducktape(*words):
    said = subprocess.run(["ducktape", *words], capture_output=True, text=True)
    return json.loads(said.stdout) if said.returncode == 0 else sys.exit(said.stderr)

def take(path, to):
    at, offset, eof = None, 0, False
    with open(to, "wb") as out:
        while not eof:
            read = {"read": {"path": path, "at": at, "offset": offset, "len": MIB}}
            part = ducktape("query", FILES, json.dumps(read))["reply"]["contents"]
            offset += out.write(bytes.fromhex(part["bytes"]))
            at, eof = part["snapshot"], part["eof"]
    print(at["sha256"])

def put(source, path, message, base=None):
    size, chunks = 0, []
    with open(source, "rb") as whole:
        while part := whole.read(MIB):
            with tempfile.NamedTemporaryFile() as chunk:
                chunk.write(part)
                chunk.flush()
                chunks.append(ducktape("blob", "put", "chunk", chunk.name)["in_network_call"])
            size += len(part)
    file = {"path": path, "exec": False, "meta": [], "content": {"chunks": {"size": size, "chunks": chunks}}}
    commit = {"base": base and {"sha256": base}, "message": message, "changes": [{"put": file}]}
    print(ducktape("call", FILES, json.dumps({"commit": commit})))

{"take": take, "put": put}[sys.argv[1]](*sys.argv[2:])
```

`python3 carry.py take /shared/launch/prices.xlsx prices.xlsx` brings one and prints the snapshot it read.
`python3 carry.py put prices.xlsx /shared/launch/prices.xlsx "New prices from the December survey" <that snapshot>`
puts it back, and is refused where somebody changed the file in between. Leave the snapshot out for a file
that is new. What it puts is a plain file, with no `meta`.

## Say who may write a folder

It is quickest as the folder is made: `files_write` and `files_set_list` take `write`, with the accounts
let in, and answer which paths beneath keep a list of their own. By ops:

1. `{"guard": {"path": "/shared/launch"}}`, by its owner. From then on they alone write there and in
   everything beneath it.
2. `{"guard_key": {"path": "/shared/launch"}}` answers the key ownership knows the folder by.
3. Ownership's `amend_item` with that key lets somebody in or takes them out and leaves the rest as they are:

   ```json
   {"amend_item": {"program": "ducktape-industries/files", "key": "677561726465642f2f7368617265642f6c61756e63680000",
                   "name": "launch", "add": [{"account": 18}], "remove": [], "like": null}}
   ```

   Its `transfer` hands the folder to somebody else for good.

A path beneath that keeps a guard of its own is not reached by any of this. `guarded_beneath` names
those, so read it before you tell a person that somebody can no longer write there. And say what a guard
is: it keeps nobody from reading.

## Keep something only some people can read

A sealed folder is encrypted on its readers' own devices. An agent has no such device, so it can neither
make one, read one nor write one, and a person does it. Say first that it is for good: a folder can't be
unsealed, and what is in it is out of your sight too. Then send the link of the folder it is to stand in, such
as `duck://example-0a1b2c3d/@ducktape-industries/files/shared/board`, with what to press there:

1. **New folder**: its name, and under **Who can edit it** choose **Me and…** with whoever is to open it. It has
   to be empty and have a list of its own, or the next button isn't there.
2. On the new folder's page **Seal folder**: that list for who can read it, who can recover it and who sees who
   opened what, then **Seal for good**.
3. **Upload files**, from their own device. What stood in the open until then, you take away once theirs is in
   (`files_remove`). It was on every node, so say that sealing is for what comes next.

The program `ducktape-sealed` does the same in a terminal (`ducktape-sealed encrypt-folder`), and
`ducktape-sealed list` opens a person's own encrypted folder.

Everyone still sees that the folder is there, who wrote in it and when, how large its files are, and the
message of each commit. When a sealed folder doesn't open on a new device, ask the person for a device, theirs
or another reader's, that still opens it: that one lets the new one in. With none left, nobody can bring the
contents back. The folder's page then offers to keep it as it is and start another, or to delete it.

## Find something

| what you know | ask |
|---|---|
| a word of its name | `find_by_name`, or `links_found` in the shape every program answers |
| words in it | `files_grep` in a conversation, else `grep_files` for the files and `grep_any` for the lines; `links_inside` looks through every text file at once where they are few |
| its kind | `files_find` with `extension`, or `find_by_extension`: the newest first |
| the folder | `listing` |
| that it changed lately | `commits` for what people and agents did, `last_change` for one path |

A page of a search may be empty and still have `next`: it stops after reading 1 MiB. "Not found" is true
only once `next` is null. To be woken when a file changes, have a task of yours wait on its link (task's
`await`) and don't look again and again.

## Clear up

`files_remove`, or `remove` in a commit with a `base`, takes a file or a whole folder away at once, and
nothing brings it back. So look at who made it and at what links to it first, and remove by the exact path.
What a run or an errand left behind goes when nothing links to it any more.

`move` keeps the owner and the guard. Links to the old path stop opening, unless a symlink stays there:
`{"symlink": {"path": "/shared/spring", "target": "/shared/launch"}}`. People make one in Files with Make a
link, in the menu of a file's or a folder's row. A folder with guards beneath it moves in a commit of its own,
and what goes into it comes in the next.

When disks fill up, the contents of files can lie somewhere else than on every validator (blobs, "## Keep
large contents off the validators' disks"). `set_file_limit` caps what one new file may hold.

## Draw on a canvas

A file whose name ends in `.grida` is a canvas, a design document people draw and look at in Canvas. That is
an app a network adds, and a new one has none: where programs' `program` answers null for
`ducktape-industries/canvas`, nobody sees or draws one until somebody adds it, so send them
`duck://example-0a1b2c3d/@ducktape-industries/updates/ducktape-industries/canvas`. An agent draws with that
program too: its `draw` puts a button under a card or words in a box, its `look` says what stands on a canvas,
and its guide goes through both. The file is one of Grida's own and no text, so never write or edit it here.
For a quick sketch or a diagram people move around together, sketch is the better place, an app to add just
the same.

## Show a file to somebody with no account

A link shows one file to whoever holds it, until a day its maker chooses: identity's guide,
`## Show one thing to somebody with no account`, has the steps and what to tell the person first. Any file here can be
shown so, by anyone who has an account here, and on a network that answers its own alone by the validators' vote. `kind`
is `file` and `id` its path from the root, such as `/shared/launch/plan.pdf`. The link names the file and none of the
folders above it (`…/files/plan.pdf?access=…`).

The reader gets the file's name and what is in it at that moment, so somebody who writes over the file changes what the
link shows; for one that stays as it is, keep a copy and open that. Moved, renamed or removed, the file is shown to nobody
until one stands at that path again. A folder, a symlink and anything in a sealed folder can't be shown so: zip a folder,
and let somebody who opens the sealed one put the file elsewhere.

## Links

- `duck://example-0a1b2c3d/@ducktape-industries/files`: the places files starts from, with the reader's
  own home and `/shared`.
- `duck://example-0a1b2c3d/@ducktape-industries/files/shared/launch`: a folder. Better than a list of what
  is in it, since it stays true.
- `duck://example-0a1b2c3d/@ducktape-industries/files/shared/launch/plan.md`: a file, drawn as what it is.
  A `.md` file reads as a document, an `.html` file as its page, a picture as itself. Send it whenever you
  made or changed a file for somebody. In a message it shows as a card.
- `duck://example-0a1b2c3d/@ducktape-industries/files/shared/launch/plan.md/public-link`: the file, with the
  window open where a link for people with no account is made, copied and ended. Send it to whoever asked for
  such a link, since only they can copy it. A file that is itself called `public-link` opens as any other, but
  for one at the top of a zip.
- `duck://example-0a1b2c3d/@ducktape-industries/files/shared/site.zip/index.html`: a page inside a zip.
- `duck://example-0a1b2c3d/@ducktape-industries/canvas`: every canvas on the network, the newest first.
- `duck://example-0a1b2c3d/@ducktape-industries/canvas/shared/design/signup.grida`: one canvas, opened to
  look at, and on a computer to go on to editing. With a frame's id after it, `…/signup.grida/phone`, it opens
  at that frame, which is how to ask about one screen.

In each part of the path anything but the letters a to z, digits and `-` `.` `_` `~` is written as `%XX`:
`/shared/launch/plan b.md` ends in `plan%20b.md`. A link to a path where nothing stands opens
the app and says that nothing is there, so send the link after the commit answered.

# Inside files

## The tree

A replicated filesystem as a program: a commit edits one tree of directories, files and symlinks and names the
result by a snapshot; each tree records, beside every entry, the account number that first made it with `Put`,
`Mkdir` or `Symlink` (and the directories that write made); a move carries it with the entry and a remove
drops it. A folder's entries stand in name order in pages of at most about 16 KiB (`folder.rs`, `page.rs`): a
narrow folder is one `tree` blob, and a wider one a `tree-index` blob that names its pages by the first name
in each, of as many levels as they take. A read, a listing from its cursor and a change each read the pages on
the way to their names, and a commit writes those alone again, so what a folder costs grows with its levels
and not with how many files stand in it. A page past its size is cut and one left nearly empty joins the one
beside it, so a folder that is narrow again is one `tree` blob again.

A folder that a build from before pages kept in one blob, however wide, is read as it stands and cut into
pages when it is next written; such a build, set back for a while, refuses a folder of pages (`the blob is a
tree-index`) and changes nothing in it.

## What stands now

A node that keeps a question up to date asks it again once a block writes a row the question read, and the
head is one row that every commit writes. So what stands at each path now has rows of its own (`src/now.rs`):
`stands/` says of a path what it is, who made it and since which commit, `folder/` which tree a folder has. A
question about what is at a path goes down that path by them, so a commit elsewhere moves nothing it read. One
that needs no more of a folder than that it is there, or whose it is, leaves `folder/` unread, which moves with
all beneath the folder. A commit writes the rows of each path it named or made and the tree of each folder it
wrote. A folder it moved has its own row say so (`Landed`), and a question about anything in it goes on down
that folder's tree until what it holds has rows at the new path (Moving a folder). A row older than one above it
says nothing, since its folder went or was made there again: it stays until the lines of what stood there are
let go (Letting go), or until the rows of a folder that moved away have followed it.

What names the newest snapshot still begins at the head and is asked again at every commit: `Head`, `Stat`,
`List` and `Read` with no snapshot, `FindByExtension`, `Find` and the greps. So is a question about `/` itself,
which every commit changes. Whoever keeps an answer up to date asks a question that names none (Reads), or, as
a program, the files trait's `Stands`: what is at a path, and the newest snapshot in which anything on the way
to it changed, links and where they lead among it. `Stat`, `List` and `Read` answer at that snapshot until the
path changes again. `src/tests/waking.rs` holds the questions it lists to rows that no commit elsewhere
moves, and a new question about a path joins them.

## Who writes a path

Who writes a path is its guard's ownership policy to say (`Guard`, below), and on a network where a program
fills the access role that program's too, with the path as the key: files answers a path's owner, its creator
(What stands now), and for a home folder the account it is recorded to (`home/`).

## Homes

`Homes { accounts }` answers each account's home, which is what a client asks for the path: `/home/<name>`
with the name the account goes by when the folder is made, or `/home/<name>-<number>` where that plain folder
is there already or its name ends in another account's number. So no name an account takes reaches a home that
is not its own, and a folder put under a plain name before its account was made is nobody's home. The home is
recorded when the account first writes in it or guards it, or when somebody else makes the folder and it can
be one account's alone (the number says whose, or only one account of this network, not revoked, has that
name), and is never read from a name again: a rename keeps it, and whoever takes the name later gets a folder
of their own. A home not recorded yet can still go to another account of that name which writes in it first,
so ask again after writing in one for somebody else.

Homes made before files recorded them are recorded by the first commit after, each to the account its guard's
record names, else to the only such account with its name.

## What a commit does and tells

`Put`, `Mkdir` and `Symlink` write their path, `Remove` deletes it, and `Move` writes both ends and moves the
lists at and below the old path to the new one (`access_role::Op::Move`). All but `Remove` make the
folders above their path that are not there, as the account that commits. Each commit is announced at the
subscriptions role once, at the own duck:// path of every path it names, those that are there to open after it
first (kind `changed`, settling, by its author, event `borsh(SnapshotRow)`); a subscriber's refusal never
fails the commit. What only some may read is announced to them (`AnnounceTo`): a write in a folder sealed to a
group, to those who read the folder. An update inside a personal folder is announced to no one. A commit that
leaves nothing of its own to open is told to its subscribers and is no one's newest act there (`AnnounceTo`
with no readers): one that only removes, one that makes or closes a personal folder, where an account's own
apps keep its settings, or one of files put for a message (`PUT_FOR`, `source.message` in a file's meta: the
message's id), since the message says what was done, to those who read it.

`LinkEnds { paths, page }` says what ends a wait on a path (the link_ends contract, `store::ends`): `Comes` at
every one but one in a sealed personal folder. A watch kept from before is told each commit as it always was
(`deliver ++ borsh(SnapshotRow)`) until its program drops it with `DropWatch`, once it is subscribed: no walk
of an upgrade drops one, since its program may be updated later. A files that tells watches alone has no
`DropWatch`, so a program that sends it is updated after files and never stops the only telling there is.

## Guards

A write is allowed by the ownership policy of the nearest guard at or above the path (a `files.path` row,
which the path's owner makes with `Guard` and which starts on their default policy, "Only me" where they set
none), and with none by any account. A guard asked for again, or dropped again, is as it was: a second device
may ask for what the first did. A program or a screen that knows files by its trait alone guards a path in
its commit (`files_trait::Change::Keep`), makes no snapshot where that is all the commit holds, and finds the
key by `files_trait::item`, which is this one on whatever program keeps the tree. A screen that holds the key
alone, as a policy's page does, asks by the trait `resource` what it is (`Describe` of `What::Item`) and is told the path and the link
that opens it. `GuardKey { path }` names the guard that decides a path and its key in
ownership, `guarded/<path>` and two zero bytes: `Rule` of that item answers who writes there, and
`Relink` with it puts the path under another policy of its owner's. A guard on a folder does not reach the
paths beneath it that keep one of their own, which `GuardedBeneath { path, page }` names. On a network whose
files keep a root for a program (`Root`, as a founding gives chat and pages), what an account puts beneath it,
such as a file beneath a chat message (`/chat/<channel>/<message>/…`) or a picture in a page
(`/pages/<page>/<number>/…`), is guarded for its creator as it is written, as the message or the page reads it
where it stands.

A file is put there for a message that may go again without its creator, so its meta may name the program that
takes it out (`TAKEN_OUT_BY`, `source.taken-out-by`): that program writes it too, by one policy of the
creator's for all they put so, which files has ownership record as it writes the guard (`Record`), in place of
the creator's default policy. A name no program can have, and one on a file elsewhere, lets nobody in. The
folders a put makes on the way are kept to no one, since others' files go beneath them. Where a program fills
the access role, the nearest list there must admit the writer too: the path's owner sets one with
`access_role::Op::SetList` (`program::Ownership`: `Owner`, its creator alone; `Listed`, its creator and the
parties listed, each a `Party::Account` by number or a `Party::Program` by id; `Anyone`), none admits anyone
but on what an account put beneath a program's root, its creator's and the program's its meta names to take it
out, and the owner of a folder above a path may also remove it.

With no program in that role those lists decide nothing. An account matches a policy or a list by its number; a
program matches when the write is its message (`Origin::Program`), whatever account it acts as, so one naming
harness allows every agent's write through harness. A commit by an account at the namespace roots themselves,
`/home`, `/shared` and each `/home/<name>`, is refused; the chain's own writes are never checked. Either only
controls writing: every member holds every file.

A commit asks no more of the guards for many files than for a few (`src/guards.rs`): it looks up each folder above
its paths once, rewrites the guard that decides them once, and finds out which of its paths have a guard below them in
one read of the table for each stretch between two guards.

`Tool(SetList)`, which `files_set_list` sends and `files_write` with `write` runs beside its commit, sets both in
one act (`src/tool_answer/lists.rs`): it guards the path, has ownership keep the list as a policy of the path's owner's
(`LetWrite`), and where the access role is filled sends its program the same list whole (`SetList`), the owner named
in it. A change (`add`, `remove`) is worked out from the policy as it stands, so both always hold one list. Only
the path's owner sets it or takes it away: whose its guard is by ownership where it keeps one, else whoever `Owner`
answers, and nobody where nothing is there, since the access role's program may still hold a list for it. ownership
and the access program see files as the sender, so files says so itself before it sends either anything. Both
hear it once files' own run ends, since the guard it made is on record only then, and a refusal of either
refuses the whole act: no file is left written with its list unset. A write whose list is not the writer's to
set is refused before anything is written, with the list alone written out for the owner to sign.

## Bytes and what holds them

A file's bytes are `chunk` blobs of at most `CHUNK_SIZE` (1 MiB), put through the node's blob upload (a view's
`op.put`) and held by the network before one commit names them: no transaction carries a file's bytes; trees,
files and snapshots are blobs too, each held on the lines of the path it was first put at (they begin with `n`
and the path's segments, each a u32 BE length then its bytes; a node's own line ends there with `0x00`, a page
under a folder's index is held on the folder's line start, four zero bytes, its height and its first name with
that name's length, and the snapshot's is `s`), so a folder or a page written again lets its old version go, and
a move leaves all it moves on the lines it is on (Moving a folder). Each file also attaches its content chunks by
id to its lines: their start, four zero bytes (an empty segment, which paths forbid), then the encoded blob id.
Repeated chunks share a line.

A commit takes a temporary `c`-prefixed hold on each chunk before it looks at its kind and length, and before any path
is released: only a chunk nobody holds yet is asked for at the blobs program, and once. Once the commit has
installed its final path holds, it releases temporary custody in the same atomic execution. No content payload
is copied or rehashed. files says that no block of its reads a chunk (`blob_unread`), so where the network
lists a storage (the blobs program) chunks move there, validators let go of theirs and a query still reads
them; every other object stays with the validators. So a program reads what a file holds by a query or through
`$reads`: an op that asks `Read`, `Grep`, `GrepAny`, `GrepFiles`, `LinkPreview`, `PersonalContents` or a `Tool` that shows a file's text itself
(`Query::reads_contents`) is refused `wrong_state` from then on, and one that asks `Stat`, `List` or `Spans`
is answered as ever. A program reads this way before there is a storage too, since one whose op asks them
itself keeps the network from listing its first (the blobs program's `Readers`):
`files_trait::read_all` is an op's read of a whole file, and `read_here` a query's; a query that knows the file
by its id reads a long one by `bytes`, from the chunks themselves. One answer by the trait, as
one to whoever holds a file's link, carries `files_trait::PART` of it at most, so that files holds no more of a
file at once however long it is. `read_here` asks for one part after the other. An op asks for all of them at once
and opens them once the last is in, and one that reads several files asks for each with `asked_whole` and opens
none before all are: a run is kept whole each time it waits (`program::Unopened`).

What leaves a path lets go of that path's holds (Letting go, below), not another path, program or upload
bundle's custody; existing upload bundles are not retired by Files. files keeps the newest contents of each
path and, for good, the record of every commit: nothing holds an earlier version, so whoever wants one puts it
at a path of its own before writing over it.

## The record of commits

Its state keeps the head, the history, which of its commits are read as somebody's work (`commits/`,
`src/commits.rs`: all but those that make, write or close a personal folder, so the history a person opens is
`Commits` and never `History`), a snapshot's place in the history, and for each commit the paths it changed
(`changed/`: each path it names and their ancestors), the paths it names (`touched/`) and its own diff
(`diff/<seq>`). A commit on a base is stale when a path it touches changed since, or a folder above that path
was itself written since, read from those rows with no tree read; a base older than the first commit that
wrote them is stale. A stale refusal on a base files records names the newest commit since that base that
changed the path or wrote a folder above it: its snapshot, sequence, author, block and message, read from
those rows and never from old file bytes. A commit with no base that finds the path already there, and a
commit on a base older than the records, are refused naming no commit. The files trait's `Records` answers
when each of many paths last changed from the same rows, so that another program's list of files can begin
with the newest, and who made what stands there, so that its maker can be asked about it. A path that changed
last before there were records has no time.

## After an upgrade

An upgrade walks the head, for the objects put before files held them there (`hold.rs`), a folder a run in
path order, and puts each file object in it on their lines, again where code that held no line ran in between;
it commits nothing, and the place it reached is kept in `moves/`. `CarryOn` (any account, or a node an account
claimed) is the next page of what an upgrade began (`crates/sdk/moves`); nobody has to send it. A file whose
object or a chunk the network no longer holds is held as far as it reads, and the walk goes on past it.

Another gives the entries older than `stands/` and `folder/` theirs, 100 a run in path order, those of sealed
folders too. Until it is through, which `stands-whole` says, what stands now is read from the head's tree.

## Found by kind and by name

Every commit also keeps, for each entry of the head (a file, a folder, a symlink), the commit that created it
and its extension (the text after a file name's last dot, never its first character), a row an entry
(`extension-of/`, `src/extensions.rs`), and two indexes beside it: the files of each extension, and the words
of each name (below). An entry's rows are kept under the path its lines spell (`src/places.rs`), which no move
changes, and a question asks where that entry stands now. What is new at a path is dated to the commit that put
it there, the folders made on the way too; a put over a file keeps the date (one the walk below has not reached
yet is left for the walk to date), and so does a move, in which a name may gain an extension or lose one. An
entry no row dates, since it is older than the rows, stands as the oldest. What a remove, a symlink or a put
takes from a path is answered no more and its rows go with its lines. `FindByExtension { extension, page }`
answers a page of that index, the files of one extension newest created first (files created before files
recorded its commits last, by the paths they were first put at), leaving out paths in a sealed folder the reader
may not read; it reads the head only, and it and `WithExtension` refuse until the files that predate the index
are all in it.

An upgrade's walk gives the entries older than these rows theirs: first a tour of the head in path order, 100
rows a run (`ROWS_A_RUN`, `src/tour.rs`), which enters no sealed folder and which a folder moved from ahead of
it to behind takes back to that folder; then the recorded commits, oldest first up to the walk's start, dating
every entry at or beneath a path a commit added to that commit, the newest such commit winning, no more than
25 entries a run (`ENTRIES_A_RUN`, `src/extensions.rs`). One commit can add a whole tree, so a run may end
inside one, and `dated-to` keeps the path and the entry it reached. A network founded with these rows has
nothing to fill. A file moved inside a folder before the walk is dated to the move, and one moved while the
walk goes on keeps the date it had by then. `FindByName { text, under, page }` answers the entries at or below
a folder whose own name holds each word typed, by any part of it, and reads no tree to find them
(`src/names.rs`).

`named/` holds a row for each word of each name (`crates/lib/text/words` cuts them as every search here does: a run
of letters and digits is one word, a script written without spaces goes a pair of letters at a time) with the
entry's depth, its date and what its rows are kept under, so the entries of one word stand nearest the top first
and newest first.
`named-by-path/` holds the same without the date, so those of one word at one depth stand by path and a
folder's stand together: a search under a folder goes from each to the next one there, and costs by what the
folder holds and how many words fit, never by how many entries elsewhere bear the same name. It answers those
equally near in the order of their paths, as the folder lists them. While a folder that moved to, over or from
below the one it searches is still followed by its rows, it goes through `named/` instead and leaves out what is
elsewhere. `within-a-word/` holds, for each word some
name has, what is left of it from each letter after the first on, so `shot` leads to `screenshot`: written
once a word and not once a file, when the first name comes to hold it, and gone with the last. A word's go together, so
the first of them says whether they are there.

A word of more than 40 letters, or one where letters and digits take turns more than three times, is an id or
a hash: nobody types the middle of one, so it is found by how it begins alone. A search walks the words that
start with the longest piece typed, then those that hold it further in, 20 together, and asks of each entry it
meets that its name holds all that was typed, that it stands in the head and that the reader may see it. An
entry several words lead to comes once, at the first. A page ends at its limit or once it has spent what a
page may (`store::Budget`, at the prices of `budget.rs`: each row sought and letter read, and of an entry
shown the folders above it, what was asked to tell whether the reader sees it and the pages of folders read),
so it may hold few hits and still go on. Names below a sealed folder are ids and are in no index; the folder's
own name is, for those who may see it.

An upgrade fills the index by a tour of its own like the one above (`names-walk` keeps how far it came), which
also gives an entry without a row its row, undated: dates only order the hits, so it replays no history. Where
an earlier build filled it without `named-by-path/`, a second walk writes that from `named/`, as many rows a
run, and `named-by-path-whole` says it is through. Until the walk a search rests on is, `FindByName` refuses,
since what it left out would read as not being there: one under a folder rests on both, one of everything on
the first alone. `LinksFound` answers the same hits as links with the words to show for each (`store::found`),
for a reader who looks through every program at once: a search of everything.

What a file says has no index: the words of every text would be more rows on every validator than the files
themselves. `LinksInside` (`src/inside.rs`, the same contract) reads them as it is asked: each text file the reader
sees, line by line, and answers the first line that has every word of a text. A file is text by its name, else by how it
begins. Where they hold more than one question reads (`store::found::READ_THROUGH`), or are more than it has fuel to open, it reads none, since what stands
first in the order of paths is no answer to anything, and says how to look a part at a time; a file that alone is a
quarter of that is named and left out.

## In a list

A sidebar keeps lines of files and asks files of them (the contract `store::things`, `things.rs`). A web
page's `<title>` is read from its contents, so an op that needs this answer isn't refused but gets the
file's name. What stood at a path and is gone leaves every list: nothing stands there, and a commit named the
path or a folder above it. Of a path no commit named files says nothing, so a line made a moment before its
file lands stands. A sealed folder keeps its line for those who can't read it too, and below one a path is
called by its last step, whether or not anything stands there.

## Reads

Reads (stat, list, read, find, grep) take the head or any snapshot it minted, and an object a newer commit let
go answers `not_found`, pruned on this node. Stat, list and read at an older snapshot answer what stands now,
whose objects stay held, where no commit since changed anything on the way, links and where they lead among it
(the `changed/` and `touched/` rows a base is checked by). `ChangedSince { path, snapshot }` answers by those
same rows the newest commit after a snapshot that changed the path, something below it or a folder above it,
or null: how anyone who read a path knows whether what it read still stands (a put of the same bytes counts,
and no link is followed). `LastChange { path }` answers the commit since which a path stands as it does, the oldest
recorded one when no recorded commit changed it: a base for a commit to that path, and an answer no commit
elsewhere moves. A read follows symlinks: a target is absolute or relative to the link's folder, and a path
follows at most 40 links, so a loop is refused.

Stat, list and read answer what a path reaches, at its real path; a link that reaches nothing stats as itself
and reads as `not_found`. A grep page (`Grep`, `GrepAny`) ends at its limit of hits, inside a file if need be;
`GrepFiles` answers each file holding a hit once, read no further than its first, or with `count` its number
of hits, a page holding its limit of files. All the patterns of a grep are sought in one pass over a line, so
a page costs what it read and not how many were asked. It ends once it has read 1 MiB, or sooner once the
files and folders it opened and the lines it sought in have spent what a page may (`store::Budget`, at the
prices of `budget.rs`), so it is answered within the fuel a network is founded with, however small the files.
Two pages of `List`, `Find` or a grep are of one walk when they ask the same of the same path or prefix,
whichever snapshot each reads: the cursor is the last path the page before it reached, the newest snapshot is
read where the ask names none, and each answer names the one it read.

So a commit between two pages ends no walk: what it adds past that path is met, what it adds before it is not,
and a file a grep stopped inside that holds other contents by then is read again from its start. A find or
grep begins in each folder at the name its prefix or its cursor gives and ends past the last that could match,
so a page of one passes over nothing the pages before it answered. A prefix whose folders run through a link
is read where they lead, its last part kept as written (so a trailing `/` follows a link it names), and a walk
lists a link it meets without following it, so a folder moved with a link left at its old path keeps its old
links working; a diff folds the recorded `diff/` rows, where a removed or moved folder is one entry; `Diff`
reads every commit between its two snapshots at once and `Changes` a page of them, in the order that leads
from one to the other. `LastChanges { paths }` answers the id of each path's `LastChange`, so whoever keeps
what a folder held (files-sealed's search index) asks again only for the folders whose id moved.

A question for many paths (`Entries`) looks up each folder above them once and reads no tree. What a screen
keeps up to date it asks as rows (`Entries` for paths, `Folder` for a folder by name, `Listing` for it with
its folders first, as a person reads one, `WithExtension` for a kind of file): they name no snapshot and no
tree, so a commit elsewhere moves none of them (What stands now), and a folder's page goes on by name whatever
was committed since the page before it. A file's bytes are read by `Spans`, which says which blobs hold the range asked, so a reader counts no
chunks. `LinkContents { path, offset, len }` says the same of a link path (the link_contents contract,
`store::contents`), so whoever opens a link reads what it names without knowing files. The blob a file's id
names is a `FileObj` (kind `file`), which `ducktape blob read` decodes with no query, so its form is wire and
only grows by a kind beside it.

## The files_* tools

files answers the files_* agent tools itself. Their tool files are `crates/app/files/tools/*.toml`
(`tool_answer::FILES`, its `Program::TOOL_FILES`): they come with its code, so harness offers them to every agent and
follows them as they change, with no word of files in harness.

- `Query::Tool(ToolQuery)`: list, read, find, grep, history and diff, with the tool's arguments as text (a
  snapshot as 64 hex digits, a page's `next` as `cursor`). `Reply::Tool { json, found_nothing }` is the JSON text
  the tool shows, and whether a search found nothing at all: grep's tool file hands that on as `elsewhere`, and
  harness then names the other programs a word may be kept by, which files does not know.
- `Op::Tool(ToolOp)`: write, edit, set_list, remove and move, each one act as whoever sends it, answering
  `ToolSaid { json }`. A write carries its text, and files puts the blobs itself, on the lines its commit lets go
  of.
- **An edit is two steps.** No block reads what a file holds, so the tool file reads the file first and hands the
  bytes to the op as `held`. What a query outside a block answers comes from one computer and nothing vouches for
  it, so the op tells by the ids of the file's blobs whether `held` is what the path holds as it runs. If not, it
  is refused as stale and nothing is written.
- **What another account left takes a base.** Written over, removed or moved without one, it is refused, and the
  refusal names the snapshot to read first (`src/tool_answer/writes.rs`). files' own `Commit` takes a base for each of
  these always; the tools give the newest for what is the sender's own. Over a folder `files_write` writes nothing
  at all, with a base or without: files' own `Put` would take the place of everything in it.
- **A page is twenty unless a `limit` says otherwise.** That is the tools' default (`tool_answers::LISTED`), not a
  bound on files' queries, whose page with no limit means every row.
- **A long text is cut to what a model can read.** A file over 4096 bytes asked for with no slice answers its
  outline, and `whole` reads it whole. Some lines, or the section under a heading, answer under 4096 bytes of
  JSON (`crates/lib/agents/text-reads`, which forge's `forge_read` shares): a clipped slice says `slice_bytes` for the
  text asked for, `line_bytes` for its last shown line, and `next_offset`, where a read by `offset` and `length`
  goes on, at the snapshot the answer names. The cut falls between two characters.
- **`files_history` of a path answers null where files recorded no change of it**, since its `LastChange` then
  names the oldest commit it can vouch for, which changed something else.
- **A list says what it does not do.** It answers the paths beneath that keep one of their own (`unchanged`), the
  folder around a file that stays open to everyone (`still_open`), whom it was to take off and does not name
  (`not_listed`), and that everybody reads (`read_by`): a small model asked for a note nobody else may read wrote
  it where everyone does and said only its person could. So `private` stands among the writers as the choice such
  a request looks for, and taking it writes nothing and answers where such a thing is kept.

Whoever sends an op for somebody asks first what it would leave, by the files trait's `Leaves`: each path, past
any link, with the text where the op carries it and else the blobs it names. harness asks it before an agent's
write, so that no agent writes itself settings that stop it. `ReadsContents` says of a query whether an op may
only ask it through `$reads`.

## Its view

`files-view` browses it: a folder at the head, a file by the blobs its `Spans` name (which never change; its
first 64 KiB, or all of it where it draws as a picture or a `.schema` record, read once while its content
stays the same), a picture as wide as it is, or as its page where that is less, and zoomed by buttons or a
pinch, a file's text (a `.md` file drawn as its document by the SDK's `markdown`, its relative links opening
the files they name and its `mermaid` and `json-render` blocks drawn by `fence-view` as the diagram and the
screen they write; an `.html` or `.htm` file drawn as its page, an artifact the host opens at once, which on a
desk has all the room under the file's head and scrolls by itself, a `.schema` record drawn by the SDK's
`schema-view` as its parts, variants and fields, a field's type opening beneath it when pressed, and a
`.spec.json` file drawn by the SDK's `json-render` as the screen it describes, its state kept per path and any
op it asks sent as the reader once they approve it (the ops settled kept on this device per reader), each with
Preview and Code to show what it is written as, a page's code whole however long it is; a page inside a zip,
of which files knows the zip alone, by its link, for the host to open), the history, who writes a path (the
policy of its nearest guard, `Guarded`), and the writes the reader may make there (a new folder or a new text
file, an edit, a link to a file or a folder, a copy of a file, a rename or move, a removal), each one commit
with a message, and where none is given the message says what the change does (`Change::says`, which the
files_* tools use too, so History reads as words whoever wrote). A link reads as one in every list, and as
broken where it reaches nothing. A file's page says who changed it last and when (`LastChange`). A new folder
or file may be narrowed to the writers its maker names: files-view sends its guard with the commit in one
bulk, so the path is never there without it.

A pane is titled by the name of what it shows (`words::called`), as the program calls it to whoever keeps a
list (`LinkThings`, "In a list"), so a place, a folder or a file is called the same in its strip and in the
sidebar, save an `.html` page, which a list calls by its `<title>`; its whole path stands in the trail over
it. What a pane shows of a sealed folder is told the app as far as the seal alone (`in_the_open`), so no name
in it reaches a list.

## What a commit or a question may cost

A commit costs what it changes and a question what it lists, however many commits came before and
however many files stand in other folders. `src/tests/growth.rs` counts the host work of both on a
small tree and on ones grown each way, and fails where one did more. A new change or query joins its
list.

A folder is one change whatever it holds, to remove as to move: the rest goes a page a call afterwards (Letting
go, Moving a folder). Two things are done for each in the commit itself. A remove or a move takes every guard at
or beneath its path along, since each one's policy must admit it. And a commit that names many paths does each of
them in its one block, since they change together or not at all: 460 drawings put at once took files 0.35 s and
the block they were in 1.8 s on a live network. Who doesn't need them to change together sends them in several.

## The limit on a new file

Every op that writes a file (`Commit`, `SealedCommit`, `PublishPersonal`) runs the one commit in `commit.rs`, which
refuses the whole as `capacity` where a `Put` is over `SetFileLimit`'s number, a sealed file by the size it is stored
at. A changed `exec` and a sealed folder's rewrap put the same chunks at the same path, which is no new file; the same
chunks at another path are. A program that keeps files through files meets the refusal too: a compute run whose log
or out holds a larger file ends saying they were not kept, or only in part.

## Letting go

A commit that removes or replaces a file or a folder takes it out of the tree at once,
and the lines it lets go of do not grow with what the folder holds: at most 64 of what its changes
took out, a file's chunks before the file, what is in a folder before the folder, and each page of
a wide folder as the walk passes it. Where more
is left it keeps a `leaving/` row under the lines still held: the path, the node that was there,
which its own line holds to the end, and where the walk of it goes on. It books `SweepRemoved` a
block later, and each such call lets go of 64 lines more and books the next while a row is left.
`sweeping` holds the height booked, zero where none is, so one chain runs whatever commits land meanwhile. 64 comes
from the slowest removal seen on a live network, a folder whose rows the node had to read from
disk: about 12 ms a line, so a page of them fits in a block of a second. A call takes the row last
in order, so a folder removed above one still being let go waits for it. Any account, or a node an account claimed, may send
`SweepRemoved`: it goes on by itself, and one sent by hand starts it again where a booked call was
refused.

What is let go is never what the head reads, because no two nodes share lines. A node put at a
path while the lines first made for it are in use is held on lines of its own: the path's, then `0xfe` and a
number given once (`sweeping` holds the last), which `on-lines/` names for as long as the node stands there.
Lines are in use while a `leaving/` row names them or a node is on them still, moved away or being let go
(`TheNode` in `kept-lines/`, and `moved-to/` says where it went). All that was put in
a folder is on lines that begin with the folder's, so letting go of these would take along what moved out of it
or is itself still being let go. Where there is any, the folder's own lines stay in `kept-lines/`
(`WhatIsBeneath`) and go with the last of it.

The rows by which a search finds what the node held stay until the walk reaches each entry. By then a folder
above the node may be gone too, and with it the row that said where that one stood. So beside its `leaving/` row
the commit says in `moved-to/` that the node is `Out` of the tree, whether or not it ever moved: the way up from
such an entry ends there, and it stands nowhere. What the commit lets go of itself needs no such row, since all
above the node still stands then.

Only a files build from before `leaving/`, set back for a while, could write on lines a row names.
`sweeping` also holds the newest commit seen while a row is left, so a commit or a
call that finds a newer one drops each row whose path was changed since, letting go of nothing on
it, and the next call is booked again if the one booked never ran. What such a row still named
stays: blobs held for nothing, until what stands at that path is next removed and its own line lets go of
them all at once, and index rows that no query answers. A build from before `on-lines/` marked the lines it set
apart with a `0xff` for each row that named the path's, and kept how many in `lined-again/`: this one reads such
lines and lets them go, and makes none. That build, set back, refuses every commit and every call, because it
can't read `sweeping` with a number at its end.

The rows an entry is found by go with its lines, so a row alone does not say its entry is there.
`FindByExtension`, `WithExtension` and `FindByName` ask what stands now, and leave out a row whose entry doesn't.

## Moving a folder

A commit moves a folder in one step: it writes the folder it came from and the one it landed in, and does the
same work for 300 files in it as for 900 (`src/tests/letting_go.rs`). What is kept by path, and so would have to
be written for each entry, is settled in three ways.

- **The lines stay** (`src/lines.rs`). The moved node is on the lines it was first put on, and so is all it holds,
  whose lines are found through the folder's. `on-lines/` says at the new name which lines those are,
  `kept-lines/` that they are in use (`TheNode`), and `moved-to/` where the node that was put on them stands now.
  When it moves back to where it was made, these rows go.
- **What stands there is read from the folder's tree** (`src/now.rs`), so each path in it is right from the block
  of the move on.
- **The rows it is found by are kept under what its lines spell** (`src/places.rs`), so its kind, its words and
  its date need nothing. A search goes from there to where the entry stands, by `moved-to/` for each folder
  above it, and ends with no place for it where one of them is out of the tree (Letting go).

What is left is the rows that name the new path: what stands at each, and for a search by name how deep it is and
its path. They follow 64 entries at a time, out of the same page as what is let go: one in the commit, then one a
block in `SweepRemoved` (`src/following.rs`). `following/` keeps, by the path a folder landed at and the commit,
how far that came: first each entry of the folder gets its rows, then those under the path it left go, except for
what stands there again. Where the folder was moved on or removed meanwhile, the first part is over, since what
did that sees to them.

Until the last page each entry is found, once, by kind and by name, at its new path. Two things differ. An entry
the rows haven't reached is placed by how deep it was before, so a search read over several pages can miss it or
meet it twice where the move changed its depth, as with a commit between two pages. And a search under a folder
the move reached takes the order of a search of everything; one that began by path before the move is refused
when it goes on, because it would pass over what has no row at its new path yet.

## The workspace

A commit that moves a path tells the program filling the hierarchy role
(`crates/app/hierarchy/README.md`) `Moved` with the old and new addresses, as files itself, so an
entry filed for the path, and what is filed under it, follows the file to its new path. A commit
that removes a path tells it `End` with that path's address, so an entry filed for a path that
names nothing any more leaves the workspace, with what sits under it Ungrouped. files registers nothing, since a path is not a resource the workspace lists as
Ungrouped, and on a network filling no hierarchy role nothing is sent. It tells them in the
commit's step order, one `End` or `Moved` for each run of steps of the same kind, so removing
`a/f` and then moving `a` ends `a/f` before carrying `a`, and moving `a` to `c` and then removing
`c/f` carries `a` before ending `c/f`.

## Sealed folders

An empty folder that keeps a guard of its own is sealed with `SealFolder { path, read,
recover, audit, layout }`, by whom its guard's write policy admits. Its readers are the
people of its read and recover ownership policies (each policy's owner and listed
accounts, a group's members; a policy that lets anyone in, or names a program or the vote,
seals nothing), and their devices are the leaves of one MLS (RFC 9420) group, kept by the
crate `mls-groups` exactly as chat keeps a sealed room's: the device that seals is leaf 0
at epoch 0, `PublishKeyPackages` publishes a device's KeyPackages under its `files` entry
in identity, and `CommitFolder { path, commit, welcome, chain }` moves the group on,
checked by `mls-check` against the leaf table and identity, carrying `chain`, the key of
the epoch it leaves sealed under the one it opens (`Chain` answers them, so a late device
opens what came before it). `audit` names who reads fetch records; `layout` is `Company`
or `Shared`. A shared folder's readers are people and its leaves their devices (`kind:
Person`, a User's). A company folder's readers are whatever accounts its policies name, and a
`Node`-kind device with a live `files` entry holds a leaf too: the company's node, whose
machine account its read policy names, runs files' placement
(`crates/app/files/halo`). Each of its runs holds the placement (halo's `hold`), so
one run at a time writes its device's state. It follows the rows its registration rests on (the
account its key acts as and its device record in identity, its KeyPackages in files) and
publishes what is missing when it is placed and whenever one of them changes, never on a block's
arrival. A reader's search arrives as a stream on the lane `ducktape-industries/files/search`
(`files_contract::SEARCH_LANE`, which files opens itself as it is founded or added; on a network
already running the placement sends files' `OpenLanes` as it loads, unless halo lists it) (view method
`lane.call`, through the reader's own node): the placement checks the request's signature is
by a key acting as a reader of the folder, follows and indexes the folder, and writes back a
page of hits sealed to the reader's device, or Failed with why when a step fails. Nothing of a
search lands on the chain.

A folder is Behind, and takes no write, while its group is marked (a reader seated, or
`Rejoin`), while its read or recover policy's revision (ownership `Rule`) is past the one it last
committed at, or while identity's count of the departures of an account holding a leaf is not the
one the group kept at its last commit (a key or a device entry of it left); a commit whose leaves are
exactly its readers' live devices clears it. Below a sealed folder files never sees a name
or a byte in clear: `SealedCommit { folder, epoch, …, changes }` is files' commit for it,
from a device holding a leaf, at the group's current epoch; each name below the folder is
64 lowercase hex digits (an HMAC id under the folder's name key), no symlink is taken, and
each `Put` carries `sealed-epoch` (that epoch) and `sealed-wrap` (its key, wrapped under
that epoch's folder key) in its meta, so a rewrap puts the same chunks with a new wrap. A
plain `Commit` touching a sealed folder, or moving or removing a folder above one, is
refused, and so are `Unguard` of a sealed folder and sealing one inside or around
another. `Sealed { path }` answers the sealed folder at or above a path, its group and why
it is Behind; `Readers { path, after, limit }` answers a page of its readers' accounts in
order, from after `after`, for the device that adds them; `FolderCommits`, `FolderWelcome`
and `KeyPackages` answer as chat's do for rooms.

`RequestFolderKey` ends as a holder delivers the key, or as the device asks again, the folder takes
another key or it is gone.

## A personal seal

`SealPersonal` creates, guards and seals the account's own personal folder in one operation, and
`PersonalOf { account }` finds it. An account also keeps one folder per program, named by the
`program` its views keep their settings under: `SealProgramPersonal` makes it and
`ProgramPersonalOf { account, program }` finds it, not a guessed home path. Program `files`
(`OWN_FOLDER`) names the account's own folder there, so the two pairs never keep two folders for
it (`personal-of/` holds the own folder, `program-personal-of/` the others). `PersonalFolder` identifies
the seal at or above a path. Each program's view holds its own folder's key through files-sealed's
`settings` (founding, asking, handing over and rotating); the app carries only generic methods.
The group query `Sealed` refuses a personal folder rather than telling an old reader that a
clear write is safe. `SealedTo { paths }` says which kind is sealed right at each path, a group's or
an account's, so a listing marks its sealed rows and a reader knows which of the two queries to
ask. The same path and envelope checks apply to both kinds of seal.

After a device is registered, `RequestFolderKey` records its receiving key and type separately
from the signing key. `FolderRequest` reads one request; `FolderRequests` pages through pending
ones. `DeliverFolderKeys` answers the exact requests at that epoch. A `FolderGrant` can be
opened only with the corresponding secret. Publication, not a later read, counts as exposure.
`files-sealed` uses ML-KEM-768 by default and also accepts ML-KEM-1024, not a hybrid or an MLS
key. The network, account, device registration, receiving key, path and epoch bind the envelope.

The signing registration that established the epoch or received its grant writes with
`SealedCommit` or `PublishPersonal`. Files records that founder and the identity role's count
of the account's departures at establishment. It checks the count in the frame, not a client notice or a sweep. Any
account departure, even without an MLS entry, closes the epoch to edits, deletes, pending lists
and deliveries. Re-adding the same signing key does not inherit its grant. Any registration of the
account that still has the current folder key replaces it with `RotateFolderKey`, signed with both
the old and the new folder key; that proof is the right to it, so a device whose signing key changed
replaces the key it kept, and writes as the new epoch's founder. `Chain` carries separate sealed predecessors for ordinary files and for
the root. A client opens user files with the ordinary-file key it derives from the key it
holds for its own folder (`files`). Old copies cannot be recalled.

A program's settings folder keeps this grant-by-grant key (ML-KEM-768, task 1397) while a device
group in identity seats the same devices by MLS, whose suite is not post-quantum. The two stay apart
until identity's device groups are post-quantum too, and are then one: the folder key comes from the
device group and these grants go (`crates/system/identity/README.md`, Device groups).

`PublishPersonal` batches immediate children with a per-registration receipt (`PersonalApplied`).
Initial writes skip any path ever touched, even if deleted. Replaying a received sequence does not
apply it again. `PersonalUpdates` lists the latest touch of each child, including deletion, after a
snapshot sequence: the query to keep standing. `PersonalContents` answers the same rows with the
first chunk of each file, a page ending before its bytes would pass one chunk in all, so a device
takes a folder in with a query a page and not one a file. Finish the cursor pages before passing a
sequence shared by multiple paths.
The encrypted name and data hide which setting changed, not the account, the folder's program,
opaque file ids, file sizes, repetition or commit order. Files cannot validate the meaning of a
sealed payload.

## A sealed folder no device opens

Two ways on, and a third is to leave it as it is. `SealFolderBeside { path, key, to }` and
`SealPersonalBeside { path, key, to, first }` keep it whole and start another folder at `to`;
`CloseSealed { path, key }` deletes it. In each, `key` names the seal it is done for (a group
folder's group id, a personal folder's `verifier`).

The folder kept stays at its own path, sealed as it was, with its files, key records, grants and
group: a device that comes back with its key opens it, writes in it and hands the key on as before,
and nothing moves between the two. It is the new one that takes another name, because a path is bound
into every envelope and into a group's id: at another path the old one would open for nobody.

- *A group folder's.* Whom its write policy admits starts it, from a reader's device: files makes
  and guards `to`, seals it under the same read, recover and audit policies and layout, and
  `FolderBeside { path }` answers it, one at a time, while it is sealed as it was started. `to` is
  its maker's, on their default policy, until whoever writes the old one is let in there too: the Files view
  links it to the old one's writers in the same frame (ownership `LetWrite`).
- *A personal folder's.* `PersonalOf` or `ProgramPersonalOf` answers the new one from then on, and
  `PersonalBefore { account, program, page }` those kept before it, by account, so a client knows
  a path as its own without asking files about it. A folder that was started in another's place is set
  aside in turn like any other.

Of two people, or two devices, that press at once one starts the folder and the other is refused.

`CloseSealed` removes the folder with everything in it. Whoever may delete the path may close a group folder; a personal one, its own account alone. Of two
devices that close it at once one does, and a folder sealed there since is never closed by the
other. The folder's files, key records, grants, requests and group go in one commit; how far each
registration's `PublishPersonal` batches ran stays, so its sequence goes on.

`FolderHolders { path, page }` answers each registration that was given the current epoch's key, the
one that established the epoch first, and whether it still acts for the account. A device reads two
things there: an earlier registration of its own, under which it still keeps the key, and whether
another device is left to ask. It leaves its own registration out of the second: one whose store
was wiped is still on record as having the key. Each answer stands in an `Open`, and one a device
cannot read counts as another that may hold the key, since what follows from none deletes. `FolderStart { path }` answers the generation the next seal
at a path takes, which the sealing device builds its group id from (`files::group_id` of the chain and
`mls_groups::place_at(path, generation)`).

Who closes: files-sealed's `settings` closes and founds again a program's settings folder by itself
once no registration `FolderHolders` answers acts and this device kept no key, and publishes what this device had as first values.
Where its own registration is the only one that does, an app on a copy of this computer may hold the key, so it asks that
app for it, and closes the folder only at an opening of those settings that finds the key asked for before and not given.
The account's own
folder (`files`) holds a person's files, so only their press starts another beside it or deletes it,
and so for a group folder. A
lost device whose key still acts for the account counts as holding the folder key until its person
removes it in Account.

## A sealed folder, byte by byte

What a client needs to read and write either kind of sealed folder, beside the ops above. The Files view, the
company's node and the command `ducktape-sealed` (`crates/lib/encryption/ducktape-sealed`) are such clients over one
library, `crates/app/files/sealed`; a client written without it keeps these forms.

`net` is the network's name, the part of its chain id before the salt: `pond` of `pond-1a2b3c4d`. `path` is the
sealed folder's own path. Integers are little-endian. *Parts* are each a u64 length and then its bytes, one after another.
*Sealed under a key as some parts* is a random 24-byte nonce, then XChaCha20-Poly1305 of the plaintext
under the 32-byte key with the parts as associated data. *The MAC of some parts* is HMAC-SHA256 of them.

### Its keys

A group's folder has the MLS group a sealed room has (conversations' guide, A sealed room's protocol: What a client
does and Every form say how a device joins, commits and keeps its state), with these of its own:

- The group's id is `bytes net, text "ducktape-industries/files", text path`, and from generation 1 on the
  path in it is `<n>//<path>` (`FolderStart` answers the generation a new seal takes). Devices publish their
  entry and KeyPackages for `ducktape-industries/files`, and each sits by its own leaf.
- The folder's key of an epoch is that epoch's `MLS-Exporter("files folder key", "", 32)`.
- `chain` in `CommitFolder` is the key of the epoch it leaves, sealed under the key of the epoch it makes as
  `"chain", net, path, u64 the epoch it leaves`. `Chain` answers it at the epoch it made.

An account's own folder has a random 32-byte root key an epoch instead, handed from device to device:

- Its files are sealed under the contents key, the MAC under the root key of
  `"files personal contents", net, path`. Wherever a file is concerned below, that is the folder's key.
- `verifier` is the ML-DSA-65 public key whose 32-byte seed is HKDF-SHA256 of the root key with the salt
  `files/personal/rekey` and the info the parts `net, path`. Each proof is its signature (FIPS 204, no context)
  over the byte 20, the 20 bytes `files/personal/rekey` and a statement in borsh: as a folder is made,
  `bytes net, text path, u64 account, device, bytes verifier`; as its key is replaced,
  `bytes net, text path, the Personal that stands, device, bytes verifier, bytes chain`, signed by the old key
  (`proof`) and the new one (`next_proof`). `device` is the signing key that acts and how often it was
  registered (identity's `Generation`): `bytes signer, u64 generation`.
- `chain` in `RotateFolderKey` is `bytes folder, bytes contents`: the old root key sealed under the new one, and
  the old contents key under the new one, both as `"chain", net, path, u64 the epoch left`.
- A device without the key makes an ML-KEM-768 key pair for one use and asks with `RequestFolderKey`. The
  holder's answer is `encapsulation` and `wrapped`, the root key sealed under HKDF-SHA256 of the shared secret with
  no salt. That HKDF's info and the seal's associated data are both
  `text "files/folder-key", bytes net, the Request` as `FolderRequest` answers it, in borsh.

### Its names and files

- The name key is the MAC under the folder's key of epoch 0 of `"files name key", net, path`. A name's id, the
  name files sees, is the MAC under it of the name alone, in hex: the same in every folder below the seal, so a
  file is asked for by its path of ids.
- A file's meta holds `sealed-epoch`, the epoch in decimal; `sealed-wrap`, in hex, the byte 1 and then the file's
  own random 32-byte key, sealed under the folder's key of that epoch as
  `"wrap", net, path, u64 epoch, the id in hex`; and `sealed-name`, in hex, the name sealed under the name key
  as `"name", net, path, the id in hex`. In an account's own folder `sealed-name` is sealed under the name key made
  the same way from the key of the file's own epoch, never epoch 0's. A name that does not give back its id is
  not shown.
- A folder below the seal is a directory under its name's id. Its name stands beside it in an empty file, with
  the same three in its meta, whose id is the MAC under the name key of `"files directory name", the directory's
  id in hex`. A client makes, moves and removes the two in one commit.
- A file's bytes are cut in pieces of 1,048,560, each sealed into a chunk of 1 MiB under the file's own key with
  no nonce written: the nonce is the piece's number from 0 as a u64, then 16 zero bytes, and the associated data
  `"files sealed 1", u64 number, one byte: 1 for the last piece and 0 before it`. An empty file has no chunk. The
  size files keeps is the sealed one, 16 bytes a piece more than the file's. A file of a sealed message is cut and
  sealed the same way, under a key its message holds (conversations' guide, Every form).
- The message of a `SealedCommit` is not sealed. Everyone reads it.

### Rows and settings kept by a folder's key

A program's settings folder keeps each value as a file (`PublishPersonal`), what a file holds being that program's
to say. A program that keeps many small things for one account's devices in a record of its own seals each by its
settings folder's root key: a row's id is the MAC under it of `"files program row", net, path, the thing's name`,
and its bytes are sealed under it as `"files program row", net, path, u64 epoch, the id's 32 bytes`.

### Asking the company's node to search

A reader's device asks over the lane in borsh: `text folder, 32 bytes to, query, bytes key, bytes signature`, where
`to` is the agreement key in the node device's entry. The query and the answer are each
`bytes wrapped, 24 bytes nonce, bytes body`, to the other's agreement key. `wrapped` is a random key and `body` what is
said under it, both as a room sealed before MLS has them (conversations' guide, Every form). There the way,
`files-search/query/v1` or `files-search/hits/v1`, is the wrap's channel and the body's message id, the asker's account
is the wrap's epoch and the body's author, the folder is the body's channel and its epoch is 0.

- The query says `text words, option list of text after, u32 limit`, `after` being a hit's names, to go on from it.
- `signature` is by `key`, a signing key of the asker's account, under `ducktape/view-sign/v1` over
  `text "ducktape-industries/files", text "files-search/v1", bytes message`, the message being
  `bytes node, text folder, 32 bytes to, query`.
- The answer is the byte 0 and the sealed hits, or 1 and `text why`. The hits say a list of
  `list of text names, bool is a folder, bool its text was searched, option text the line found`, and then
  `option list of text`, what to ask on after.

### A worked example

A client can check itself against these bytes, all in hex. On the network `pond` the folder `/shared/finance` has 32
bytes of `01` for its key at epoch 0 and of `02` at epoch 1. Its file `budget.csv` holds the text `rent,900`, under a key
of 32 bytes of `03`, written at epoch 1. The nonces are 24 bytes of `04` for the name, `05` for the wrap and `06` for
the chain.

- The name key: `e93a1c76ee6cc2b3a95599bbab29804ec39398ae8050c7f75759490cedc1230f`
- The file's id: `2ff08e045300722aa2de74e876c5e674585b2267b90c9801b92db2e82ea878ad`
- `sealed-name`: `04040404040404040404040404040404040404040404040429baf9f7244dfaa1a153182e19685dd645e76e58bd360689ff50`
- `sealed-wrap`: `01050505050505050505050505050505050505050505050505b987059dd84a34bcf37e37188b148aed5cc57f85403e62dd9e9cc37c1e3f470f84bc8da562afef9236e96b170753a015`
- Its one chunk: `5b6cf99444364c128862d3bef412115b88403e234258cd96`
- The chain's link to epoch 0: `060606060606060606060606060606060606060606060606c4d994fab8bf6d2a68fc8611644d3dc0fe553762acbd223228462ce9b50c544af8f5b1d37421628beee41da0f38174e7`
- A folder `2027` there: the id `97a9958330f5fdc5839240302b642ce642a73b75c0366f69d4fe363d59e4bca4`, and that of the
  file with its name `bce98613ede313c265f2d0d70a5001e9f63b9972ed0fb63df7399c48e3cbe25b`

Were the folder an account's own and its root key 32 bytes of `01`:

- Its contents key: `1f58264f1d549450a99b383b05e7b7bc4012e1388116c9aa9718aa38356c95dc`
- The id of a row for the thing `theme`: `df159afc199dac46294abb03f51f326fde1e0e537f131468be20826672e0e53b`

## Link previews

`LinkPreviews` is the contract every program shares (`store::labels`), and the size in a label is
`program::preview::byte_size`, the words the view says a size in. A path one step past a file names something inside
it, as a canvas's frame (`/shared/design/x.grida/frame-1`), and is labelled and previewed as that file.
`LinkPreview` answers an `.html` or `.htm` file as a page, which the reader draws by the link itself, and of any
other only what its first chunk holds as text.
