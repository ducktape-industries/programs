# members-view

a system view: it rides identity, and asks who people are, who owns what and which computers vote by the roles
`identity`, `ownership` and `validators`, whichever program fills each

People, Agents and Programs are three lists, each identity's `Find` of its sort, a page
at a time as Show more asks, with the count that page says. The field finds accounts by the
start of any word of their name (`Which::Named`) or by number, the three sorts in one answer. So
while a search has found nobody of the sort the chip shows, it reads its next page by
itself, until it finds one or no account is left; from then on Show more reads the rest. A
search that its program cuts short before that says more accounts are left, never that
nobody matches. Only the account shown is read whole (`Get` for its devices, `Who` for everything else that is known of
it, its status too), and a revoked one is in none
of the lists. Nor is a computer's, which Nodes shows: a search finds it beside the
programs, and its page calls it a computer. What a page says its account manages is its agents, by
the same two rules (`managed` in `member.rs`), so the number over them is the number of rows.

The accounts listed stay while a search is read, and on a desk the page beside them stays
while the next one chosen is: each is a `cx.until_read`. A page has what it opens with once
its account, agents and policies are read or refused; what the account signed lately comes after. Where no page stood,
and on a phone, an account opens at once with the name and the picture its row or a name
already told, and the rest as it is read. Who it is stands in one place on the page from that
first drawing on, so the face does not fly there anew once the rest is read. On a phone an
agent's standing comes first beside its picture. The manager link and device count can wrap
below it without moving it, whichever arrives first. An account that is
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
none is told. The status is read with the account shown, never for each row listed.
Custom status is a declaration, not online/offline or observed work activity.

