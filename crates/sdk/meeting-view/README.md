# meeting-view

An invite is the network's own link with a secret in it (`ducklink::NetworkLink`). Beside the secret it
says who finds the network for the device that opens it: the servers that introduce a device to one of its
computers, the coordinators the program in the halo role names (`Coordinators`). Where it names none it says
instead which computers the network has and where each is on its own networks, so it leads in a device on the
same Wi-Fi or on a private network with one of them, and nobody else. A founding takes the list from its release
pack, and no update writes it, so a network founded before the pack had one names none until a vote does.
This crate is what every page that makes invites says of that.

Whether a server leads a device here is asked of the halo role alone: of a program from before the question
nothing is known. Where that can't be read, the page says so with a way to read it again, and an invite is made
all the same. Which server to name, and the vote for it, is the business of the screen of the program that keeps
the list: every other page leads there (`halo_role::link::MEET`), and Nodes draws the same words over what the network could name.

An app or a node from before invites said where a computer is makes one that says it nowhere, and on a
network that names no server that one leads nobody. No page can ask how old either is, so it reads the
invite it was given (`says_where`), shows none that says nowhere, and says what to update
(`ui::says_no_where`).

A view keeps one `Meeting`, says where it is through `Meets`, calls `read` when its reader or network
changes, says beside what makes an invite where a device has to be (`ui::nearby`) while
`Meeting::names_no_server`, and draws `ui::elsewhere` below it, with the link to where a server is named. The
answer is read again as halo changes it, so the page turns to its usual self once a server is named.
`names_no_server` leaves out what is not known yet: a page keeps from making an invite while
`is_reading`. One that makes an invite as it opens waits for `Meets::way_was_read`, which comes each time
the way was read.
