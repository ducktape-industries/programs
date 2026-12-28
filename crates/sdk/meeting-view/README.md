# meeting-view

An invite carries this network's node key and the servers that can introduce a device to it, the
coordinators halo names (`Coordinators`), and never an address. Where halo names none, no way leads a
device from an invite to this network, not even on the same Wi-Fi. A founding takes the list from its
release pack, and no update writes it, so a network founded before the pack had one names none until a
vote does. This crate is what every page that makes invites says of that, before one is made.

Two facts stand here, each on who says it. Whether an invite leads a device here is halo's
(`Coordinators`): a network that names a server is asked that one question and nothing more, and so is
one whose halo is from before the question, of which nothing is known. What a network that names none
could name (`Choices`) is its links' and its votes': the servers of each linked network, as the other
end of the link proved them (crosspond's `Meets`), one `Choice` for the networks that name the same, and
each open vote that would name one, whoever started it. Where that can't be read, the page says so with a
way to read it again, and still says that an invite leads nobody. No server is written down here: which
one to depend on is the network's own to say, and an address copied into a view goes stale. Where no link
proves one, the page says who can put one to the vote.

The vote is `ChangeCoordinators`, which adds and replaces nothing, or `Coordinators` for a halo from
before it. A press has valset ask the validators' people (`Ask`) with a note that says what such a
server does and sees, and that invites made before it stay useless. The page says the same of the
server while the vote is offered and while it is open, since whoever approves may not be who asked.
How a vote reads is vote-view's.

A view keeps one `Meeting`, says where it is and who reads through `Meets`, calls `read` when its
reader or network changes, and draws `ui::missing` over what makes an invite. The answer is read again
as halo, valset or crosspond change it, so the page turns to its usual self once the vote passed.
`Meeting::leads_nobody` and `Meeting::stands` leave out what is not known yet: a page keeps from making
an invite while `is_reading`, and what it says of invites made before (`ui::warned`) is its own. One that
makes an invite as it opens waits for `Meets::leads_here`, which comes each time the way was read and
stands.
