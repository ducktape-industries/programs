# storage-view

Where the contents of a network's files are: the storages it lists, adding one on a computer of the reader's, and when
servers delete a file that storages have. It rides `blobs`, which keeps all of that, and is one setting of the whole
network on a screen of its own (crates/lib/screens/setting-view): each change is asked of whoever approves one here, by the
validators' role's `Propose`. Computers leads to it from the network's page.

Of other programs it knows roles alone: `halo` for the reader's computers and for putting a storage's program on one,
`programs` for the code that program runs, `identity` for what a computer is called, `validators` for the votes. What a
storage's own program answers is `storage_words`, whichever program it is.

## What it reads

`reads::kept` reads all the page shows at once, so no press comes and goes as answers arrive: `Storages`, `Offers` and
`Readers` of `blobs`, the form and the places of each program that offers itself, how that program stands on each of the
reader's computers (`Permits` with the computer's key), and who approves. It is read again as any of it changes.

What the connected node says of itself is `here::Here`: how much it let go of and how far each storage has the files by
its word (`Stowage`), asked at each new head while something draws the page and the network lists a storage, and how
much its disk has free, asked only while the page shown says so, since that moves with every block. Another node may
have let go of more or less, so a page that says it names this node, and a note for whoever approves, who reads it on a
computer of their own, never does.

## The list

- With no storage it says what one is. While blocks of a program still read what a storage would take (`Readers`), Add
  storage waits and the program to update first is named.
- With storages: In storage (what this node let go of) and Not moved yet (what it still has), then a row for each:
  Taking files, Has every file, Stopped with its reason, or Giving files back after the rule went back to Never. A
  storage has every file once this node was told so of each one and the pass over the files from before the first
  storage ended (`Stowing::Done`). One storage alone says that losing it loses the files.
- A storage the network has yet to list stands under them for everybody, with whom it waits for. One that everybody
  declined is shown to whoever set its place alone, for that still stands: Ask again asks for it once more, in words
  that say how things are by then, and Don't add it drops the place. A computer whose place is asked for is not offered
  for another storage, and its name is taken (`Kept::has_a_storage_named`): `List` puts a storage in the place of the
  one of its name, so where another got the name of a declined one, Ask again is gone and it says why.
- A program that offers a storage and runs on a computer of the reader's with no place there is named, with the way to
  its page in Computers, which stops it: no act of the `halo` role takes a program off a computer.
- When servers delete a file is Never, or once a number of storages have it, up to those listed.

A computer goes by its name in `identity`, and by its key where it has none there or two of the reader's go by one.

## Adding one

Whoever has a computer of their own adds a storage, where somebody can be asked for the change (`Storages::cannot_add`).
The form asks what the program behind the picked kind says it needs, so a kind somebody publishes later shows here with
no change to this view. One press has the computer's owner let that program do there what it asks for, which the form
says above it, sets its place, waits until the program wrote, read and deleted a file there, and only then asks for
`List`. Where the reader approves changes here, the same request holds `Copies` if they picked another rule. Anybody
else only reads the rule: the form's default would otherwise change it for the ones who are asked, in somebody else's
name.

A place that fails, or a request that is refused, says why in the form, and leaving the form drops every place it had
set. Once the request is out the form is over and the place stays, also where no answer tells what became of it, since
the network may list it. Places tried on another computer or of another kind before it are taken back. A place the
network lists is never dropped: the program refuses that. An app whose code asks for more than the network lets it is
updated in Software first. A secret field is sealed to the computer's key and never read back: left empty, it stays as
it was. A computer has one place of each kind.

## The pages over the list

`storage/<name>` is a storage's page and the only one a link opens: what it has and lacks, its settings, Change settings
and, where it stopped, Try again for whoever set it, and Take out for anybody with an account. Both of the first two put
its program back on that computer where it doesn't run there any more.

Taking one out and changing when a file is deleted are pages that say what comes of it before their press
(`pages::Question`), and close by themselves once the network has the change. Taking one out says how much only it may
have (what this node let go of and no other listed storage was said to have), and lowers the rule in the same request
where fewer storages are left, after `Unlist`, so no file is deleted on the word of the one that leaves. While the
request for the same change is open, how that stands is shown in the place of the press.

Each press that opens a page or closes one hands the keys on (`Storages::keys_follow`): to the Back of the page, to the
first field of the form, and back to what opened it. What a page asks is said as it opens. Its amounts move with every
block, so what is drawn of them is never live. A field that keeps the form from being sent takes the keys, and why is
said under it.
