# connect-view

Outside agents: a person connects an agent product they already use (Claude, ChatGPT, Claude Code, Codex, any other that speaks remote MCP) to this network as an agent account of their own, and disconnects it.

The page shows one row a product. A press opens what that product needs right under its row: the line to paste in a terminal, or the address to give it with its maker's page. Line and address are drawn whole, on as many lines as they take: a person may type them on another device, or hold what they copied against them. The first time, when connect runs on no computer of the reader's here, the row holds the way to Computers' page of connect instead, where its owner puts it on one (`halo/run/<program>`, under whichever program fills the halo role). Claude, ChatGPT and most others come in from the internet: where the page knows no address one of them reaches, its row takes the https address the person types, such as a tunnel's, and says how to make one. Products that cannot connect from here stand together with the reason. What is connected now stands below, each with Disconnect; accounts that share a name show their numbers, so nobody disconnects the wrong one. The person answers the product itself in the browser page the door shows and on the approvals card (`crates/app/connect/README.md`).

## Whose computer, and which address

connect requires the person to own the computer whose door a product signs in at, so the page offers only such a door. Two can answer the app: the one at the address it reaches the network by, and the one of the halo this computer runs for the network, its own node's or the app's. `computers-view` names both with their halo's key (`door`), and the program that fills the halo role says which computers the reader owns and whether connect runs on each. `src/ways.rs` decides from those alone:

- connect asks for grants on a halo, and what a program may ask of the halos of a network is the validators' vote. Until that vote allows all connect's code needs, connect works on no computer here, so the page says that first (a grant the code can do without holds nothing up): a voter gets Allow, which sends the vote (`computers-view`'s `vote`, with their yes on a computer of theirs that runs connect already, for which the app shows one card), and anyone else is told whom to ask. Once the reader's own vote is in (`Row::standing`), one line says the others have yet to join, and no button stands there.
- A loopback address serves products that run on this computer. Claude and ChatGPT call from their own cloud, so they need https; Claude, only at port 443, so beside a known address with another port it alone asks for one.
- An address the person typed (`ways::typed`) is theirs to know: no halo is told of a tunnel that leads to it. The page adds the door's path to it, and says it has not checked where it leads. One that cannot work says what is wrong with it under the field, and one that is not whole yet says nothing. The address is kept nowhere.
- It is asked for wherever connect runs on a computer of the reader's (`Here::Unled`, `Leads`): beside that computer, on a phone, or on another computer whose own address leads to no door. Where connect runs on none, the way to Computers comes before the field, and where no computer of the reader's answers this app either, one line sends the person to it.
- A tunnel to the whole port would open the network's reads to anyone who knows its address, so the row gives the one path to open and says why (`crates/app/connect/README.md`, Give a cloud product an https address).
- Plain http at another address serves none: no product sends its sign-in there. Nor does a node the app reaches through its coordinators while nothing answers as that node at its address (`HaloDoor::address` is none): no plain HTTP arrives that way.
- Of several, the one connect already runs on is taken, then this computer's own address, then a halo that outlives the app. The app says of each whether that halo ends with it (`HaloDoor::ends_with_app`): the one it runs itself does, a node's does not, and the row says so. An older app leaves that out, and the halo it calls this computer's is always the one it runs itself.
- On a phone a product that runs in a terminal has nowhere to paste its line, so the page sends the person to their computer.
- What connect does on a computer it does once that computer's owner has said yes to it by name. They give it on Computers' page, which says what it lets connect do there and what the computer's own `halo-node.toml` keeps back. Once connect runs there, the line or the field stands in the row by itself.
- A node older than the answer that names its halo, or a host without `chain.door`, gets one line saying it cannot connect here yet, never a line that would fail.

The line for a terminal names the network `<label>-<salt>`, as a link does (`ducklink`): Claude Code and Codex refuse the `#` the host's session carries in it.

The door at an address says who may use it nowhere on this page: that a product connected is its row under Connected, and nothing before that is claimed.

## Words

The page is drawn in its reader's language (`crates/sdk/view/README.md`, The language a view speaks), and `pack/` holds every sentence. What a write was refused with goes to the host's log, and the page says what to press again. It says so where it was pressed, under Allow or under the account that was to be disconnected, whatever the person has opened since. What the person turns down on the app's own card is no refusal: nothing is said of it, and the page stays as it stood.

One press is sent at a time, and it stays pressed until the page has read what came of it: Allow until the products stand in its place, Disconnect until its row is gone. The page asks where the reader's halos answer while the vote has yet to allow connect, so the products follow Allow at once.

Only another account or another network begins the page anew. While no account is told, what is open, typed and on its way waits for the one it is of. The same reader reached through another node keeps all of it too, and only the doors and the reader's computers are read again.

## By ear

Every row's Disconnect says whose it is ("Disconnect Codex"), since the word alone is the same on each. What an act came to is said once: that the agent is disconnected as its row goes, that Allow went through, or, over whatever is being read, that a press has to be made again. The line that says what stays is said as Disconnect opens it, before the second press.

## At rest

Every question the page asks stands on the node (`crates/sdk/view/README.md`, What changed), so it hears nothing until an answer it shows moves: whether connect runs here and at which code, the reader's own computers and where connect runs, who fills the halo role, and what is connected. The two doors are the host's to tell, asked only once the reader owns a computer here and again when an answer about one moves. Nothing runs on time.
