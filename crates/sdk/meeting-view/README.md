# meeting-view

An invite is the network's own link with a secret in it (`ducklink::NetworkLink`). Beside the secret it
says who finds the network for the device that opens it: the servers that introduce a device to one of its
computers, the coordinators the program in the halo role names (`Coordinators`). Where it names none it says
instead which computers the network has and where each is on its own networks, so it leads in a device on the
same Wi-Fi or on a private network with one of them, and nobody else. A founding takes the list from its release
pack, and no update writes it, so a network founded before the pack had one names none until a vote does.
This crate is what every page that makes invites says of that.

Whether a server leads a device here is asked of the halo role alone: of a program from before the question
nothing is known. If the read fails, the page says so and offers to read again. Members still lets the reader
make an invite. Computers waits for the answer before offering a line. The program that keeps the list also shows
which server to name and how to vote on it. Other pages lead there (`halo_role::link::MEET`).

An app or a node from before invites said where a computer is makes one that says it nowhere, and on a
network that names no server that one leads nobody. No page can ask how old either is, so it reads the
invite it was given (`says_where`), shows none that says nowhere, and says what to update
(`ui::says_no_where`).

A view keeps one `Meeting`, says where it is through `Meets`, calls `read` when its reader or network
changes, says beside what makes an invite where a device has to be (`ui::nearby`) while
`Meeting::names_no_server`, and draws `ui::elsewhere` below it, with the link to where a server is named. The
answer is read again as halo changes it, so the page turns to its usual self once a server is named.
`names_no_server` leaves out what is not known yet: a page keeps from making an invite while
`is_reading`. `Meets::way_was_read` runs when each read ends, including a refusal.

`invite.device` puts the addresses it knows then in the text. Keep `Meeting::way()` with the unfinished
request and its answer. It compares the full `Coordinators` answer, so a move from one server to another
counts too. If it changes before the press, discard that request or text and prepare a new link. Preparing
signs nothing. Never repeat a signature or replace an invite already made because the servers changed.
