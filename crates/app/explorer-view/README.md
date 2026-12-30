# explorer-view

What every view shares is in [Writing a view](../../sdk/view/README.md).

The Programs page distinguishes a pending vote from a passed one. For a passed role vote it
reports the result of the change itself, including a refusal and the reason the program gave.

## Who holds what

The root (`state.rs`) holds where the reader is, the window of blocks, the validators, what the
programs role runs and who reads. Whatever page is open needs those. Each page holds its own reads:

- an account (`account.rs`), the Accounts list (`accounts.rs`), a transaction (`tx.rs`), a program
  (`program.rs`), and a block the window does not hold (`block.rs`)
- the rows of the transaction list on screen (`txs.rs`)
- the form that sends an op (`sending.rs`), held by its program's page, and the form that changes
  the network (`acting.rs`)

The chain's heads are followed while something draws the page (`watch.rs`). Drawn again, it reads the status
anew and pulls the blocks it missed.

`opened.rs` opens a page as the reader arrives and lets its standing questions go once they leave.
The last page of each kind stays, so going back draws it at once and asks again behind it. What
belongs to one visit alone, such as a note, an open sheet or a hash being looked up, is `Here`
(`state.rs`): another page starts with a new one, so a late answer has nowhere to land.

A draw only reads. What it shows and lacks it notes, and the note is heard once the draw is done:
the rows of a list in sight (`load.rs`), the page of accounts in sight, the last suggestion. What
follows from the explorer as a whole, such as the code a program's page describes once the roster
moves, is brought up to it in `Explorer::settle`, which runs after a change and never in a draw.

One change to the network is out at a time, whoever reads: signing in as somebody else closes the
form and leaves the change out. The control that sent it is busy until it is answered, and the others
wait. A refusal is said on the form that sent the op, or as a note once that form is closed. A note lies
over the page and moves nothing in it: one that says a change went passes by itself, one that says a link
opens nothing stays until the reader goes on or puts it away (`Note::is_of_a_link`), and any other goes
once there was time to read it, or as the reader puts it away.

## The accounts

Explorer never reads every account. The Accounts list is the identity role's `Find` of
everyone, a page at a time as it is scrolled, and a page that was refused says why over the
list; how many there are is what `Find` counts of each sort;
a typed name asks it too; a name, a face or whose key signed is asked for what is
on screen (`view::accounts`). Only the account a page is about is read whole, for
its devices. What accounts sent is counted by activity's `UsedBy` for the rows on
screen, or for the one account whose page is open, so a block that moves nobody
shown draws nothing. A device is "not used lately" only once the account's activity is
read and names it nowhere: before that, and where the read was refused, nothing is said.

On a desktop and a phone, **Open DM** appears on another person's or an agent's page while Chat
runs (`dm_link`, `rooms_trait::direct::offers`). A computer or program has a page but no button.
Revoked and blocked accounts have no button either. A blocked account has a Blocked badge by its
name, as in Members, where the reader blocks and unblocks it.

A count in **Programs used** is every op the account ever sent that program, so a press on it opens those
(`account/<n>/to/<program>`, `sent.rs`), activity's `SentTo`, on a page of its own.

A year of the account's days is read once and stands as squares over what it did. The rows under them
wait for that year too, or for its refusal (`Days::is_to_come`), so that nothing is pushed down.

## The transactions

The rows of a list are asked for as they come into sight. For one answer a node reads no more blocks
than it is asked for rows, so an ask for the rows of a block or of the window, whose places the
explorer knows, names as many as the blocks they reach over: they come in one answer however far
apart they are. Where a program's transactions are is not known before they are read, so there each
ask reaches twice as far as the last.

A new head adds to a program's list. Only the blocks since the last are asked for, none if they
carry nothing, and a page on its way still lands. Only a reader whose first row is the list's own is
followed, so no row moves under one who left the top by so much as a row: back there, the next head
reads the newest page anew.

A node keeps only its newest blocks, while activity keeps the row of every op an account sent. So a row
of an account's activity opens `account/<n>/tx/<height>/<position>`: the page asks the node for the
transaction, and where its block is gone shows what activity kept (`SentAt`) and says why the rest isn't there.
A link that names no account (`tx/<height>/<position>`) says from which block on the node still has them.

## What a program was built from

The section each program's code says it in is asked for with `Carries`, which opens every running
program's code, so it is asked only once the Programs list or a
program's page is on show, and stands from then on.

