# meeting-view

An invite is the network's own link with a secret in it (`ducklink::NetworkLink`). Beside the secret it
says who finds the network for the device that opens it: the servers that introduce a device to one of its
computers, the coordinators halo names (`Coordinators`). Where halo names none it says instead which
computers the network has and where each is on its own networks, so it leads in a device on the same Wi-Fi
or on a private network with one of them, and nobody else. A founding takes the list from its release
pack, and no update writes it, so a network founded before the pack had one names none until a vote does.
This crate is what every page that makes invites says of that.

Two facts stand here, each on who says it. Whether a server leads a device here is halo's
(`Coordinators`): a network that names one is asked that one question and nothing more, and so is
one whose halo is from before the question, of which nothing is known. What a network that names none
could name (`Choices`) is its links' and its votes': the servers of each linked network, as the other
end of the link proved them (crosspond's `Meets`), one `Choice` for the networks that name the same, and
each open vote that would name one, whoever started it. Where that can't be read, the page says so with a
way to read it again, and an invite is made all the same. No server is written down here: which
one to depend on is the network's own to say, and an address copied into a view goes stale. Where no link
proves one, the page says who can put one to the vote.

An app or a node from before invites said where a computer is makes one that says it nowhere, and on a
network that names no server that one leads nobody. No page can ask how old either is, so it reads the
invite it was given (`says_where`), shows none that says nowhere, and says what to update
(`ui::says_no_where`).

The vote is `ChangeCoordinators`, which adds and replaces nothing, or `Coordinators` for a halo from
before it. A press has valset ask the validators' people (`Ask`) with a note that says what such a
server does and sees, and that invites made before it still work only nearby. The page says the same of the
server while the vote is offered and while it is open, since whoever approves may not be who asked. Who they
are, and how a vote reads, is vote-view's.

A view keeps one `Meeting`, says where it is and who reads through `Meets`, calls `read` when its
reader or network changes, says beside what makes an invite where a device has to be (`ui::nearby`) while
`Meeting::names_no_server`, and draws `ui::elsewhere` below it. The answer is read again
as halo, valset or crosspond change it, so the page turns to its usual self once the vote passed.
`names_no_server` leaves out what is not known yet: a page keeps from making an invite while
`is_reading`. One that makes an invite as it opens waits for `Meets::way_was_read`, which comes each time
the way was read.
