# members-view

the system views, which link the system programs' contract crates

People, Agents and Programs are three lists, each identity's `Among` of its sort, a page
at a time as Show more asks, with its count from `Count`. The field finds accounts by the
start of any word of their name (`Named`) or by number, the three sorts in one answer. So
while a search has found nobody of the sort the chip shows, it reads its next page by
itself, until it finds one or no account is left; from then on Show more reads the rest. A
search that its program cuts short before that says more accounts are left, never that
nobody matches. Only the account shown is read whole (`Get`), and a revoked one is in none
of the lists. Nor is a computer's, which Nodes and Explorer show: a search finds it beside the
programs, and its page calls it a computer. What a page says its account manages is its agents, by
the same two rules (`managed` in `member.rs`), so the number over them is the number of rows.

The accounts listed stay while a search is read, and on a desk the page beside them stays
while the next one chosen is: each is a `cx.until_read`. A page has what it opens with once
its account, status, agents and policies are read or refused, a group's once its manager,
members and policies are; what the account signed lately comes after. Where no page stood,
and on a phone, an account opens at once with the name and the picture its row or a name
already told, and the rest as it is read. Who it is stands in one place on the page from that
first drawing on, so the face does not fly there anew once the rest is read. An account that is
coming, was refused or is nobody's is drawn as each of those (`Stand` in `member.rs`), and
"Choose a member" stands only where nobody is chosen and somebody is listed. No count is said
before it is read, and the title of a page whose name is still read is a bar
(`design::Page::still_read`), which a screen reader hears by its number.

The three stand as the lines of one kit `list`: each group's head, its accounts and its
Show more. So a draw builds the lines on screen, however many accounts are loaded. When
accounts come or go the list is told which lines, and those that stay keep their place
on screen. Another chip or other words show it from its top.

The selected profile shows custom status separately from bio and names the
setter. Edit status, Save status, Clear status and Cancel use the same model on
desktop and touch screens. Edit status is offered to the account itself and to its
manager, the two identity lets edit a profile, and to nobody else. Identity remains the
authority for profile edits; a refused write keeps the draft and shows the refusal beside it, and Save on a
field nobody typed in sends nothing, so it never puts back a status set elsewhere
since the field opened. Until a write ends, the status it was sent over is shown, so the new one
comes as the field goes. A write belongs
to the account it is about: one still under way when another account is chosen
ends on its own account's page, where its draft and its refusal stand when that
account is chosen again. A draft is gone once another account reads, and waits while
none is told. Status reads follow selection and identity changes, not a timer or a query for each row
listed.
Custom status is a declaration, not online/offline or observed work activity.

A profile reports the account to whoever runs the network, blocks or unblocks
it, and lets whoever runs the network suspend or resume it, through
`trust-view`'s dialogs. Report shows where a program keeps what is said, Suspend only to an
operator (identity's `Operates`). The reader's own profile and a program's offer none of them.
Open DM is for other people and agents, except revoked accounts and those the reader blocks
(`rooms_trait::direct::offers`, `Members::dm_link`). They come together, once
identity has answered all that decides which of them are offered, and beside Open DM
and Explorer, never between them, so nothing moves under a press.

An account of a linked network is in none of the lists, which count this network's own, and
opens by its link as any other: a press on `<network>/<name>` in a message leads here. Its
page says that name, its number on its own network and what its last card says it is. The same
rule for Open DM applies here (`direct::with` says which room). It offers Report, Block and Explorer but no
Suspend, since only its own network suspends it, and no devices, status, policies or
activity, which that network keeps. Until its network is named the page says neither its
bare name nor its number here, since either would read as an account of this network.

Each profile lists the policies its account owns, and Members opens two pages of
the ownership program: a group's (its manager, its members and its policies) and
a policy's (`policy-view`'s page), at `duck://<chain>/identity/group/<id>` and
`duck://<chain>/identity/policy/<id>`; a profile stays at
`duck://<chain>/identity/<n>`. Every listing there reads a page at a time as Show more
asks, and an ownership block re-reads the page on top. They are read-only:
policies are made and edited in Settings.

## Who holds what

`Members` (`lib.rs`) holds the lists, the lines they are laid in (`roster.rs`), the
filter and the stack of pages, and reads what stands between the reader and the account
shown (`trust.rs`). Every page over the list is a part of its own, which reads for
itself and shows what it holds:

- `Member` (`member.rs`): one account, the agents it manages, its policies, its status
  with the draft typed over it (`status.rs`) and its recent activity (`activity.rs`).
  Each account opened stays, at rest while another page is shown, so choosing it again
  shows what it held while it is read anew. The words a program said of a transaction stay
  with its row: a transaction never changes, and a node lets go of the old ones. So a row opens
  Explorer by the account that sent it, whose record outlasts the block, and never by the block alone.
  What the account sent is asked by the trait `activity`, so a network that counts none of it says that
  it has no activity recorded.
- `OpenGroup` and `policy-view`'s `PolicyPage` (`owned.rs`): one group and one policy,
  made anew as they come on top.

A draw only reads. What follows from the filter and the pointer is asked for in
`settle`, after the update that moved them, and the lines are laid there too.
