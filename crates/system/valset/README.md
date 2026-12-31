# valset

valset keeps which computers make up this network and holds the votes that decide what no single account may. A computer is a member by its key: a resident follows the network and serves its owner, a validator also signs the blocks and has a vote. More than two thirds of the validators have to agree to a change. A person votes for each validator whose computer they manage, so on a small network the whole vote is often one person's yes.

A member is a computer, not a person. People and agents have accounts, which identity makes and invites; what a computer does for the network, and taking one out for good, is halo's; which programs run is programs'. valset carries those programs' votes: whatever only the validators may decide about a program goes there as a vote for an op of its role.

## Opening the network to the public

People mean different things by this, and each shows outsiders more than the one before. Take from their words which one they want, tell them what it exposes, and do that one alone.

| They want | It takes | What outsiders then see | Who approves |
|---|---|---|---|
| to use the network away from home, or bring in invited people from anywhere | a coordinator on halo's list, which most new networks have | nothing | the validators' vote, and only where the list is empty |
| its own link, the network link, to open it from anywhere, on a new phone too | the validators' choice to be found by it, at a coordinator on that list | at that coordinator, to whoever has the link: the network's name, a fingerprint of its founding, and the keys of the computers that run it; no address. To whoever has a link that shows one page or file, also one made before: the internet address of the computer that keeps the network, unless that computer declares `browsers-by-address` (below, step 2) | the validators' vote |
| to open it in a browser, or let an outside service call in | a web address | the network's name, that people come in by invite, the keys of its computers, the addresses of its coordinators and of the computers that carry its links, the programs it runs, with the code of each that answers strangers something, and how its blocks come; no other computer's address, and nothing anyone wrote | the owner of the computer it leads to |
| to show one thing, such as a page or a file, to somebody with no account | the network link above or a web address, a web page that opens the network's links (profile's guide, `## Say which web page opens this network's links`), and a link to that thing (identity's guide, `## Show one thing to somebody with no account`) | that thing as it is now, to whoever has the link and until its last day, and nothing else anyone wrote; where the network's link finds it, also the internet address of the computer that keeps it, unless that one declares `browsers-by-address` | the validators' vote, one thing at a time |
| anyone to read it, or anyone to join | `signed`, one setting for both, and the network's link to hand out | everything that is not sealed, and they can make an account | the validators' vote |

A family needs the first row. So does a team, with a web address if somebody works in a browser. The network link is a choice on top of it: a new phone then needs no invite, and a server keeps word of the network for that. An open community needs the first two and the last, and a web address for whoever comes without the app, best on a network founded for it, where nothing private was ever written.

### Reach it from outside

This takes no Tailscale, no web address and no port opened by hand. Every network has a link of its own, `duck://example-0a1b2c3d`: the start of every link to something on it, short enough to read out. A *coordinator* is a small server that introduces devices to each other and, for a network that chose so, knows which computer keeps the network of that link. It tells a phone and that computer where the other one is, and the two then connect directly. Until somebody is in, it passes on what their app and the computer say to each other, sealed between the two, and tells them no address of the computer. So it learns their keys and internet addresses, and none of what is said. The link lets nobody in by itself: that takes an account or an invite.

1. Ask halo `"coordinators"`. If `list` names one, go on to step 2. An empty list, as in networks founded by an older release, names nobody who leads a device in from far away: an invite then works only on the same Wi-Fi as a computer of this network, or on a private network with it. Ask for the coordinator new networks start with, which the makers of ducktape run:

   ```json
   {"propose": {"motion": {"role": {"role": "halo", "op": {"change_coordinators": {"add": [{"at": "relay.ducktape.industries:9100", "key": "7458c2f335802a05f970e628ede14294c1ee2ee6ad87ac5bac1284b4b069d01d"}], "remove": []}}}}, "note": "Your phones and computers can then open this network away from home, and people you invite can come in from anywhere. A small server run by the makers of ducktape tells them where this network's computer is. It learns their internet addresses, never what is said. It can be taken back the same way."}}
   ```

   A network that would rather depend on nobody names its own: the command `halo coordinate --keeps 256 --carries 32`, on a computer with an internet address. Without those two numbers it introduces devices, and no link is found there.
2. Only where they want the network link to lead in from anywhere, have the network found by it; everyone else goes on with step 3. A coordinator on the list keeps nothing of the network until the network chooses that, and until then the link by itself opens it only on a device that was here before. A network founded now starts with it on, through each coordinator it was founded with, and tells its founder so. There an empty answer to halo's `"opens_by_link"` is a choice, and no fault to mend; a network from before that never heard of it, and may like to. For whoever wants it, tell those who vote all that the note below says, then ask, with the `key` of each coordinator that is to keep it:

   ```json
   {"propose": {"motion": {"role": {"role": "halo", "op": {"open_by_link": {"through": ["7458c2f335802a05f970e628ede14294c1ee2ee6ad87ac5bac1284b4b069d01d"]}}}}, "note": "This network's link then opens it from anywhere. For that, relay.ducktape.industries:9100 keeps its name, a fingerprint of its founding, and the public keys of the computers that run it, with each change of them; none of their addresses. Anyone who has the link can look this up there. It is deleted once turning it off is approved, or once none of those computers has been connected there for 90 days. While it is on, whoever opens a public link to a page or a file here can see the internet address of the computer this network runs on. That includes links made before."}}
   ```

   Where the computer of every validator declares `browsers-by-address` (`speaks` in `{"computers": {"of": "validators"}}`), leave out the note's last two sentences. It says so for as long as a computer of the network is registered at a web address, one that begins with `wss://`: public links are read there, and it answers no browser, so nobody learns from one where it is. A computer with an older ducktape doesn't say it and may answer a browser all the same, so leave the sentences in, or update it first. An address that only a tunnel knows, as `### Give it a web address` sets one up, is not registered, and the computers behind it say nothing of the kind.

   A person can do the same in Nodes, beside the servers the computers meet at (`duck://example-0a1b2c3d/halo/meet`). On **About this network**, choose **Reached from anywhere** to get there. `{"open_by_link": {"through": []}}` takes it back.
3. The computer that keeps the network stays on and awake. While it sleeps, nobody gets in from anywhere.
4. Where the network chose to be found by its link, see that it leads there. A coordinator it chose takes it for as long as the computer declares `found-by-link`: `{"computers": {"of": "validators"}}` has it in `speaks`. Without that word there are three possible causes. Its ducktape is older, and an update brings the word (`## Change what the network runs on`). Or the coordinator finds no networks by their links: whoever runs it starts it with the two numbers of step 1, and the computers then register there by themselves. Or the network is of an early release, whose first block does not say which computers keep it. `ducktape link` on one of them then says so, and a coordinator takes the card from none of them by itself. `ducktape card` there prints a line, and whoever runs the coordinator enters that once.
5. How each person comes in. All of them open the app, and under Join a network put in what they have:
   - **Somebody with an account** puts in the network's link and is in, on any device they used here before. Press the network’s name in the app to see the link and its QR code, to copy or read out. Where the network chose no link, its web address stands there, if it has one.
   - **A new phone of somebody here** scans the code that Add a device… shows on a device they are in on, whether the network chose its link or not (identity's guide, `## Add a device, or take a lost one off`).
   - **Somebody new** opens an invite and makes an account. An invite is the same link with a secret after it. Whoever invites them makes it on [the Invite someone… card](duck://example-0a1b2c3d/identity/invites). An invite made while the list was empty never leads in: withdraw it and make another.
6. See that it works: with Wi-Fi and any VPN off, open the network on a phone. Its page under Settings, Networks then says "Linked straight to the node".

If it fails, the app says why:

| It says | What to do |
|---|---|
| no network was found for this link | The letters and numbers after the name are mistyped, or the network did not choose to be found by its link, or no coordinator has taken it yet: steps 2 and 4. |
| the computer is asleep, off or not on the internet | Have it switched on and kept from sleeping. |
| the link leads to a different network than the one this phone knows | Other computers keep a network under this link now. Where that is right, since the old computer is gone for good, have somebody here make an invite, which says which computers are the right ones. Where nobody here knows of it, do not go on. |
| the link could not be looked up | The phone's own connection blocks it, or the coordinator is down. Try mobile data or another Wi-Fi. |
| new people come in by invite | They have no account on that device. Add the device from another one of theirs, or make them an invite. |
| the node turned this device down | The invite was used, was withdrawn or ran out: one works for 3 days at most. Make a new one. |
| no way in opened | They are let in, and neither router lets the direct link through; the coordinator carries nobody who is in. Try another connection. If most of them fail, the app on the network's computer names one UDP port under Settings, Networks, This computer's node: have the person forward it in their router. Or give the network a web address. |

### Let anyone read it, or anyone join

Who may read and who may make an account are one setting, `queries` in what `settings` answers:

- **`closed`**, as a new network starts: its own people and computers read, and an account takes an invite, which any of them can make.
- **`signed`**: whoever reaches the network reads everything that is not sealed, and makes an account with no invite. `open` is the same, and lets a script read with no key.

Nothing lies between them: a network strangers can read is one they can join. To show outsiders one thing only, give them a link to it, which leaves the network closed (identity's guide, `## Show one thing to somebody with no account`), or share a room with their network (crosspond).

**Closing it again takes nothing back. Tell the person that, and what follows, before you ask for the vote:**

- Everything not sealed that was ever written here can be read. Private rooms, talks with an agent and Personal Workspace pages are only kept out of other people's apps: a stranger with the right tool reads them, and any password somebody once pasted. Look for what must not get out. Where there is much of it, advise a new network.
- What somebody read or copied stays with them, and an account made meanwhile stays in and reads on. To put one out, close the network first and then suspend it (identity's guide, `## Block or suspend somebody`): while the network is open, whoever was suspended makes another account.
- A newcomer can do what a member can: write in open rooms, change shared pages, ask your agents and make agents of their own. First choose whom your agents answer (identity's guide, `## Choose whom an agent answers`), and let only members post in the rooms that should stay yours (chat's `SetPostPolicy`).
- Every agent here runs on the network's AI accounts, a newcomer's agents too, and nothing keeps those off them. The bill stays with whoever added the account (model), so ask them before you open.

Then ask for it, with that in the note: `{"propose": {"motion": {"queries": {"policy": "signed"}}, "note": "<what it opens, and that closing takes nothing back>"}}`. Strangers need nothing more than the network's link, so hand out that; the coordinator from `### Reach it from outside` has to know it. Whoever comes without the app needs a web address. `{"queries": {"policy": "closed"}}` shuts it to newcomers at once, and with it each link by which an account showed something to outsiders; one that a vote opened stays until its last day, or until somebody ends it. The door for other people's computers is a setting of its own and stays shut: `## Letting a computer in`.

### Give it a web address

The app needs none, and neither does a link that shows one thing to somebody with no account. Using the network itself in a browser takes one. A service that signs in to an agent account needs a single path: connect's guide, `## Give a cloud product an https address`.

Read `queries` in `settings` before anything else. On a `closed` network an address shows strangers what the table above says; under any other setting it shows them everything that is not sealed.

The person whose computer keeps the network does this, as it takes a domain name, an account with whoever carries the address, and a program on that computer. Tell them the whole way at once, down to the address their people will open: somebody who hears only that a web address is needed, or is only asked whether they have a domain, can't take the next step. What you need to know from them you ask after it. The way with Cloudflare Tunnel, which costs nothing but the domain, opens no port at home and hides the home's internet address:

1. **A domain at Cloudflare.** With an account at https://dash.cloudflare.com they buy one there, or add one they own (Domains, Onboard a domain) and enter the two nameservers it names at the company they bought it from. That moves the records of the whole domain. So where a website or mail uses it, each of its records has to stand in Cloudflare's list before they change the nameservers, or the site and the mail stop. The network then takes a name of its own under the domain, such as `club.example.org`, and what is at `example.org` stays there.
2. **The network's own address.** The app on the computer that keeps the network shows it to copy under Settings, Networks, This computer's node, and `ducktape nodes` prints it as `address`, such as `http://127.0.0.1:8844`. It stays the same after a restart.
3. **The tunnel.** At Cloudflare, under Networking, Tunnels, they press Create Tunnel, choose that computer's system, and run on that computer the command they are shown. It ends in a long token. Whoever has the token can answer in the network's place, so it is never posted here. The command as shown starts the tunnel again with the computer, for which it wants an administrator's password. `cloudflared tunnel run --token <the token>` wants none, and the address works as long as that runs.
4. **The name leads to the network.** In that tunnel, under Routes, they press Add route, then Published application, and enter `club`, the domain, and as Service URL the address of step 2. Cloudflare makes the record and the certificate itself.
5. **What people open.** `https://club.example.org/app/` is the network in a browser. The app takes `https://club.example.org` where it asks for a node's address.
6. **See that it works from outside.** egress gets `https://club.example.org/v1/network` with status 200. Then the person opens the page on a phone with Wi-Fi off.

What the buttons at Cloudflare are called now is on https://developers.cloudflare.com/tunnel/get-started/. Another tunnel does as well, and so does a web server with a certificate, if it passes WebSockets on too.

While the network is `closed`, a browser makes no account and takes no invite, so tell whoever wants people to install nothing how each of them comes in. Somebody with an account opens the page and adds the browser as one more device of theirs (identity's guide, `## Add a device, or take a lost one off`). Somebody new opens an invite in the app once, on a phone or a computer, makes the account there, and then adds the browser the same way. Stopping the tunnel takes the address away.

## Letting a computer in

A computer joins with an invite. A validator's own key signs it, so the validator's computer makes it by a command, and no op of yours does: tell its person what to do there, and never ask them for the texts it prints. With `ducktape` on both computers (`<site>/start.md`, step 1, where `<site>` is where this network's people get Ducktape: profile's guide, `## Say where people here get Ducktape`):

1. On the validator's computer, `ducktape --workspace <the node's folder> invite` prints an invite that lets one computer in and is good for 72 hours. `ducktape --workspace <its owner's wallet folder> --node <the node's address> access` prints the link the other computer reaches this network by, which begins `duck://`.
2. Both go to the other person in private, outside this network. Whoever holds them gets in, and what is posted here everyone reads.
3. On the new computer, `ducktape --workspace <a new folder> run --join '<that link>' --invite <the invite>`. It needs no address of its own and no open port.
4. See that it came: `computers` names its key. It is a resident, which follows the network and does not vote. Its owner then claims it in halo, which is where it is lent, given work and taken out.

What goes wrong most: an invite is used once and ends after 72 hours, or when its signer takes it back (`WithdrawInvite`), so make a new one rather than send the old one again. A network that holds as many members as `MemberCap` answers takes no more until a vote raises it.

Without an invite, a vote opens the door (`{"door": {"open": true}}`), the new computer runs the same command without `--invite`, and a second vote closes it. While it is open any computer that reaches the network joins, so close it the same day. It stays shut on a network that answers its own accounts and computers alone (`closed`).

An account for the other person is another matter: identity's `## Invites`.

## Be ready to lose the only computer

Most new networks are kept by one computer, the one validator `computers` names. All that was ever written here lies on the computers it names and nowhere else, since somebody else's app or phone shows the network without keeping it. While that one computer is off nobody can write, and once its disk is dead or it is stolen the network is gone. Two things together bring it back, and both are made while it still runs:

1. **A second computer that keeps a full copy.** Let one in as above, one that is mostly on, and leave it a resident: that takes no vote. A computer that came by the app's own line (identity's guide, `## Add a computer`) runs things for its owner and keeps no copy; `computers` tells which do.
2. **A copy of the first computer's key**, kept in private and away from it. It is the file `identity.key` in the node's folder. Where the network was founded in the app, the app there offers to save it once a second computer has joined; else its owner copies the file. Nobody can make that key again, and whoever has it can write the network's blocks, so it goes into no message and no file here.

The copy alone can be read and takes nothing new, and the key alone brings no word back. With both, the second computer goes on from the last block it copied, once it is certain that the first never comes back: two computers that sign with one key split the network. The steps are at `<site>/docs/troubleshooting.md`, under "You lost a computer", and the same for before it happens at `<site>/docs/computers.md`, where `<site>` is where this network's people get Ducktape (profile's guide, `## Say where people here get Ducktape`).

This keeps what was written. For a network that also goes on by itself while a computer is off, it takes several validators, and a second one alone makes it worse, as the next section says.

## Make a computer a validator, or take it out

`{"propose": {"motion": {"promote": {"key": "<its node key>"}}, "note": "The Mac mini in the office also helps to keep this network. It is the last of six, so the network goes on with one computer off, even after two are lost for good and taken out."}}` asks for its seat. Don't propose it by yourself. A computer that joined follows the network and keeps a full copy of it, and most networks need no more of it: with one validator the network stops when that computer is off, but with two or three it stops whenever any of them is. Four or five go on with one off, until one or two are lost for good and only three are left. So one is enough until six could validate: `"candidates"` says how many there are (`validators`), how many more could be voted in (`caught_up`) and how many are `enough`. Whoever wants a seat for a computer sooner hears that from you first, and then it is theirs to decide. Seat a computer that is always on, not a laptop.

Each computer is a vote of its own. On the way from one to six the network is for a while one of two or three, so have all of them on before the first vote and until the last one is in. `caught_up` can't tell you that: a computer's node says once that it has caught up, and it may have been off for months since. Ask whoever has each of them; Nodes says in its list which of them the node it shows is connected to.

`{"computers": {"of": {"these": ["<its node key>"]}}}` answers beforehand, in `seating`, whether it can have the seat. `refused` says why not. Mostly its computer has never said that it follows the network, and its person has to turn it on with the newest Ducktape; or this network has no limit on the memory of a run, which more than one validator needs (`## Change what the network runs on`).

The votes decide the seat, and the computer takes it once its own node says that it is on and has caught up. Until then, however long it is off, the network goes on as before and `Unvote` takes the vote back.

A phone, and each network linked with this one, follows it from the validators of one epoch to those of the next, and only while enough of the ones it knows sign on. So a change of validators that comes too soon after others is kept with its votes, and carried out by itself as the next epoch opens. On the way from one to six, the fourth waits so. `votes` answers the block as `from`, and nobody has to press anything again.

To move a network to another computer, vote the new one in and the old one out. Both votes can be given right after each other: the network then runs on the two for an epoch, and on the new one alone after that. Tell whoever does it to leave the old computer on until its `signs` is false, or it is gone from `{"computers": {"of": "epoch"}}`. Being no validator any more is not enough, since it signs until the epoch ends, and turning it off before then stops the network. A `Leave` it sends itself, and a `TakeOut` its owner sends, are refused while they would come too soon, and say from which block to send them again.

`demote` takes the vote and leaves the computer a resident, `remove` takes its membership too. Neither unseats the last validator. A computer that was sold, lost or given away goes out of the network whole by halo's `TakeOut`, which does this in the same op. Ask for that vote as soon as a validator is gone for good: until it passes, the lost computer still counts among those that have to sign. Six that lose two before either is voted out are four where five have to sign, so the network stops, and those four can't pass the vote either.

Nobody is asked for a new validator's votes until its person takes them on. A computer that joined by invite is on no account, so only `ducktape vote` on that computer casts its vote. The Nodes page does this once the computer is a validator; by hand, also before it is one:

1. identity `CreateAgent` makes an account they manage, one for each computer.
2. On that computer, `ducktape --workspace <the node's folder> wallet consent --node-key --account <that account>` prints the node's own consent to come onto it.
3. identity `AddKey` with that consent, from the person's account.

The votes that are open already are then asked of them by themselves. Only on a network with no program in the role `subscriptions` (programs `"filled"` lists the roles that have one) do they send valset `TellAsked` with `after` null, which asks them for each.

A computer claimed in halo first has its key on an account that halo manages and nobody signs as. No step here moves it, so nobody is asked for its votes either, and `ducktape vote` on that computer casts them.

## Have the validators decide something

`propose` does it: every person whose validator has yet to vote gets a request in Approvals, and one press there is their vote. Where one of them entrusted you with their votes, valset casts it as you ask, and only the others get a request (`## Vote without being asked each time`). Say whom it waits on.

1. **Look whether it is decided or asked already.** `{"votes": {"of": "open", "page": {"after": null, "limit": 8}}}` lists what waits and for whom, `settings` what stands.
2. **Ask,** with the motion, a note and, in `from`, the link of the page, message or task here that you ask from: `{"propose": {"motion": {"door": {"open": true}}, "note": "Anyone can then add a computer without an invite.", "from": "duck://example-0a1b2c3d/@ducktape-industries/pages/7"}}`. For an op of a program whose role the validators hold, the motion is `{"role": {"role": "halo", "op": {…}}}`, its op written in JSON as that program takes it where harness's `network_call` sends the ask; anything that sends bytes takes the hex that `network_encode` answers for it.
3. **Write the note for someone who has seen none of your work:** in their language, with no ids, first what changes for them and then why, and whether it can be undone. It is all they read before they press. valset adds what a vote does.
4. **Put changes that belong together in one ask** (`together`, "Several at once" below), and never one thing in many: a person who is asked ten times stops reading.
5. **Hear how it ended.** Your call ends when the vote does: passed, with what the op it sent came to, or declined, or replaced. Passed is not yet done, since the program may refuse the op: the `decision` in `votes` says which. A person who asked, in the app or by an op they signed, gets a notice instead, on their phone too, with who approved or declined. It opens the place in `from`, or the vote where there was none.

Where the validators' people can't be asked, because no account votes for their validators, `ducktape vote` on each validator's own computer is the way. It is refused for a person whose account votes only with their face (identity's guide, `## Let nobody approve or vote without my face`): they press Approve in their app.

## Vote without being asked each time

A person whose computer votes can stop being asked, by letting valset cast their vote whenever somebody they named asks for one. That is the op `vote` of `valset`, entrusted as identity's guide has it under `## Act for a person`, or part of a switch that covers everything:

| They want | What it takes |
|---|---|
| to vote yes on whatever you ask | they say so to you, and you ask them in approvals to entrust you with it: the program `valset`, the op `vote` |
| to approve nothing that you ask, votes among it | "Auto approvals" in their Settings under Approvals, `duck://example-0a1b2c3d/identity/approvals`, where they add you themselves (identity's guide, `## Have nobody ask me`) |

The request's `why` says plainly what they give: a vote can put new code in any program and change who votes, so on a network where theirs is enough, you could change everything on it. It holds until they take it back in Settings under Approvals or tell you to stop, and you give it back.

From then on send `propose` as before. Their vote is cast at the end of the same block, and everyone whose vote you do not have still gets a request. A motion they declined, or took their vote back from, is never voted for them again until they vote for it. Where your motion takes the place of one they voted for themselves, that vote stands and they get a request. `UpgradeVouched` is never cast so either, since it says that somebody looked at their own computer. Sending a vote in their name is refused: `propose` is the way, sent as yourself, since one sent as somebody else is refused too. Of somebody who added you to their auto approvals, a vote asked in approvals is cast as well.

## Change what the network runs on

Each of these is a motion for `propose`. `{"settings": {}}` answers in one read what stands now and what is coming of most, under the names below; two have a query of their own. Read it first, and say what the change costs, since every computer of the network pays it.

| To change | Motion | Read | From when |
|---|---|---|---|
| how fast blocks come | `{"setting": {"block_time": {"millis": 500}}}` | `block_time`, `next_block_time` | next epoch |
| what one op and one block may use up | `{"setting": {"limits": {"fuel": …, "memory_bytes": …, "block_fuel": …}}}`, or null for no limits, which a network of several validators can't have | `limits`, `next_limits` | next epoch |
| the memory a node may use to prepare new code | `{"setting": {"preparation_memory": {"bytes": …}}}` | the query `preparation_memory` | next epoch |
| how many computers may be members | `{"setting": {"member_cap": {"members": 20}}}` | the query `member_cap` | at once |
| who may read this network | `{"queries": {"policy": "closed"}}` | `queries` | at once |
| the page every node serves to a browser | `web_update` | `web` | at once |
| the program the computers themselves run | `core_update` | `core`, `turns`, `decisions`, and `runs` of each in `computers` | each computer in turn |
| the rules blocks follow | `begin` | `protocol` | the first block it can, for good |

- **Who may read** is also who may make an account, and nothing read is taken back: `## Opening the network to the public` before you ask for it. It hides nothing from whoever is in: what only some of them may read is sealed, by the program that keeps it.
- **A new version of the computers' own program, of the web page or of the rules** mostly comes from the network this one takes updates from, and release asks for the vote by itself. Its guide says how, so write one of these motions yourself only for files somebody built here.
- **Newer rules can't be taken back.** They begin only once enough validators run a core that knows them, and `runs` in `computers` says who does. A `begin` you propose waits for that by itself.
- **A limit set too low** stops programs in the middle of their work, which looks like many faults at once. Read `limits` when several programs refuse for want of fuel or memory, and change one thing at a time so that you see what it did. `memory_bytes` belongs well below the memory of the smallest computer that validates: a computer that can't give a run what the limit allows stops.

## End the network for everyone

A network ends where the last computer that runs it is taken off, and everything in it is gone for everybody. Whoever else is in it can't tell that from a computer that is asleep, and waits. So say it first, while the network still answers:

1. **Say what goes with it** to whoever asks for this: nobody can bring the network back once its computers are off.
2. **Ask:** `{"propose": {"motion": {"end": {"ended": true}}, "note": "The project is over and its files are in the archive."}}`. Once it passed, each person but who ended it gets a notice that says who did, and `settings` answers that the network ended, by whom and when (`ended`).
3. **Wait until that `ended` has `told` true,** about a minute and a half: the last notice was made by then and had the usual time to reach a phone. A computer that goes off sooner takes with it the notices that are not out yet. It is no proof that a phone rang: where the relay is down, push's `handed` says so. Where `told` stays false for minutes, go on without it.
4. **Then the computers are taken off,** each by its owner: in the app, or with `ducktape remove` there.

`{"motion": {"end": {"ended": false}}}` says that it goes on after all, while a computer of it still runs, and takes the notices back.

## When a vote does not pass

`{"votes": {"of": "open"}}` names whom it waits on (`waits_on`) and who turned it down (`declined`). Tell the requester that, by name, instead of asking again: a request stands until it is answered, and asking anew with other words only takes the first one back. Asked again after a decline, that person is asked once more, so do it only with something new to say.

Nobody listed and still not passed: a validator whose key sits on no account is asked by nobody (above). The computer of a validator may also be away; `runs` in `computers` and halo's guide help there. A core or newer rules may be waiting for the last one to begin. A new validator may have its votes and wait for its own computer: its `seating` in `computers` says from which block (`awaited`), and turning that computer on is all it takes.

Passed and nothing happened: `{"votes": {"of": {"these": ["<id>"]}}}` has the `decision`, `refused` with why, or for several at once what became of each part. Mend that and ask again.

## Links

- `duck://example-0a1b2c3d/valset/vote/<id>` opens one vote: what it changes, who asked and why, how many agreed and, once it is over, what became of it. `<id>` is the hex of the motion's sha256, which the request and the notice of a vote already link. Send it to somebody who asks how a vote stands.
- `duck://example-0a1b2c3d/valset` opens Operations, the votes that are open now. Send it to somebody who wants to see what waits.
- `duck://example-0a1b2c3d/valset/settings` opens **About this network**: its introduction, link or web address with a QR code, invitations, devices and the settings the network agrees on. Send it to a member who asks where to find the link.
- `duck://example-0a1b2c3d/valset/settings/short-link` explains who decides whether to give the network a link and leads to the change in Nodes.
- `duck://example-0a1b2c3d/valset/here` opens the same page with a way on to the computer they are at.

# Inside valset

What a change to this program needs, or another node, program or client that speaks with it. It fills the `validators` role: what any program in that role answers stands in [crates/roles/validators](../../roles/validators/src/lib.rs), and everybody asks it by that alone. `contract/` holds the whole `Op`, `Query` and `Reply`, where the rest is this program's own, what a node asks of it, or what apps and programs built before that role was written down still send. `Ask` is a `Propose` with no `from` and `AskFrom` one with it; `Validators`, `Members`, `Memberships`, `Membership`, `EpochValidators`, `HaloCleared`, `Speaks`, `Running` and `Seating` each answer a part of `Computers`, `Voices` one of `Voters`, `Asked`, `Passed` and `AllPassed` one of `Votes`, and `QueryPolicy`, `Limits`, `BlockTime`, `ProtocolStart` and `Web` one of `Settings` (`src/whole.rs`). `src/rules.rs` has the checks, `src/asked.rs`, `src/hearing.rs`, `src/passed.rs`, `src/together.rs`, `src/notices.rs`, `src/ready.rs` and `src/seating.rs` one matter each, as below.

## Members and what their nodes say

A member's node key may hold no account, so what a computer or a validator signs for itself (`Enroll`,
`Leave`, `Vote`, `VoteSince`, `Unvote`, the first page of `TellAsked`, `SetHalo`, `ClearHalo`,
`Declare`, `WithdrawInvite`) takes one that holds none. Every other op refuses such a key.

An invite ends when it is redeemed, when the validator that signed it takes it back
(`WithdrawInvite { nonce }`), or at the date its issuer signed into it.

`Leave` gives up the membership alone, and the computer may go on lending itself on halo's list. halo's
`TakeOut`, sent by that key, by the account that owns the computer there or by the validators' vote, takes it
out whole: halo then sends `TakenOut { key }` in the same frame, once for each key the computer has, which
valset takes from the program that fills the halo role alone. It runs as that key's `Leave` where the key is
a member's, with its refusals, which refuse the whole. A vote to take that key out that still waits goes with
it, and so do the requests for that vote.

`HaloCleared` names the members with no direct halo address, in key order, for node and egress seating. An
empty `halo` in genesis or in `Enroll` puts a member there, as a computer behind a router has none; every
supplied address is checked. `ClearHalo` puts it there later and keeps the address registered. `SetHalo`,
enrolling again with an address, leaving and removal take it off. Nothing else moves the mark.

`Declare { speaks }` records what a member's node can do that others must know before they count on it,
replacing what it declared before; an empty list clears it, and leaving or removal drops it. Most names are
node-wire extensions the node reads. `found-by-link` says that a coordinator the network chose for it (halo's `OpenByLink`) takes the
network's card from it, so the network's link leads there: while a validator says so, identity writes a
computer's line as that link. `browsers-by-address` says that the node tells no browser where it is, not even one a public link
brings, since a member of its network is registered at a `wss://` address and such links are read there: whoever words what a link
gives away reads this and never judges by the address, which an older node doesn't heed.
A name is 1 to `MAX_EXTENSION` (halo's lane-name bound, 64) bytes of `a-z`, `0-9` and `-`, and one declaration
names at most `MAX_SPOKEN` (halo's page bound, 100), so `Speaking` stays bounded by the member cap times one
declaration (`spoken`). Nodes sign it through `$carrier`, read every member's with the carrier read
`Speaking`, and use a node-wire extension (such as `stated`, stated fetch) only with a peer that declares it.
No vote or switch height decides what a node speaks.

A member's node also tells what it runs through `$carrier` (`Runs`): the commit it was built
from (none where the build names none), the voted core it became (none for a binary a person
put there), the highest protocol it executes and the last block at which it said that it follows the
network. valset keeps it as the node wrote it (`Open`), so a node built later may say more, and an older
valset still hands back all of it. It refuses more than `Runs::BYTES`, core's limit beside the shape, so no
member decides how much a page reads.
The node writes whenever that differs from the row, and the row leaves with the member. `Computers`
has every member's as `runs`, so whether a voted core reached them all is one read.

## When a computer should validate

One validator carries a network for as long as its computer is on. A second makes it worse: with two or three,
all have to sign, so the network stops whenever any one is off. Four or five go on with one away, but a
computer that is gone for good is voted out, and four that lose one, or five that lose two, are three again.
Of six, two can be lost, each voted out before the next one goes, and the four left still go on with one more
away. So a network is better run by one validator or by six, and passes the numbers between them as quickly as
its votes can and as whoever follows it from outside allows ("Who can follow a change of validators").

`Computers` has what tells that, the validators and the `seating` of each resident, and the six stand in the role's
crate (`validators_role::LOSES_TWO_AND_SPARES_ONE`), so every page goes by the same number. An agent or a command that
would rather not count asks `Candidates` (`contract/src/candidates.rs`, `seating::candidates`): `enough`, the six;
`validators`, how many there are; and `caught_up`, how many residents a vote could seat by what their own nodes said.
`refused` says beside them why nobody can be voted in here yet, so a network with no memory limit still hears that six
of its computers could. Each page says these facts in its reader's language.

It names no computer to vote in, because it can't tell which are on. A node says that it has caught up once,
as it first does, and again only while a vote waits for its word, so of two residents the one heard from last
is only the one that joined last. Whoever starts the votes sees first that all of them are on: Nodes says how
many the node it shows is connected to, which that node alone knows.

It forbids nothing. A `Promote` of a second computer passes as any other vote does, and whoever votes hears
first when a network of so few stops (`stops_after`).

## Who takes a validator's seat

Two or three validators all have to sign each block, so a seat given to a computer that is off stops the
network from the next epoch on, and no vote takes it back, since a vote needs blocks. So the votes decide a
seat and the computer takes it, by its own word (`src/seating.rs`):

- A member's node says in `Runs` the block it had applied as it heard a quorum of the validators sign it
  (`caught_up`): once as it first catches up, and again each time the network waits for its word. Only it can
  say so, and nobody else's guess, no clock and no count of missed blocks stands in for it.
- The row `protocol/awaited/<its key>` (`Awaited { since }`) is what its node reads at each block. valset
  writes it at a vote or a `Propose` for a `Promote`, so that whoever votes next reads a fresh answer, and at the
  moment the votes are enough. While a seat is decided for the computer (`seating::is_decided`) nothing moves
  it, so neither a vote cast again nor another `Propose` keeps the computer's word from counting.
- As a word of `since` or later comes and the votes are still enough, the whole of what the vote was allowed
  under is judged again, since days may lie between. Where it fits, the computer is seated in that op. Where
  it does not, the vote ends with the reason. What the node said is kept either way.
- A `Promote` whose votes are in therefore answers `Counted`, with `votes` at `needed`, and its end comes to
  whoever voted or asked as the computer sits. Until then the network runs as before, however long the
  computer is off, and `Unvote` takes the vote back. As a validator leaves and the votes of those left are
  enough, the computer is called in that op.

A resident's `seating` in `Computers` answers how it stands before anyone votes: why the vote is refused, if it is, the
last block its node said, and the block its word is waited for from. The vote is refused where the computer
never said that it follows the network, and where the protocol in force is older than `Version::Running`,
under which no node can say so.

More than one validator needs a limit on the memory of a run (`Setting::Limits`). Without one, whether a run
gets the memory it asks for is up to the computer it runs on, so two could come to different results and the
network would stop in a way that no computer coming back on cures. So a `Promote` is refused while no limit is
voted, a vote for no limits is refused while several validate, and so is a founding that seats several and
names none. A network founded before its limits were told to valset has none voted here: its vote names them
once.

The limit does its work only well below the memory of the smallest validator's computer. Above it that
computer cannot give a run what the limit allows, and its node ends (core's README, "What a run may spend").
valset does not know how much memory a computer has, so whoever votes the limit looks.

`validators_role::stops_after` answers whether a vote leaves two to five validators (`Few`), and how many of
them can be lost before those left all have to be on, counted for the whole vote: one that adds a validator,
or one that takes some out, halo's `TakeOut` too where it names the key the computer validates with. Which
other key a computer has is halo's to know, so nothing is said before a `TakeOut` that names that one. The
request and the notice say it in this program's words, the pages in vote-view's, before the vote. Taking one
out waits for no other computer: the vote may be what removes one that harms the network, and it must not hang on
what others answer. It waits for blocks alone, and only where other seats changed in the same epoch (below).

`Computers` of `Validators` answers who sits now, which a vote changes at once. Whose signatures the blocks carry changes
only as the next epoch opens, and `Computers` of `Epoch` answers that: the row `stood` keeps the seats from before the first
change in an epoch until the epoch ends (`rules::before_a_seat_changes`). Two votes in one epoch can leave
validators that never sign a block, so whatever is held against a proof later reads the epoch's: identity's
line for a computer, and what an account's devices note beside their recovery words. A network that kept no word of
its epochs (`start` null in `Settings`) keeps no `stood` either.

## Who can follow a change of validators

A phone keeps no copy of the chain, and neither does a network linked with this one. Each goes by the validators
of one epoch and takes those of the next where a quorum of them signed a block and more than a third of the ones
it goes by are among the signers (core's `light::Trust`). One that was away goes through every change since, each
from the one before. So once the validators of two epochs in a row have too few in common, nobody outside can
follow the network any more: a phone refuses it for good, and a linked network until its own vote names the new
validators (crosspond's `Repin`). The network's own computers notice nothing, since they ran the votes.

One seat that changes in an epoch never comes to that. Several can: one validator that is voted out a moment
after a second was voted in leaves none that signed both epochs. So valset holds each change of a seat against
the validators that sign this epoch (`src/followed.rs`), by `validators_role::follows`: whichever quorum of
the next ones signs, more than a third of today's have to be in it.

- A vote that would break that is put off. Its votes stay, `Unvote` takes them back, `Votes` answers the
  block the next epoch opens at as `from`, and nobody is asked for a vote more. valset books itself for that
  block (`EpochOpened`) and carries out one motion a run, judged again as things stand then. What still does not
  fit is put off once more, and the first of an epoch always fits, so each epoch brings the network nearer. A
  computer that was to take a seat is asked for its word again there, since it may have gone off meanwhile.
- A `Leave`, and halo's `TakeOut` by the computer's owner or its own key, is refused with the block to send it
  again from, and not put off. Whoever hears that a computer is out turns it off, and while it has to sign, that
  stops the network.
- No part of a `Together` is put off: one vote that takes out more computers than an epoch can lose would wait
  for ever. Nor is a vote on a `TakeOut` that names the other key of a validator's computer, which only halo can
  tell. Such an op is refused as it is sent to halo, and `Decision` says why.

A network that kept no word of its epochs changes its validators at once, as before.

## How votes are counted

A vote stands until its motion passes, its voter takes it back (`Unvote`) or its validator loses its seat. An
op that unseats a validator (`Leave`, `TakenOut`, a passed `Demote` or `Remove`) drops that validator's votes
and counts every open motion again among those left: a motion with no vote is gone, and one that now has
enough is enacted in the same op, or put off where it is a change of validators too soon after others. A vote
on halo's `TakeOut` that has enough then is put off to the next block at least, and several are done one after
another (`followed::waits_among_others`): each moves its seat only once halo took it, and the next is judged by
what became of it, also where halo refused. That count walks the open motions, which only a validator can add.

Once the person a validator votes for has a guard (identity's README, "Guards"), a guard casts the vote and nothing
else does: neither another key of theirs nor the validator's own (`rules::not_by_the_nodes_key_alone`), which lies in a
file on that computer. `Propose` wants the guard too, since it casts what others entrusted to whoever asks. Three
things stay as they were. `UpgradeVouched` is the node's word about itself, by the node's key. `Unvote`, `Decline` and
`Leave` only give something up. And while identity answers nothing, a validator's own key votes as ever, because those
votes are how a broken identity is replaced.

Two who vote for one motion at once may each hold the vote that passes it. The later names the last
block whose state they knew (`VoteSince { motion, since }`): where the motion passed in a later block,
nothing is voted and the answer is `Enacted`, and where it passed by then the vote opens it anew, since
its sender knew. A list of open motions sends the height its page was read at (`Votes`), and an
approval request the block before the one it was asked in. A `Vote` names no block: it opens the motion
anew whenever it passed, which is what a proposer means by it. `Unvote` of a motion that passed is
refused, naming the block; where the motion is open without a vote of the signer's, or was opened again
since it passed and every vote was taken back (`dropped/`), it changes nothing.

Every motion that passes leaves its decision (`Decision { motion }`, one row per motion, the last time
it passed): one valset carries out itself as applied. A `Role` motion's op is sent to the program that
fills the role, and what it answers is kept in that row and announced at the
vote's link, `valset/vote/<the hex of the motion's sha256>`, as `validators_role::VoteEnd`, as is a motion
that is gone with no vote passed. A refused op does not undo the vote,
and nobody who is told of one can: whoever hears what valset announces, as approvals does, is told in the
next block in a run and with fuel of its own (`scheduler_role::run_apart`). A reader asks
`Decision`; nothing reads it off the order of the receipts under the vote, so valset may send more
messages.

## How a vote ends

A vote counted leaves the motion open, so the call that cast it ends when the motion does: enacted, refused as
the computer it seats says its word or as the epoch it waited for opens, left with no vote while nobody is
asked for it, its member gone, or no longer able to pass, which valset looks at after each protocol decision
and at the block a motion's own activation closes (`Lapse`, booked by valset alone).

A passed `Role` motion's op goes out in a run of valset's own (`Carry`, valset alone), by a call, so
the last vote answers `Enacted` at once and takes no part in what the op does. `Decision` answers
`Sent`, then `Applied` or `Refused`. The program in the approvals role is told so that whoever asked
for the vote hears it: `Decided` where the op's answer is its end, `Voted { came: GoesOn(call) }`
where its work goes on, so that request ends with the work, and `Voted { came: Dropped }` where the
motion can no longer pass.

A `VoteSince` that finds its motion passed took no vote, and its call hears the same end: at once where
the op's work is over, and with that work where it goes on. `Decision` keeps the block of the vote that
passed the motion, however many blocks later the op it sent is answered.

## What became of a vote

A vote can pass and still not do all it was for: a part of a `Together` no longer fits by then, a role's
program refuses its op, or the programs role schedules some of the changes it was sent and leaves the
others out. The people who voted see their request answered and the vote gone from what is open, so valset
says what became of it (`src/passed.rs`):

- it keeps each motion that passed (`passed/`), with who had people asked for it, when it passed, the block
  of the last answer to an op it sent and the programs the programs role answered it left out.
  `Votes` of `These` answers that beside the decision, by the id in the vote's link, and of `Passed` every one
  of them, the last one first. Why a program was left out is that role's to say (programs' `Changes`), and a
  reader asks it: a row is of this vote where programs had the vote's very change between the block it passed
  in and that last answer;
- how much of it was done has one answer, `validators_role::Passed::done`: all, part or nothing, by the
  decision and the programs left out together, since an op counts as applied where the programs role left out
  every change in it. The notice, the vote's link, the end of the vote's work, what is announced of it and the
  page all ask it. A page that learns of a change that never landed adds it to `left_out` first;
- once every program its ops went to has answered, and something was left out, it tells everyone who votes for
  a validator, whoever of them voted, and whoever asked for it and hears its end by no call: one notice, of an
  object of its own (`result/<the hex of the motion's sha256>`), since the notice that asks for a vote goes
  back as the vote passes. It says what was not done and why, and opens the vote. It is told in a run of its own
  (`TellPassed`, valset alone), so nothing that refuses there costs the vote or the parts that were taken.
  The same motion passing again takes that notice back, and tells anew where something is left out again;
- a vote of which nothing was left out is told to nobody but whoever asked for it ("What whoever asked hears").

A change that programs scheduled and the kernel refuses at its height is not known here: it is in programs'
`Changes` of `Unlanded`. A vote that passed before valset kept its motion answers its decision alone, by its id, and is in no list.

## Asking for a vote

A vote is a person's own act, and the person is rarely looking at the network when something needs one. So
any account may have valset ask (`Propose { motion, note, from }`, `src/asked.rs`): each account that votes for a
validator still to vote gets one request at the approvals role, saying who asks, what the motion brings
(`note`), what a vote does and what cannot be undone. valset asks, and not whoever wants the vote, because
valset alone knows who votes, who has, and when the motion is over: a request asked by anyone else outlives
its vote.

- A request is a choice of valset's own (`approvals_contract::Target::Choice`), its key `request_key`. Its
  approve is the signer's `VoteSince { motion, since }`, `since` the block before it was asked, so an approval
  that comes after the motion passed opens nothing. Its decline is `Decline(motion)`, which is no vote
  against, since there is none. The signer sends either as themselves. Only a vote they entrusted is cast
  without them ("Votes that are entrusted").
- A vote or a decline settles the signer's own request in its frame. A refusal by approvals there leaves the
  vote standing, and a vote by a validator's node key sends approvals nothing, so no program that fills that
  role can hold votes back. Every request the motion no longer needs is taken back in a run of its own, as
  the motion passes, as another vote for the same validator lands, and as the motion can pass no more.
  A part of a motion may have the voters asked, as it is carried out, for what a part after it does: that
  request goes as the later part applies, so one vote stays one press.
- Before an ask or a vote goes, its card says what the motion changes, in the words of the program it changes, and by
  name whose approval it still waits for: what is cast already, what people entrusted to the sender and, of a vote, the
  sender's own is counted (`src/confirming.rs`, the trait `confirming`).
- Who declined, or took their vote back, is asked again only by a new `Propose`, which takes back what still
  waits for the motion and asks everyone left under its own words. A validator seated meanwhile is asked with
  the rest: an op that moves a vote or a seat books a walk over what is asked for (`TellAsked`), which reads
  the accounts anew. Any account may ask, so the walk goes a page a run, and no vote's own frame walks it.
- Whoever comes to vote for a validator meanwhile is asked for what is open too, however they came to it:
  identity says that a key came to an account, that an account was handed over or that one acts again, and
  valset, which hears it at the subscriptions role (`src/hearing.rs`), books the same walk where that account
  is a validator's or votes for one. It asks that role to be told each time it books the walk, in a run of its
  own, since a network may give the role to a program later, or to another one, and what refuses there costs no
  vote. Where nobody fills it, whoever took a validator's votes on sends `TellAsked` with no `after`. Every
  other page is valset's own.
- One version of a thing is asked for at a time: a `Propose` takes back each earlier one that changes nothing
  it does not change too ("Several at once"), so nobody approves a version a newer one replaced. A motion
  that passed takes back those all of whose changes it made, once every program its ops went to has
  answered: one for what it left out stays. Every ask stands under each thing it changes
  (`asked-under/`), so what is replaced is found by the motion's own things, however many asks for a part of
  them came in between. Anyone may add to those, so the frame that asks, or that hears the last answer, looks
  at one page, and `ReplaceAsked`, valset's own, at each further one in a run of its own; it leaves alone
  what was asked for or voted for since, which is the later word. What was asked for under an earlier build
  is put there as this one lands (`upgrade`), a page in that block and each further one a block later.
- A `CoreUpdate` is void once something else is decided. Where that was newer rules (`Upgrade` or `Begin`),
  each core people are asked for, alone or among other parts, goes on under the new number of decisions: the
  walk that follows the vote puts it there (`go_on`), and its people are asked anew at the block that
  decision is active. A `Propose` sent while a decision is still ahead waits for that
  block the same way.
- Newer rules begin only where enough validators execute them ("Protocol decisions"), and an update that
  brings the core and programs that need its rules finds none that do. So a `Propose` for a `Begin` is kept and
  asks nobody until a quorum's nodes say they execute that version: a node that says another version than
  before books the walk. Should too many fall back meanwhile, the requests are taken back and it waits again.
  An `Upgrade` names the block it begins at, which nobody can know ahead, so it is refused until then.
- Whoever asks by a call that waits hears how it ended, as whoever votes does ("What whoever asked hears" has
  the others): `Propose` ends later (awaits), under the motion's own name, as the motion passes and its op has run.
  It ends as failed once the motion can pass no more, another takes its place, or those who declined are too
  many for it to pass without them. That last one leaves the motion open, and a new `Propose` waits anew. A motion
  that lost its last vote is over only where nobody is asked for it.
- A request can wait for days, and whoever brought a core's files, the web app's or a program's code may let
  go of them the day after. So valset holds what a motion puts in force on lines of its own (`hold`)
  for as long as the motion is asked for, and lets go once it is over or in force, which holds the files for
  good. The code an op of a `Role` brings is in force only once its program took the op, in a run after the
  vote's frame, so it is held until every op of the motion was answered (`carried`). It finds a program's code in an op for the programs role by that role's contract.
- A request names the vote it is for by its link (`from`, `vote/<the hex of the motion's sha256>`), so
  whoever shows the request can ask valset how many agreed ("Links to a vote"). The link names the network
  by its name and the genesis valset keeps of its founding (`START`), since an op's env carries the name alone.
- What the vote is for is one phrase (`notices::proposed`) that names a thing ("new work limits") or a doing
  ("update chat"), and never begins with "that". It stands alone as the link's label, after "proposes", and in the
  request after "asks you to approve", where a doing reads "proposes to update chat" and "asks for your approval to
  update chat". A person reads who has to approve and what then changes; votes and blocks are how, and no request or
  notice says either. Rules that name their first block (`Upgrade`) are said to begin about so many hours from now,
  by the network's block time, and in a request, which is written once, about so many after it was asked
  (`notices::begins`). Where no block time is kept it gives the block number.
  A vote on one op of a role says what the op does (`notices::sent_out`), as a vote of several parts does:
  "asks for your approval to update 8 programs". That is what a network that follows another one's releases reads.
- A motion asked for sends no notice of its own ("Who is told that a vote waits"): its request is the notice.

`Votes` of `Open` lists what is asked for beside what is voted for: whom each waits on and who declined (whose vote moved on is
neither, "Several at once"), each row and each motion in it `Open`, so a reader built before a kind of motion reads past it.
Whoever would ask for newer rules reads there first whether somebody has. `Propose` is
refused where nothing fills the approvals role, for a motion `Vote` would refuse that waits for no block and
no node as above, and where nobody is left to ask: where the votes are in and the motion waits for a new
validator's word or for an epoch, or where whoever still has to vote is a validator whose node key sits on
nobody's account, or on one whose manager nobody signs for, which votes with that key (`ducktape vote`). A
motion that vouches for the voter's own node (`UpgradeVouched`) is a poor thing to ask for, since whoever
answers has not looked at that node.

### What whoever asked hears

Whoever asked goes on with something else while people decide, so each hears once how it ended, wherever they
are by then (`src/askers.rs`). `askers/` keeps a row for each account that asked for a motion, since several may
ask for the same one: what they asked for in a line (the first of their `note`, else what the motion does),
the place they asked from (`from`), the ticket of the call they asked with, how it ended and what a notice
told them.

- Where their call still waits for the motion (awaits), its end tells them, and nothing else does. That is read
  before the motion's work ends, as nothing waits for it any more afterwards.
- Everyone else gets a notice, `ask/<the hex of the motion's sha256>`: who approved it, once the op it sent has
  run; who declined it, where it can't pass without them; that it is done already, by another vote or because
  what it changes is gone; that something newer took its place; or why nobody can approve it any more. It opens
  the place they asked from, and then stands under nothing (`filed`), since a list that keeps a notice under an
  item opens that item. Without such a place it opens the vote and stands under it.
- Its actor is whose act ended it, and the notifications role tells nobody of their own act. So whoever asked
  and then gave the last vote themselves hears nothing of it. Who approved is kept with the vote (`passed/`),
  since the op it sent may be answered blocks later. Nobody did where an epoch or a seat that went passed it.
- Something left out is told by the notice of "What became of a vote", to whoever asked as to whoever votes, and
  that is then the only one they get.
- A decline leaves the motion open. The next end is therefore told as well, and takes the notice of the decline
  back first; another decline is not. Once somebody asks anew, everyone who asked before waits with them.
- The place they asked from is on this network, since a notice opens a path here: `from` refuses a link into
  another one, by the name and the genesis it gives. A network that keeps no record of its founding knows
  its name alone, and goes by that.
- An ask that goes on under newer rules has not ended: its rows move to the motion it goes on as.
- It is told in a run of its own (`TellAskers`, valset alone), so nothing that refuses there costs the vote, and
  told again it says nothing twice.

What an earlier build was asked for is put there as this one lands (`upgrade`). That build kept nobody's call,
so an account whose call waits just then hears of it by a notice as well.

## Votes that are entrusted

identity keeps who may do what as whom, and valset reads it there each time (`src/entrusted.rs`). Whoever may act for a
person with `vote` has that person's vote cast by asking for the motion or by voting for it.

- As `Propose` finds somebody still to vote who entrusted the asker, it books `CastEntrusted` for the end of the block in
  place of the requests. That run has the identity role leave it each vote (`ActAs`, which writes it down), casts those it
  may, counts, and then asks whoever is left. Where the run is refused, `CastRefused` asks everyone. So a request is
  never sent to somebody whose vote is about to be cast, and nobody is left out where it can't be.
- By the end of the block the motion may have passed by people's own votes, or given its place to another ask. The run
  then casts nothing (`wants_votes`), or an op that was carried out would be carried out again. It casts nothing either
  where a new validator has its votes and only its computer's word is waited for.
- The rule stands in the one place that asks people (`ask_who_is_left`), judged by who asked for the motion. So a
  validator seated later, and a core that goes on under a new number of decisions, are met the same way.
- A person's own word stands before what they entrusted. `stand/` keeps, for a motion and a validator, that its vote was
  taken back or declined (`No`), or that whoever they entrusted cast it (`VotedFor`); a vote with no row there is
  their own. No vote is cast over a `No`, nor where it would take back a vote of their own for another motion.
  Their own vote clears the row, and it goes as the motion is over.
- Whoever asks has the votes entrusted to them cast, so `Propose` is taken only in person (`in_person`): else somebody
  entrusted with one person's `Propose` would vote for everyone who entrusted that person.
- Who agreed ahead to whatever the asker asks counts as having entrusted their votes, by the
  same rules. A `Vote` or `VoteSince` that identity carries for them, asked of them in approvals, is cast without their
  key (`Word::Ahead`): it stands as `VotedFor`, is refused as theirs to cast where their own word stands, and calls for
  no vote entrusted to them, which are for what they vote themselves.
- A vote's request stands in approvals as valset's own, and nobody agrees ahead to valset. So valset says by the `ahead`
  trait who asked for the motion (`asked::for_whom`), and approvals offers its signer to agree ahead to that one. For a
  motion no yes ahead casts a vote for (`vouches`) it says nobody, so the offer never stands where it would change
  nothing.
- What the identity role answers to `ActsAs` says whether a run is worth booking. No vote is cast on its word.

## Several at once

An update of a network is rarely one thing: a new core, the web app and a dozen programs, some with a
grant on the nodes. As a vote each, a person would approve twenty requests and could leave the network
between two versions. `Together(parts)` is one motion for all of it: one vote, one count, one request. A
`Part` is a `CoreUpdate`, a `WebUpdate` or an op for a role's program, the kinds another vote can take back.
A seat, a setting or newer rules are none of them, so what cannot be undone is never one of ten things
somebody approves at once, and no part holds parts.

Votes take as long as they take, and in the meantime another motion may have passed for one of the parts.
So each part is judged again as the vote passes, and one that can no longer be carried out is left out with
its reason, while the rest goes on. The core and the web app are taken up in the block the vote passes in.
The role parts are sent in a run of valset's own (`CarryTogether`), one after another in the order given.
Several programs go in one part, as programs' `Schedule`, which leaves out what it cannot take and
answers whom; a part that is there for one of those, such as a lane its new code needs, names it in `with`,
and is not sent where that change was left out. `Decision` answers `Outcome::Each`, what became of each
part in its order. Two parts that change the same thing are refused before anyone votes. A `Together` whose
every part became void can pass no more, and is dropped like any other.

What a motion changes has a name (`things`, `src/together.rs`): the core, the web app, the rules, each
program an op for the programs role changes, and for any other motion itself. A part that is there for a
program's change (`with`) is no thing of its own, so an update that brings that program with other grants
still changes all the earlier one did. One motion takes the place of
another where it changes all the other does:

- a validator stands by its latest word, so its vote takes back its own votes for what the new motion
  covers. Two votes of one person never pass two versions of a program, whichever comes last. That is no
  word on the older one, since the new one may leave out what it changes: `moved-on/` keeps whose vote went
  so, apart from a no of their own (`stand/`). Nobody is asked for such a vote, nor casts it, while a motion
  that covers the older one is open with it or is being carried out (`entrusted::moved_on`). Where that ends
  without what the older one changes, its person is asked again;
- a `Propose` takes back the asks it covers;
- a motion that passed takes the place of others only once it was carried out, and by what it did change
  (`changed`): the things of each part that applied, without the programs the programs role left out. Every
  other open motion all of whose things are among them is over then, whoever voted for it or was asked for it
  (`others_are_over`). One for what was left out goes on, since nothing else brings that any more. A word
  given since the motion passed is a later one and stays.

One that changes more is left alone: a vote for one program's fix does not withdraw the update that waits
with nine others, and as that update passes, the program it no longer fits is the part left out.

## Protocol decisions

The same validators and managers vote with `Vote` for the execution protocol.
A founding carrying `(Genesis, Founding)` fixes the initial version at height zero.
A ledger founded with plain `Genesis` can instead enact `ImportProtocol` once.
That record binds the ledger, genesis digest, epoch length and the pre-version
history to the decision height. Its first version starts at the later of the
requested block and the block after the next epoch opening. Nodes check the
founding facts against the ledger, not a table of network names.

Once that version is active, `Upgrade` extends the latest (version, first block)
with a higher version and an exact start after the opening that settles the vote.
The vote changes no program code. Below `Version::Running` it is refused, and `UpgradeVouched` takes its
place (Whose turn it is to move).
Anyone can read `ProtocolStart` and page through `Upgrades` in activation order.
`ProtocolAt { height }` answers the version in force at one block, as enacted so far.
The start is immutable; each new adoption occupies its own first-block key.
`Waiting` pages through every pending vote, each motion in its own bytes with its
voters, so a reader built before a new kind of motion passes over that row alone and
reads the rest. A competing decision or a closed activation window takes a protocol
motion off it. Pages advance over examined votes, so a page can be empty with a cursor.
`Ballots` and `Motions` answer the same votes typed, so one row of a kind their reader
does not know would cost it the page: they are kept for readers built before `Waiting`,
`Motions` for the first six kinds and `Ballots` for the first ten. The kinds they tell
are a type of their own, `Ballot`, so a kind added to `Motion` is told by `Waiting` alone.

`CoreUpdate` is how a network takes a new core, in one vote. It names each platform's node and halo
binary, as `Core` does, for whatever version the network runs. Enacting it keeps them as `Core` does, so
every node and halo becomes that core, and the version stays: a core executes every older one. The newest
version it executes is what its own nodes say (`Runs`), and it begins by a vote of its own, an `Upgrade`,
so a network can see its computers run the new core before anything it cannot take back. The version
then goes on with the core the nodes run, held for it with no vote more, where that core executes it. It
waits for no app: a version never needs an app's update (core `abi::version`), and an app that needs a
version waits for it instead. Nodes tell what they run from `Version::Running` on.

A vote for a core is about the network as it stood when it opened, and the core it names may be unable
to run what the network decided since. So a `CoreUpdate` names the decision it was made on, as an
`Upgrade` does: `previous` is what `Decisions` answered, the count of every `Upgrade`,
`UpgradeVouched`, `Core` and `CoreUpdate` that passed. Once the count moves on, the vote is refused, whoever still sends it, and
`Waiting` stops listing it. What it holds travels as `Open<CoreUpdate>`, since pages and nodes built at
other times read it: a field added later is one an earlier reader passes over.

`Core` names, for the latest adopted protocol version only, each platform's node and halo
binaries: a blob held on this network, by its sha256 id and length. A motion naming another
version, no platform, a platform twice, or a binary not held at its length is refused before
anyone votes, and so is any while a `CoreUpdate` is the latest decision, since only another `CoreUpdate`
replaces it. Enacting it holds every binary (line `core/<version>/`) and keeps the record at
`protocol/core/<version>`, replacing an earlier one for that version; `Core { version }`
answers it. Nodes and the app take a version's binaries from this record, never from a file
outside the chain. A followed network's core release arrives through release
(`crates/app/release`), which fetches its binaries and then has valset ask the validators' people for
the `CoreUpdate` ("Asking for a vote"). Once a vote chose binaries, valset announces them at the
subscriptions role (`valset/core`, the contract's `Adopted`), and release ends the arrival they
came in. `Motions` lists neither, as it lists no protocol vote, and `Ballots`,
older than `CoreUpdate`, lists `Core` alone; `Waiting` lists every kind.

Newer rules are announced as they begin, at `valset/rules` (`Adopted::Rules`): the vote that adopts them
books an op of valset's own (`Begun`) for that block. A program that needs newer rules than the network has
waits for them, so whoever holds such an update (release, which has valset ask for the rules it needs)
hears that it can go on.

## Whose turn it is to move

A network stops when a third or more of its validators are away at once, so they become a new core in
turn. The row `Turns` (`protocol/turns`, core's `abi::protocol::Turns`) says how far they are, and a
node reads it as each block applies (core `noded`, `leaving.rs`). A `Core` or `CoreUpdate` that passes
starts it with that decision's number. A validator that is about to go tells `Runs` with `leaves` set to
the number, which puts it last in `away`; once it signs again it tells `Runs` with none, which takes it
out. The first to tell the core it now runs sets `signed`. Until then only one may be away, so of two
that say it in one block the first goes and the other's word changes nothing, and a core that does not
work costs one validator. `failed` keeps why that one went back, and nobody else goes until another vote:
another core, or the same one again. A validator that never comes back keeps its place in `away`, so the
others go on by voting the core again, or by voting that validator out, which takes it off the list. Only a
seated validator is counted, so no other member takes the first place. An `Upgrade` carries the row on
with the core, and removes it where the core does not go on.

A version begins only where a quorum of the validators says it executes it: a node that does not stops at
its first block, and with too many of those the network stops with it, until each installs a newer build.
The vote is judged so when it is cast and again when it would pass, and the refusal names the validators
that do not execute it. While an adopted version has not begun, no seat changes so that fewer than a
quorum there would execute it, and the core it has is replaced only once it began, whether that core went
on into it or a `Core` vote named it: the quorum was counted on what the nodes run now, and nothing says
whether a core voted in between executes the version. All of this rests on what nodes say. A network
below `Version::Running`, whose nodes have no word for it, keeps no row and every node moves at once.
There valset cannot tell who executes a version, and each validator can tell of its own node, so an
`Upgrade` is refused and `UpgradeVouched`, the same change, is voted instead: who votes it says that
their own node executes the version. What a node executes is a fact about that one node, while an
account's vote counts for every validator it votes for, so an `UpgradeVouched` that would count for more
than one is refused: each votes with its own node's key (`ducktape vote protocol upgrade` on each). It
passes with a quorum of such votes, so its first jump asks what every later one does. From
`Version::Running` on it is refused, since there the nodes answer for themselves.

On any network a `CoreUpdate` whose `source` says it executes less than the version in force is refused.
That number is the word of whoever opened the vote, so a vote without a source, or a `Core`, is not held
to it.

`CoreUpdate` also carries `source`: the repository, the commit and the build inputs its files come from
and the newest version they execute, so that whoever votes can build them again (`ducktape core check`).
A vote without it, from an app older than the field, passes all the same.

## The web app

`Web { archive }` puts up the page a person opens in a browser, which every node of the network
serves under `/app`. The archive is a blob of kind `web` (`web::KIND`) held on this network: a zstd
tar of the page's files. A motion naming an archive not held here, a blob of another kind, or the
archive the network serves already is refused before anyone votes. Enacting it keeps the record at
`web`, the archive and the one before it, and holds both, each on a line of its own
(`web/<archive>`), letting go of any older one. A vote for the one before goes back to it with no
bytes to send. `Web` answers the record, and valset announces it at the subscriptions role
(`valset/web`, the contract's `Adopted`) once the vote passed, so whoever waits for it need not ask.
`LinkEnds { paths, page }` answers `Comes` for `web`, `core` and `rules`, the addresses it announces at, and null
for any other path (the link_ends contract, `store::ends`).
`WebUpdate { previous, archive }` is `Web` for a vote that may wait: it names the web app it takes the place
of, so a vote opened before another web app was put up is void from then on, as a `CoreUpdate` is by its
`previous`, and one passed late never brings an old page back. `Web` names none, and is how a person goes
back on purpose.
Nodes read it as the block that wrote it applies, take the archive from the network's blobs and
serve it in place of the page they had.

The page runs with the authority of whoever opens it, their keys included, so only this vote puts
one up. A followed network's web app arrives through release (`crates/app/release`), which fetches
the archive, and release's ring account asks the validators for the vote; a network that runs no
release asks for its node's pack's on the Software page (`crates/app/software-view`). `web::FILE`
names the archive in a pack, whose founding procedure casts this vote on a new network. `Motions`
omits it, as it omits protocol votes; `Ballots` lists it.

## Who is told that a vote waits

A vote waits until enough validators answer it, so each one it waits for has to hear of it. This program owns
that fact, and tells it through the notifications role (`src/notices.rs`): each motion that can still pass is
one object, `vote/<the hex of its bytes' sha256>`, related to every account that votes for a validator still
to vote ("Links to a vote" says which). An op that moves a vote or a seat, and identity's word that somebody
may have come to vote ("Asking for a vote"), books the telling for the next block, as an op of this program's
own (`Tell`), and that run reads the accounts anew. So a notice goes back as its recipient votes, as the motion
passes or is taken back, and a new validator, or whoever comes to vote for one, hears what waits already. A
motion that can pass no more, since the block it names has come, is worded no longer from that block on
(`Notifier::words` answers none, as `Waiting` leaves it out), and its notice goes back as `Lapse` ends it. The notice
names who voted first as the one who proposes it. A validator whose node key sits on nobody's account has
nobody to tell. A motion people were asked to vote for ("Asking for a vote") has no notice here beside its
request. The words are read from here when a notice is shown (`Notifier::words`), and its link opens the vote in this
program's own view. The network votes the same where nothing fills the notifications role, where what fills it
refuses a report, and where the identity program refuses to say whose a validator is: the telling is a run of its
own, so a notice never costs a vote.

### Links to a vote

`vote/<the hex of its bytes' sha256>` is the link of a vote, whoever it is asked of. `LinkPreviews` answers
what the motion changes, and `LinkStandings` how it stands: how many agreed of how many it takes, then
whether it passed, passed in part or did nothing, with the time of the last block that moved it (`moved/`).
A person asked for a vote reads there that two of three agreed already, on a page of another program that
knows nothing of votes.

`validators_role::voters` is the one place that says which accounts cast these votes, read from
`Validators` and identity: the manager of a validator's active computer account, and a user who holds the node
key themselves, from any device of theirs. This program counts a vote, tells of one and asks for one by it, and
approvals asks it who may sign a request for a vote, so nobody is asked whose vote is then refused.

### Whom the network answers

`Motion::Queries` moves `QueryPolicy`. A stranger who may let itself in reads everything, so `Closed` takes
both doors: the same op shuts this program's, a vote to open it is refused while the policy stands, and
identity makes no account without an invite. It is refused before `abi::version::Version::Closed` is in force,
since a node from before it goes on answering anyone. `Motions` and `Ballots` leave a vote for it out,
because a reader from before it decodes neither page with it in; `Waiting` carries it.

A closed network tells a stranger who its validators are and not where a computer is, which may be somebody's
home. So `anyone` in `src/program.rs` names no query that answers an address, `Members` among them, and what a
computer that joins needs of it, the members' keys, the node answers by itself (core README, "Who may read what
a node answers").

## When a network is over

Whoever takes the last computer of a network off ends it for everybody in it, and none of them can tell that from a
computer that is asleep: nothing answers either way. So that they are told while something still answers,
`Motion::End { ended: true }` says that the network is over. It keeps who ended it, when and in which block (`ended`),
which `Settings` answers. Each person of the network but who ended it gets a notice, fifty in a block (`TellEnded`), so a
phone whose app is closed says it too. The notice goes out while everything is still there, and says so: what is in the
network goes once its computers are off.

It stops nothing. Who runs the computers takes them off after it, once `ended` says `told`: a minute and a half after
the last notice (`EndedTold`), since a phone is woken up to a minute after one, or in the next block where nobody got
one. A computer that goes off sooner takes with it the notices that are not out yet. `told` is this program's own word,
that it made the notices and that the time passed. Whether one left is push's to know, which says it of its last batch
alone (`Handed`) and not whose notices that held.

`ended: false` says that the network goes on after all: the row goes, and so do the notices. That there is a way back
keeps a vote cast by mistake, or an ending somebody stopped half way, from leaving a network that lives called ended
for good. For the same reason whatever a reader kept of the end holds only while nothing answers: a network that
answers and says no end has none.

`by` is who decides for the computer: where its own account cast the vote, whoever manages it, which may be an agent. Where several people approved, it is
the last of them, whose approval ended the network. The name stays identity's to say.

## Settings

A number the network runs on is this program's to hold and the validators' to move:
`Motion::Setting` votes one, and each has a query of its own that answers what is in force. A
network founded on `abi::version::Version::Limits` or later ends this program's params with the
settings it founds with, by name, so the answer holds before any vote too. A vote is refused where
the epoch it would end runs below the version whose nodes read the setting, so a network never
holds one nothing enforces.

- `Limits`, from `Version::Limits`: the fuel a frame may spend, the memory a run may hold and the
  fuel a block may spend, voted together so no block runs on half a vote, or none at all: a network
  of one validator runs with limits or without, and one of several with them. `Limits { now, next }` answers them. A vote under `Limits::LEAST` is
  refused: the vote that raises them again has to run on them.
- `BlockTime`, from `Version::Growth`: the milliseconds between blocks. `BlockTime { now, next }`
  answers it. A network founded before that version has no row, so `now` is null and its nodes keep
  the founding block time until a vote moves it.
- `PreparationMemory`, from `Version::Prepared`: the bytes a validator's node may use to prepare one
  new program code before it signs that it did (programs' README, "New code is prepared first").
  `PreparationMemory { now, next }` answers it, and before any vote it is abi's
  `PREPARATION_BYTES`. It is the network's and not each node's own: were it larger on some, they
  could be a quorum for code the others cannot prepare. No bound stops a vote that raises it again,
  since a vote runs no new code.
- `MemberCap`, from `Version::Growth`: the most members `Enroll` admits, 1 to `MAX_MEMBERS`. This
  program alone enforces it, at once; the kernel seats whoever `Members` answers. A cap below the
  membership removes no one and refuses the next to join. `MAX_MEMBERS` is no network's choice: it
  is how many signatures fit the message a finalized block travels in.

All but `MemberCap` are in force from the first block of the next epoch. As an epoch closes the
kernel asks `Settings` and is told what the next one runs on, as a table of names and bytes: a new
setting is a new name an older kernel skips, and a name the table leaves out changes nothing.
`Waiting` alone lists these motions.