## Who changes a program

Who holds a name and whose word changes what runs under it are worked out in one place for every view,
`schedule_view::held`: the changer is the holder (an account, several, or a team of ownership's), or the
validators' vote alone. A program's row and page name the changer, who alone is offered a change by
their account. A change that waits is another question: programs lets the name's holder take back one an
account made, also where only the vote may schedule one, so Cancel goes by the holder. A reader whose
key votes for a validator is offered the vote. That takes one question for all the names and up to two
small ones for each, so it is asked where the sources are. The same answer says which programs hear every
op. Until it is read no name stands there and a
reader with an account is offered nothing, and where it is refused a voter still proposes to the vote.

## An account's days

Under Activity an account's page draws a square for each day, a column a week
with Monday at its top, deeper the more the account sent that day, by thirds
of the busiest day shown; under them today's count and this year's
(`days.rs`, `ui/days.rs`). The counts are activity's `Days`, UTC days by
hour, which the view adds up on the reader's own midnights. It reads a year
once as the page opens and then only the two newest days, as a standing
question, so an account that acts every block costs two rows a block. When
those two leave a day unheard since the last it holds, as after a night
asleep, it reads the year again. Only
today's square moves: it pops when its depth changes, never for each
transaction. A network whose activity has no `Days` shows none of it.

The list under the squares is activity's own record, on a desktop and a phone. A node drops old
blocks and activity keeps every frame, so what a transaction did, which the phone asks the node, is
said on the rows whose block it still holds, and the others name the program they went to. Each row
opens its transaction whether its block is still kept or not ("The transactions").

That list stands still from the start (`Paged::stays`), since a person reads there what somebody did
rather than watch it come: "Show 3 new" at the end of its head brings in what came. When a
key last signed is read from every row the list knows, shown or not.

## By the keys and by ear

Under a pointer the desktop's pages stand where a list and its page fit (`LEAST_LIST`), and the phone's
where they do not, as larger letters or a small pane make it. A page takes the place of the list it was
opened from, so its name is told as it comes
(`ui/mod.rs` `arrived`), as is what a search, a link or a press came to. The search field says how many
names it suggests (`told_of_suggestions`) and names their list (`walks`), so the row its arrows stand on
is heard while the field keeps the keys. A row is named by what it
opens and describes itself by what its cells hold, its age by the minute, so that a row that stands
says the same from block to block. On the phone's pages the keys go to the page's Back
instead, and Back gives them to what stands under it. The form that changes a program is a dialog over
the page its button stands on. The days' picture says the last seven of them.

A hash, a key, a code and the commit a program was built from are each copied by a press on them
(`design::value_to_copy`), whole where the page draws them short, and read in letters.

## Send an op

A program's page has **Send an op**: any op of that program, signed by the
seated key, so as the signed-in account. The op is written one of three
ways, told apart by how it starts, as `ducktape-app send` reads it:

- JSON, starting with `{` (or `"` for an op with no fields), as
  `network_schema` shows it: `{"set_manager": {"account": 21, "manager": 17}}`.
  It is encoded by the program's own schema, the `ducktape.schema` section
  its code carries (`blob.get`, kept per code id), through `borsh-json`. An
  op that does not fit names where (`at op.set_manager: field manager is
  missing`).
- hex, even-length, `0x` allowed.
- base64, standard or URL-safe, padding optional. Digits that read as both
  are hex.

As it is typed the form shows what the op does in the program's own words
(`program.describe`). Send submits exactly those bytes (`NamedSubmit`). An op
to a program that fills a role (identity, the programs role, the
validators) also gets the app's own confirm card before it is signed.

A link opens the form filled in: `duck://<chain>/explorer/program/<name>/send/<op>`,
the op percent-encoded as a duck link spells any segment. That is how an
account asks another to send an op: it sends the link (in a DM, say), and
the person opens it, reads what it does, and sends it or not. The app
hands a view a route of at most 256 bytes with no `/` in a segment, so a
longer op, or JSON holding a `/`, goes as base64 (URL-safe) or is typed.

Once the op reads, the form's **Copy link** copies that link, minted by
`ducklink` rather than spelled by hand: the op as compact JSON when it was
typed as JSON and fits, else as URL-safe base64, or `0x` hex where that
base64 would read back as hex. An op no spelling fits in a route has no
link.