A profile reports the account to whoever runs the network, blocks or unblocks
it, and lets whoever runs the network suspend or resume it, through
`trust-view`'s dialogs. Report shows where a program keeps what is said and leads to its screen that takes
one (`messaging_trait::link::report_account`), Suspend only to an operator (one that ownership's
`GroupWith` finds among the network's owners). The reader's own profile and a program's offer none of them.
Open DM is for other people and agents, except revoked accounts and those the reader blocks
(`rooms_trait::direct::offers`, `Members::dm_link`). Report, Block and Suspend appear together
once the view knows which are offered, so nothing moves under a press.

An account of a linked network is in none of the lists, which count this network's own, and
opens by its link as any other: a press on `<network>/<name>` in a message leads here. Its
page says that name, its number on its own network and what its last card says it is. The same
rule for Open DM applies here (`direct::with` says which room). It offers Report and Block but no
Suspend, since only its own network suspends it, and no devices, status, policies or
activity, which that network keeps. Until its network is named the page says neither its
bare name nor its number here, since either would read as an account of this network.

Each profile lists the policies its account owns, a page at a time as Show more asks. A policy and
a team are shown by whichever program fills the `ownership` role, on its own screen (policies-view, where ownership
does), so a row there is a link. Before that screen stood they had pages here, at `duck://<chain>/identity/group/<id>`
and `duck://<chain>/identity/policy/<id>`, which messages still hold: such a link goes on to the same place there
(`Members::lead_on`). A profile stays at `duck://<chain>/identity/<n>`.

## Approvals and the invitation card

Identity owns both the Approvals page (`duck://<chain>/identity/approvals`) and the Invite someone… card
(`duck://<chain>/identity/invites`). The account menu opens either one. The reader’s profile in Members
leads to Approvals alone. An agent’s key has no approvals, and a key on no account makes no invite.

The menu asks the app to open the invitation over the current screen. When the app sends `InCard`,
Members draws only the invitation. The app owns Close and returns the person to their work on Done.
Following the ordinary link or using an older app opens a sheet over Members instead. It reads which servers
lead here and prepares a secret with the host’s `invite.device`. Opening it lets nobody in. A change of
servers replaces the unsent link or the request for it. A refusal to prepare can be tried again without
making an invite. The maker chooses one hour, one day or three days (the default). Only Make invite sends
`InviteFor` with the chosen lifetime. Ducktape asks before signing. A decline or refusal prepares a fresh
secret without sending it. Where the reader's account has a guard and this device isn't one, the app asks for the invite
in Approvals on a device that is (`asked_elsewhere`). The card keeps the link, says that it waits, and shows it once
`UnusedInvite` answers that identity keeps it. Closing the card forgets it, and Make a new invite is there for whoever
declined it on the other device. A link that identity kept is shown as a QR code
(`design::Qr`) for a phone's camera and copied for a message. Over the code stands until when it works, which
identity answered as it kept it, and that whoever uses it first comes in. The card also says that this hands
nobody the maker's account: the link carries the way in and no consent of an account, so a new person makes
their own, and a device joins an account only once that account lets it in. Before the code it says that a
new member can read even what was shared before they joined. It leaves this out only where the validators'
`Settings` say anyone can already read (`Signed` or `Open`). Beside that stands where to get the app, once
`follow_publisher` has read the site this network sends people to (profile, “Say where people here get
Ducktape”). Neither goes in the code or the copy: Ducktape opens the link on its own.

The link preview shows only the kind of link, never any of its contents. Copy invite link copies
the whole link, even if it is too long for a QR code. A phone listing `host.share_text` offers Share
beside Copy. Only that press gives the phone’s chooser the same whole invite, never the shortened preview.
The view gets no recipient or delivery report. Withdraw invite disables both actions while the write is out.
Invite someone else returns to the lifetime choice. Closing the card drops its secret and its pending
reads. Even if a write lands after the card closed, its code never appears in a later card.
The code goes once identity's `UnusedInvite` query answers none, which is a device having come in
with it or a withdraw elsewhere, or once the chain's time (`ChainHeads`) is past its end: identity goes on
answering one that ran out, so the card never says of it that somebody came in.
A host whose text is no link shows that text instead of the code. Where the network names no server
that leads a device in, an invite brings in only one on the same Wi-Fi or a private network with a computer of it
(meeting-view): the row that makes one says so, and below it stands what brings in one from anywhere
else, with the way to Nodes, where the network names a server (`duck://<chain>/halo/meet`). An invite
that stands from before one was named says it on its own card, since it still brings in no other. An
invite made on such a network that says nowhere where a computer is, as an app or a node from before
makes it, would bring nobody: it is not kept, and the card says what to update. Which of the unused
invites are such ones from before cannot be told, since identity keeps no more of an invite than its key
and its end.

At the top of the unfiltered roster, `UnusedInvites` lists the reader’s outstanding invites, last to expire
first. Each row shows its end and withdraws by the full public key. An invite leaves as it expires. While
its maker waits for the write or sees the code it has no row. A completed withdrawal disappears even before
the list catches up. The account list and the invite list are read independently. If either fails, the other
still works. The roster never asks the host to make a link. A computer that runs without the app joins
from Nodes (`duck://<chain>/halo/add`).

Approvals is what a person's yes takes, and what is done as them without one, so an agent's account has none. Its first
part (`guarding.rs`) has each approval ask for the person: the switch makes this device's key a guard (identity's
`AddGuard`, for which the app makes a key that signs only once the device checked its person), and with it, in the same
op, every passkey of the account and the recovery words that published themselves (`RecoveryKeys`), since from the first
guard on no other key names one. It waits until the account has one of those, or losing the device would end their
approving for good, and offers to make recovery words meanwhile. Off, it takes every guard off (`SetGuards`). To somebody
whose computers approve changes to the network for them (the validators role's `Voters`) it says, while it is off, that
they no longer can from then on: such a computer's key lies in a file, so the validators' program takes no word of it for
a person who has a guard. Below stand the keys that approve as the person. A device that could and isn't one of them asks
to be, by a request that one of them signs (`AskToSign`), or takes the recovery words, where they are a guard, on the
app's own page (`Place::APPROVE_HERE`); one that can't check anybody says so. Nothing of it stands where the app or the
network's identity knows no guards.

Auto approvals is identity's `AgreeAheadTo`: whatever those on its list ask of the person is done at once, as them. The
person adds people and agents one at a time, found by name, and each counts by itself, their own agents too: an agent under
somebody listed is covered only once it is added. Adding one names that account alone, which the app says by name before
they sign; whoever is listed stays as they are, so that no press for another brings back one that stopped counting. A
request of an agent the person knows offers the same (approvals-view). The switch says whether anybody is listed. Off, it
opens the list to add from; on, it sends `AskMeAgain`. "Ask me again" beside one sends `TakeBack` with no ops: they are off
the list, and what was entrusted to them ends too. Either is one press and asks nothing. A press that waits to be
approved on another device says so until the list changes, as it does once it was.

Under "Always allowed" stands whom they entrusted single ops to (`Entrusted`): an account a row, with the ops it
may send as them and one press that takes them all back, sent with no question asked, since taking back
harms nothing. Nobody is entrusted here: an agent asked to do something as its person from now on sends them a
request for identity's `Entrust`, and the app says what it allows before they sign. What was done without asking
them comes last, newest first (`DoneFor`), entrusted or agreed ahead.

A key that others of its account asked to remove, and that waits for one more, says how many agreed on the account's
page (`Leaving` in `member.rs`), so that the person sees on their other device what waits for it. A passkey and
recovery words agree with whatever a device they let in removes, so neither is counted: they say of no removal that
anybody asked for it. On an account with guards only what those agree to counts, and as many as they are.

## Who holds what

`Members` (`lib.rs`) holds the lists, the lines they are laid in (`roster.rs`), the
filter and the stack of pages, and reads what stands between the reader and the account
shown (`trust.rs`). Every page over the list is a part of its own, which reads for
itself and shows what it holds:

- `Member` (`member.rs`): one account, the agents it manages, its policies, its status
  with the draft typed over it (`status.rs`) and its recent activity (`activity.rs`).
  Each account opened stays, at rest while another page is shown, so choosing it again
  shows what it held while it is read anew. While its page is shown, what it sent stands as a
  question, so what it does next appears with nobody choosing it again, and each row's age is
  counted at the chain's time (`design::aged`), which takes no read. The words a program said of
  a transaction stay with its row: a transaction never changes, and a node lets go of the old
  ones. Each row shows what was sent, whether it applied and how long ago.
  What the account sent is asked by the trait `activity`, so a network that counts none of it says that
  it has no activity recorded.

A draw only reads. What follows from the filter and the pointer is asked for in
`settle`, after the update that moved them, and the lines are laid there too.
