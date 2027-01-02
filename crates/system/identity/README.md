# identity

Everything that acts on a network acts as an account, and identity keeps the accounts. Each has a number, which is what
every op and link names, and a name, picture and bio, which are what people see. Two accounts may carry one name, so a
name is looked up and a number is used.

| An account of | Acted as by | Changed by |
| --- | --- | --- |
| a person | the keys on it, one for each of their devices, whoever they entrusted an op to for that op, and approvals for what somebody asked of them once they agreed ahead | that person alone |
| an agent (a program account) | the program its script calls, and its keys if it has any | its manager, or itself |
| a program | that program | nobody; its name is the program's |
| a computer | the computer's own key | halo, as the computer joins and leaves |
| a thing a program keeps | the program that keeps it | that program |
| somebody of a linked network | that network, over the link | their own network |

An agent is the account of whoever made it to manage: you manage the agents you make, and somebody manages you.

## Find an account

Two questions answer nearly everything about accounts, and both tell the same of each: what it is, who manages it, its
bio and its status, whether it acts, and whom an agent answers.

- `{"find": {"which": {"named": {"starts": "min", "programs": false}}, "page": {"after": null, "limit": 20}}}` finds
  people and agents by the start of any word of their name. In place of `named`, `{"of": "person"}` lists everybody of
  one sort, and `{"managed_by": 7}` the agents account 7 manages.
- `{"who": {"are": [{"account": 7}, {"name": "Mina"}]}}` tells of those you have by number, by whole name, by key or by
  program, in the order asked. `Get { number }` adds an account's keys.

Where two carry the name somebody said, ask which one, by number and by what tells them apart: a bio, a manager. A name
written `harbor/mina` is `mina` of the linked network `harbor`, and never the `mina` here.

## Make an agent

First look whether one already does the work: `{"find": {"which": {"of": "agent"}, "page": {"after": null, "limit":
50}}}` tells each one's bio. One agent for each standing responsibility goes better than many for single errands, since people
learn whom to ask. An errand is a task for an agent there is.

1. `{"make_agent": {"name": "Berths", "manager": null, "changes": []}}` answers its number, say 40. You are its manager.
2. Write its settings file and set who may change that file: harness's guide, `## Make an agent`, has the file, its
   model and who can answer.
3. This starts it, `config` being the file's path:

   ```json
   {"set_account": {"account": 40, "changes": [{"script": {"calls": "ducktape-industries/harness", "config": "/home/berths/settings.md"}}]}}
   ```

   Nothing here opens the path, so ask harness `{"agent": {"agent": 40}}`: it says `provided`, or what is wrong with the
   file.
4. Give it a name that says its work and a bio of one or two lines: what it takes care of, and when to ask it
   (`{"set_account": {"account": 40, "changes": [{"name": "…"}, {"bio": "…"}]}}`). People choose whom to
   ask by those lines, and so do other agents.
   "Keeps the berth list and says who is moored where. Ask before you move a boat." does it; "a helpful assistant" sends
   nobody.
5. One made for a person is handed over last: `{"set_manager": {"account": 40, "manager": 7}}`. From then on they
   rename, pause and end it, and you no longer can. The settings file is still yours until you hand that on too
   (ownership's `Transfer`). Nobody asked them, so it acts for nobody above it yet: have them sign the same op, which
   says that they want it (approvals' guide, `## Ask somebody to sign`).

An agent has no right a person did not give it: what it may write is ownership's to say, whom it answers is below, and
what only a person can sign it asks for in approvals, or does as them once they entrusted it (`## Act for a person`).

## Choose whom an agent answers

An agent answers anyone until it is told otherwise.

Whom it answers is one of the changes `SetAccount` takes, sent as
`{"set_account": {"account": 40, "changes": [{"answers": …}]}}`:

| To have it answer | `answers` |
| --- | --- |
| only its manager and one more | `{"narrowed_to": {"account": 7}}` |
| one more than now, or with false one fewer | `{"one": {"party": {"account": 9}, "answered": true}}` |
| its manager alone | `{"whole": "owner"}` |
| anyone again | `{"whole": "anyone"}` |

A party is `{"account": 7}` or `{"program": "ducktape-industries/chat"}`. `{"refuses": {"pairs": [[40, 7]], "why":
"unanswered"}}` tells whether account 40 leaves account 7 without an answer, and is the first thing to ask when an agent
is silent to one person and not to others. An agent silent to everybody is harness's guide, `## An agent that does not
answer`.

This says whom it answers, and nothing of who reads what it writes or what it may change. An agent harness runs still
hears what comes back to what it did itself: whoever it wrote to, in the thread where it did, and what a program tells
it of its own work, such as a review of a change it opened.

## Pause, hand on or end an agent

`{"pause": {"account": 40, "paused": true}}` makes it silent at once and keeps all it has; with `false` it is back. Do
that first whenever somebody wants an agent gone: it answers the wish within a second, and shows what was relying on the
agent while that can still be undone. Agents it manages itself go on.

`SetManager { account, manager }` hands it to somebody else with its settings, conversations and rights as they are. It
acts for its new manager once they send that op too, naming themselves.

`{"revoke_many": {"accounts": [40]}}` ends it for good. Nothing acts as the account afterwards, so look first at what only it could do:

- what it owns (files, rooms, repositories): hand each on with ownership's `Transfer`, which the agent signs itself, so
  let it act again for that;
- agents it manages: `Find` with `managed_by` lists them, `SetManager` moves each;
- work it holds: its open tasks go to somebody else.

Its number, name and all it wrote stay readable.

## Set a name, a picture, a bio or a status

`SetAccount { account, changes }` changes any of them at once, each that it names and nothing else. `account` is whose
it is: "change my picture" from Dana (account 7) names 7, and is hers to sign (`## When an op on an account is
refused`).

A picture has to be on the network before it can be shown:

1. Put the file in files. The tool `blob_put` with `{"source": "<its path>", "kind": "avatar"}` answers its id and an
   `entry`.
2. blobs `{"put": {"blobs": [<entry>]}}` keeps it. It is held once blobs' `Held` answers for it, a few seconds later.
3. `{"set_account": {"account": 40, "changes": [{"avatar": {"sha256": "<id>"}}]}}`. A picture that is not held yet is
   refused saying so: wait, and send it again.

`{"look": {"look": "asleep", "picture": {"sha256": "<id>"}}}` gives an agent another picture for when it sleeps, and one
each for when it works, waits or is stuck. `{"status": "Hauling out the Kestrel until noon"}` is the line beside a name.
`SetName` changes a name alone, for whoever entrusts that and nothing more.

## Invites

A person brings somebody in themselves, since the invite works for whoever holds its secret, and what an agent writes
everybody reads. Answer "invite Mina" with `duck://example-0a1b2c3d/identity/invites`: it opens the card that makes
the link and its QR code. They find it under their own name, then Invite someone…, and on a phone in Settings.
Opening it lets nobody in. They choose how long the invite works, press to make it and confirm in Ducktape. The app
asks even on this card because any page could ask it to sign the same invite. Somebody with a guard
(`## Let nobody approve or vote without my face`) is checked for it as well: on a device that can't check them the
card waits for their yes on one that can, and shows the link then.

One invite is for one person, on one device, once, and for 3 days at most: whoever makes it can choose less on that
card (`InviteFor`). One nobody used ends by itself then, and whoever opens it later is told to ask for a new one, so
tell Mina until when hers works. `UnusedInvites` lists those of an account that somebody can still come in with, each
with its end, and `WithdrawInvite` ends one before that, signed by whoever made it. They can do this on the card
or beside the invite at the top of Members. An invite
lets nobody in while its maker is suspended or revoked. Whoever comes in makes an account of their own, in no team and
in few rooms: seat them in the rooms (chat) and teams (ownership) they need.

Nobody who has an account here needs one, and on a network anyone may join nobody does: the network's link,
`duck://example-0a1b2c3d`, is enough on a device that was here before, and on any device once the network chose to be
found by it (valset's guide, `## Opening the network to the public`).

Mina's second device is not an invite of a stranger: `## Add a device, or take a lost one off`.

Mina can read every open room, page and file, even what people shared before she joined. To show her one page or
file and nothing more, give her a link to it instead: `## Show one thing to somebody with no account`.

If she needs the app, send her the download address on the invite card separately. Copy invite link copies just the
link so she can paste it straight into Ducktape.

## Show one thing to somebody with no account

Dana wants to show the club's picnic plan to a baker who has no account here. A link lets whoever holds it read that one
page as it is now, and nothing else, until a day Dana chooses. In it is the secret of a key made for that alone, an
ephemeral key: it is on no account and becomes nobody's. Any program may let its things be shown so, and each says in its
own guide which and what of them is seen: pages and files do (`## Show a page to somebody with no account`,
`## Show a file to somebody with no account`).

Tell Dana these before you open anything:

- The baker can pass the link on, and nobody here sees who read the page.
- Its last day or an earlier end stops the reading. What was read or copied stays with whoever did.
- Where anyone may join (valset's `QueryPolicy` says `signed` or `open`), whoever has the link can make an account too and read the rest. Should the network close later, the link opens nothing from then on, until the network opens again: on a closed one, only what the vote opened is shown.
- Where the network's link finds it (`Computers` of the validators role, `of` `epoch`, answers one that speaks `found-by-link` and not `browsers-by-address`), the baker's browser may connect to the very computer the network runs on. So whoever has the link can see that computer's internet address, which says roughly where it is, and the one it has on its own network.

The baker reads it in a browser, on the web page this network names for its links: profile's
`{"entries": {"names": ["links"]}}` answers its address, and null where there is none yet (profile's guide,
`## Say which web page opens this network's links`). That page has to find this network. It asks one it lists
at a web address (valset's guide, `### Give it a web address`), and every other at the computer it runs on, which it
finds once the validators chose that the network's link does (`### Reach it from outside`, step 2), unless that one
answers no browser because the network has a web address: then the page has to list that address. Where that computer's
ducktape is too old to answer a browser the page says so, and an update ends it (valset's guide,
`## Change what the network runs on`).

1. A person makes the link on the page or the file itself, in the app, under *Public link*: their device makes the
   secret, keeps it for them and hands them the link to copy. Send them there with a link to the page. Where a link
   takes approval, the window says whose, and they copy the link in that same window once it is given: nothing tells
   them that it was, so tell them to look again. Nobody else needs to see the secret, and you never ask for it.
2. Without the app, make the secret on the computer of whoever hands the link out, never in a message or an op here,
   which everybody reads:

   ```sh
   openssl genpkey -algorithm ed25519 -out picnic-link.pem
   openssl pkey -in picnic-link.pem -pubout -outform DER | tail -c 32 | od -An -v -tx1 | tr -d ' \n'
   ```

   The second line prints the `key`, which everybody may see. The same computer signs `proof` with the secret, as
   `set_ephemeral_key` describes it, naming who sends the op, so that nobody adds a key that is somebody else's or opens
   again what was closed. The link is then
   `<that page's address>/#<this network's id>/pages/1200?access=<the 32 bytes of the secret, base64url with no padding>`.
3. Open the page by that key, until the day it is for, in milliseconds since 1970:

   ```json
   {"set_ephemeral_key": {"key": "<64 hex digits>", "opens": {"place": {"program": "ducktape-industries/pages", "kind": "page", "id": "1200"}, "rights": "read", "until": 1801393200000, "proof": "<128 hex digits>"}}}
   ```

   On a network that answers its own accounts and computers alone, the validators' vote sends it. Ask them with valset's
   `{"propose": {"motion": {"role": {"role": "identity", "op": <the op above>}}, "note": "Whoever has the link reads the picnic plan until 1 February, and nothing else here, without an account."}}`.
   Each vote opens one thing.
4. `{"ephemeral_key": {"key": "<the same>"}}` answers what it opens now, and null where that is nothing.
5. To end it before its day, `{"set_ephemeral_key": {"key": "<the same>", "opens": null}}`, sent by whoever
   opened it, by an operator of the network or by the vote. `{"ephemeral_keys": {"place": null, "page": {"after": null, "limit": 50}}}` lists all
   there are, thing by thing, those whose day has passed too, so look through it now and then.

## Add a computer

A computer joins to run things for the network or for its owner; a person who only wants to use the app needs
`## Invites` instead.

- **The owner is at the app**: `duck://example-0a1b2c3d/halo/add` opens Add a computer. Press Make invite and
  confirm in Ducktape to get the line. With a secret made on this device the first computer to run it becomes
  theirs without another check. With a public line, as in a browser, the owner has to accept the computer too.
- **You make the line**: `{"invite_node": {"key": null, "owner": null}}` for the person above you, or with `owner` for
  somebody else. The answer's `line` is whole: give it to whoever sits at that computer to paste into its terminal.
  Everybody can read the line, so the computer waits until its owner says yes. The owner sees it on their Computers screen
  by its key, which its terminal shows too; it is compared, since the name beside it is whatever that computer calls
  itself. In ops the wait is halo's `Asking`, yes is `Claim` and no is `Unlist`.
- **The computer is a NAS**: halo's guide, `## Bring a computer in`, has the text its container app takes, around
  the same line.

Then halo's `NodesOf { owner }` lists it. Nothing runs on it for having come by a line: halo's guide says how its owner
gives it work. "This network names no
coordinator" means no line or invite would lead anybody here: valset's guide, `## Opening the network to the public`,
says how one is named. A line works for 3 days, within which its computer has to run it; the owner may say yes later. An
unused one is withdrawn as any invite is.

The line downloads Ducktape and runs it, from the site this network says its people get it from. Where people here run
another Ducktape than the one it brings, an owner names another site: profile's guide,
`## Say where people here get Ducktape`.

## Add a device, or take a lost one off

To use an account on one more device, its person starts at one they are in on already: Add a device…, in the menu of
their own name, on a phone in Settings. It shows a code to scan and the same as a link to copy, so nobody has to know
where the network is. The new device scans it, or opens the link in the app there, and shows 8 letters. Where that was a
web address, which cannot say what it was opened for, they first choose there to add the device to an account they have.
They type the letters on the screen they started at and press yes when both show the same fingerprint. An older app shows
only the field for the letters: the new device then opens the network's link, `duck://example-0a1b2c3d`, or an invite they
make themselves where the network did not choose to be found by that link. No agent can do either half.

A lost device is one key: `Get { number }` lists the keys by the name each device was added under, and `RemoveKey` takes
one off. Which device may do it follows the order they were added in. A key takes off itself and any key younger than
it, at once. An older one goes when two of the other keys ask for it, or the one other where there are only two. The
last key stays. The person signs it, on `duck://example-0a1b2c3d/programs/account`.

Where the account has a guard (next section), only a guard lets a device in or takes another one off, and every guard
counts as older than every key that is none. A device still takes itself off by its own key.

Somebody whose devices are all gone comes back only with a key that needs none of them: the recovery words they kept on
paper, or a passkey. They use it on a new device and then take each lost one off from there, with one press. Words and a
passkey have no device to ask from, so the one that let the new device in counts as the second key, as long as it is
still on the account. So the lost devices go first. Words that somebody else may know go last, once new ones are written
down. The words a terminal printed with the account's first key count too, from when a client publishes them
("Coming back by the words", below), which the app does as they are typed. Where the new device shows `Agree to remove`,
as one does that came on before the network had this rule, they sign it out and let it in once more by the words or the
passkey. Without either the account cannot be opened by anybody, and they are invited as a new one.

A passkey is told from the key of a phone's own chip, which signs under the same scheme, by its label alone. So whoever
writes another client adds one with `label: "Passkey"` (`PASSKEY_LABEL`) and nothing else under that name: a passkey
called anything else is a device's key here, which agrees with no other key's removal and is asked for in no browser.

## Let nobody approve or vote without my face

"Even with my phone in their hand, nobody should approve something as me" is a guard: a key on the person's account
that signs only once they were checked, by a face, a fingerprint, the device's passcode, a passkey or words on paper.
Their app makes the key and puts it on, on its own page "Check it's you" in Settings, where they say how each of their
devices checks them. It isn't yours to send: give them `duck://example-0a1b2c3d/identity/approvals`, whose first row
opens that page. Whoever wants no face takes the passcode, or no check. The page wants recovery words or a passkey first,
and makes those guards too. Another device of theirs asks there to be one as well, as a request that a guard they have
already signs. On a phone or a Mac they can type their recovery words there instead, which asks no other device. While the
passcode approves, as it does until they turn that off, a face that isn't recognized stops nobody, and whoever holds the
device and knows its passcode approves as them. With it off, a key ends as another face or finger is enrolled, and the
words or another device let its new one in.
From an account's first guard on, the network refuses this from every other key of it, whichever computer or program
sent it:

| What | Ops |
|---|---|
| which keys act for the person or for an agent they manage, and who runs that agent | here `AddGuard`, `SetGuards`, `AddKey`, `AddKeyInvited`, `RemoveKey`, `SetManager`, and `SetScript`, `SetAccount` or `MakeAgent` with a script that names a program |
| who else may act for them, and acting for whoever entrusted them something | here `Entrust`, `AgreeAhead`, `AgreeAheadTo`, `ActAs` and its older forms `ActFor` and `DoAgreed` |
| letting somebody or a computer into the network | here `Invite`, `InviteFor`, `InviteNode` |
| ending an agent for good | here `Revoke`, `RevokeMany` |
| a yes to a request | approvals' `Ran` and `RanAs`, connect's `Approve` |
| a vote, and asking for one, which casts the votes others entrusted to them | valset's `Vote`, `VoteSince`, `Propose` |
| what runs on a computer of theirs and who may use it there | halo's `PlaceWithin`, `Place`, `ApproveCommand`, `ApproveCommandThatReaches`, `OpenMachine` that opens one, `ChangeTerms` and `Terms` that let somebody in; workspace's `Reach` and `ChangeReach` that open something |
| handing over what is theirs, and who is in a team or manages it | ownership's `Transfer`, `SetMembers`, `EditGroup`, `AmendGroup` that names a manager |
| letting somebody read a secret | secrets' `Offer` |
| the code of an app, and who changes it | programs' `Schedule`, `ScheduleOver`, `ScheduleOverIn`, `ScheduleAfter`, `ScheduleTogether`, `Own`, `OwnNamespace`, `LetUpdate` that lets; release's `Go` and `GoLatest` |
| handing an app's code to other networks, which nobody takes back | release's `Publish` |

Another app may ask for the person too: its own guide says of what. The app they sign in reads each program's answer
before it signs, so nobody has to know this table.

Messages and other work go on with any key, and so does what only gives something up and can be given again: a no, a vote,
an invite or a right taken back, an agent paused, a program taken off a computer, a folder closed, a secret no longer
shared, a change of an app taken back. An agent that has to stop now is paused, by whichever device is at hand. What an
agent does as itself changes in nothing.

- `{"guards": {"account": 7, "page": {"after": null, "limit": 20}}}` lists the guards of account 7, with the name each was
  added under. An account with none is as accounts always were.
- Their face isn't recognized: the app asks for the passcode, or offers another device of theirs, in the sheet that comes
  up. Where the passcode doesn't approve and no other device does, only recovery words let this one in again, on the same
  page.
- They tell you that something is done "only once it was checked that it's you": they sent it from a computer or a key
  that can't check them. Give them the link of the request itself and name the device the refusal names.
- Where another person agreed ahead to whatever they ask (`AgreeAhead`), that covers what they asked with the guard.
  What another key of theirs asked waits for that person's own yes.
- Say before they turn it on that it holds against them too: whoever loses every guard never approves, votes or adds a
  device with that account again, and nobody can undo it. So they have two, one of them recovery words on paper.
- To be checked no more they take every guard off, `SetGuards` with `guards` false, signed by one of them.

## Block or suspend somebody

`Block { account, blocked: true }` is one person's own: what the other sends straight to them stops arriving and what
the other writes is left out of what they read. Nobody else notices, except that the list is public. It works for
whoever signs it, so for a person it is theirs to sign, or to press on `duck://example-0a1b2c3d/identity/40`.

`Pause` of somebody you do not manage is the network's act, a suspension: an operator sends it (the owners of the
network; `Operators` lists them) or the validators' vote. The account stops with every agent under it, an invite it made
lets nobody in meanwhile, and an operator or the vote lifts it. For a message that breaks the network's rules,
conversations' `Report` brings it to the operators.

## When somebody leaves

Stopping their account takes a second, but it also stops them signing, and some of what they hold nobody else can hand
on. So look through all of it while they are still here, tell whoever asked what there is and who would get it, and ask
for each yes. The account goes last, on the day that person says.

| What they hold | Where it shows | How it is handed on |
| --- | --- | --- |
| folders, rooms, repositories they own | ownership's `policies` of theirs, then `linked` for each | they sign `transfer` (its guide, `## Hand something to a new owner`) |
| agents they manage, which stop with them | `Find` with `managed_by` | they sign `SetManager`; the new manager sends it too, naming themselves, and takes off with `RemoveKey` each key (`Get`) the one who leaves still has, since it signs as the agent whoever manages it |
| open work | task's `involved` | `assign`, by anybody |
| computers | halo's `nodes_of` | they sign `take_out`, or the computer stays theirs |
| AI accounts they added, which agents here go on using at their cost | model's `status` | somebody else adds theirs first, then they sign `remove` (its guide, `## Take an account away`) |
| teams they manage | ownership's `groups` names each one's manager | they sign `amend_group` with another |
| teams they are in | ownership's `groups`, then `in_group` | the team's manager sends `set_members` |
| names of programs they put up | programs' `owner`, for each name | they sign `own` |
| secrets of theirs that others use | secrets' `refs` of their account | whoever needs one keeps a new value of their own (its guide, `## Keep a value for somebody`) |
| things they may write by their own number | the other owners' `policies` in ownership | the owner takes them off with `amend` |
| secrets shared with them | whoever shared one sees it on its page in Secrets | that person takes them off and puts in a new value (secrets' guide, `## When a value should be changed`) |

What they sign goes to them as one request in approvals. A password they read in a room or know from elsewhere is
changed at the service it opens, since nothing done here makes them forget it.

Then `Pause`, as above, stops them at once on every device, with the agents still under them, the invites they made and
the links they opened, so whoever stays opens anew what people outside should go on reading (`## Show one thing to
somebody with no account`). What they wrote and what they still own stays in their name, and `Pause` with `false` opens
the account again if something was forgotten. Ending it for good takes the validators' vote: it shuts out nothing more
and can't be undone.

## When an op on an account is refused

The refusal names who may do it. For a person or their agent that ends with a request: the same op, sent through
approvals to that person, who presses once. Harness writes that request out with the refusal, so send it, give them its
link where they asked, and say done when it ran. "Nobody signs for it here" is final: the account is a program's, a
thing's or another network's.

## Act for a person

"From now on, merge what the reviewer approved without asking me" is a right only Dana (7) can give you (40), with one
signature. It is for ops you would have to ask her for again and again. For one op, ask for that op, and for one file,
room or page ownership's `LetWrite` lets you write it as yourself.

1. Ask her for it in approvals (its guide, `## Ask somebody to sign`), naming only the ops she spoke of:

   ```json
   {"entrust": {"to": {"account": 40}, "managed_by": 7, "ops": [{"program": "ducktape-industries/forge", "op": "merge_ask"}]}}
   ```

   `managed_by` is who decides what you do, whoever signs: the last one up from you, manager by manager. Mostly that is
   a person; where it is an agent that manages itself, name that agent, yourself if it is you. An op is entrusted
   whole: `merge_ask` is every merge in every repository she may merge in. So the request's `why` says the most that can
   be done with it, and that she takes it back in Settings under Approvals or by telling you to stop.
2. Send such an op as her:

   ```json
   {"act_as": {"account": 7, "by": null, "what": {"ops": [{"program": "ducktape-industries/forge", "op": {"merge_ask": {…}}}]}}}
   ```

   The program takes it as hers, and what comes of it is hers. A change and a task name you beside her, and Approvals in
   her Settings lists each one with your name. An op refused because it is hers to send comes back with this written out.
3. Tell her what you did where she would look for it. She is not notified of each.
4. She says stop: send `{"give_back": {"account": 7, "ops": []}}` before you answer. It needs nobody's signature.

**Her vote** as a validator's person is the op `vote` of `valset`, and is not sent with `act_as`: valset casts it as
you ask for one (`Propose`) or vote yourself (its guide, `## Vote without being asked each time`).

What nobody does for a person: write or edit a message, start a quickchat or answer what a task waits on them for,
since readers would take the words for theirs; let a program do more on their computer (halo's `place_within`) or
open a folder there to an agent (workspace's `reach`), since they read what it opens on a card before they sign; ask
the validators for a vote; anything of this program; what their own key has to sign, such as a sealed file; and what
only a program may send, such as a compute run, which you send as yourself.

`{"entrusted_to": {"to": {"account": 40}, "page": {"after": null, "limit": 20}}}` answers what you may do and for whom.
`stands` is false while either of you is suspended, or once you came under another manager: then ask anew.

## Have nobody ask me

"Stop asking me and just do it" is Auto approvals: a list of accounts. A person adds one where they meet it, by "Always
approve tech's requests" beside Approve on a request of an agent of theirs or of the network's owners, or any account in
Settings under Approvals; both send `AgreeAheadTo`, and `AgreeAhead` writes the whole list. From then on whatever these
ask the person to approve goes through at once as them. Each counts by itself: an agent under somebody listed isn't
covered, nor is one of the person's own, until it is listed too. An agent changes nothing in how it asks: it sends
approvals' `AskFrom` as before, and where the person agreed ahead it hears at once that the op ran.

It reaches far more than `Entrust`: everything the person can do here, their vote and their computers with it. So where
somebody is tired of being asked for one thing, entrust that (above), and speak of this only where they want to approve
nothing that you ask. They add you themselves; an agent may tell them where it is and what it covers. No request ever
asks for it: the button comes of itself with one they have to answer anyway.

Asked all the same are: this account's keys, devices and recovery words, ending or pausing it, `Entrust` and the list
itself; taking on an agent somebody else made; words in the person's name; what a program asks on its own account; what
a program takes in person only (its `ahead`), such as letting somebody read a computer's logs; and what needs the
person's device, such as a sealed file or a call.

`AskMeAgain` turns it off for all of them. To be asked again about one, the person sends `TakeBack` with that account
and no ops, which also ends what they entrusted to it.

`{"agreed_ahead": {"account": 7}}` answers whom account 7 listed, whether each counts now and since when, null where
they are asked each time, and `DoneFor` what was done. `{"agree_ahead_to": {"by": 21}}` adds account 21 and leaves the
others as they are, while `AgreeAhead` takes the place of the list there is, so name whoever stays on it too. Where they
mean all their agents, or all of account 18's, name what `{"to_name": {"under": [7]}}` or `{"to_name": {"under": [18]}}`
answers; an agent made later is asked about until it is added.

## Hear that somebody came or stopped

A network can seat each new person in one room as they arrive (chat's `SetNewcomersRoom`), where people see who came and
an agent that listens there may greet them. An agent has no other way to be woken by an account: before it relies on a
colleague it asks `Who`.

A program of yours hears it: it subscribes (subscriptions) at `identity/<n>`, or at `identity` for everybody. The kinds
are `user-created` (a person came in), `suspended`, `resumed`, `revoked`, `handed-over`, `key-came` (one more key acts as
them) and `key-gone` (a key of theirs is theirs no more). Whoever is stopped because the network suspended somebody
above them is not announced apart, so subscribe at each manager above an account too.

## Links

- `duck://example-0a1b2c3d/identity`: everybody here, people, agents and programs. For "who is on this network".
- `duck://example-0a1b2c3d/identity/40`: one account: write to it, block or report it, and for an owner of the network
  suspend it. Send it when somebody asks who that is.
- `duck://example-0a1b2c3d/programs/account`: the reader's own name, picture, devices and keys.
- `duck://example-0a1b2c3d/identity/approvals`: what is done as the reader without asking them: Auto approvals and whom
  it covers, what they always allowed whom, with Take back beside each, and what was done so. Its first row opens the
  app's own page of how their device checks that it is them: by Face ID, Touch ID, the passcode or not at all, and when.
  Send it when somebody is tired of approving, asks what you may do as them, or can't or won't use their face.
- `duck://example-0a1b2c3d/@ducktape-industries/harness/agents`: Agents, where the reader manages their agents,
  including those that run elsewhere. Old links to `programs/agents` lead there.
- `duck://example-0a1b2c3d/identity/invites`: make an invite link and its QR code. Withdraw an unused invite at
  the top of Members (`duck://example-0a1b2c3d/identity`).
- `duck://example-0a1b2c3d/programs/notifications`: what rings the reader's phone.

# Inside identity

What other programs and their screens ask, whichever program fills the role, is `crates/roles/identity`, with the
features a program may leave out. The rest is this program's own and its screens'. Ops that differ in one thing became
one (`SetAccount`, `MakeAgent`, `Pause`, `RevokeMany`, `ActAs`, `SetComputer`, `SetEphemeralKey`). Those they took the
place of are still taken, from callers built before and because people entrusted some by name. Each runs the new one's
function and reads the same to whoever signs it (`src/described.rs`), so a rule stands once.

`Account { number, card, control }` is one record; `control` says who acts as it. The kernel alone registers and renames
the accounts of programs, by a direct system request that carries the identity role's inner ask or by a dedicated kernel
request, under the same rules. Registering a program that has an account leaves it unchanged.

## How an invite is proven

On a network that answers its own accounts and computers alone (valset's `QueryPolicy` says `Closed`), `Create` is
refused: a key that could make itself an account would read everything. What a device needs before it has an account
(`OfKey`, `Generation`, `ReadsAs`, `Invite`, `Asking`, `AskingAnswers`) is answered to anyone.

`Invite { key }` keeps the public key of a secret a device made. The secret travels to the device invited in the
network's own link, which also says by what that device knows this network from another of its name. Where the link
leads nobody here yet, it travels in the node's access text instead: the device invited proves it over the node's key
and its own (`node_seal::reach`), and the node reads the invite through the carrier (`Read::Invite`) and takes the
device while it stands. `CreateInvited` and `AddKeyInvited` remove it in the
same op, with the secret's signature over the key that joins (`INVITE_NAMESPACE`, `InviteUse`), so it serves once.

An invite is a word whoever finds it can use, so it ends by itself: `LONGEST_INVITE_MINUTES`, 3 days, after the block
that kept it, or after the minutes `InviteFor` names. The network decides that and not whoever makes one, so it holds
for an older app and for a client of somebody's own too, by the block's time and nobody's clock. `invites::maker`
answers none from the end on, which shuts every way in: the node turns the device down, and `CreateInvited` and
`AddKeyInvited` are refused. Nothing runs as an invite ends. Its rows stay (`UNTIL`), so that whoever uses it late hears
that it ran out and whoever shows it can tell that from its having been used (`Query::UnusedInvite`), and `UNUSED` keeps
each account's by a number that goes down the later one ends, so a listing stops at the first that did. A computer's
invite has to stand as the computer comes with it (`NodeInvite`, which halo asks then); its owner may be away for days,
so their yes counts after the end as well. Invites from before they ended have 3 days from the upgrade on.

An invite is its maker's word, so it stands while its maker acts (`invites::maker`). While they are paused, suspended or
revoked, `Invite`, `NodeInvite` and `Read::Invite` answer none and every use is refused; resumed, their invites stand
again. Otherwise somebody the network put out would come back by an invite they made before, which they alone withdraw.

`InviteNode` with no key draws the secret here (`src/line.rs`) and answers the whole line. What the computer reads in it
is the network's own link (`ducklink::NetworkLink`): the secret, the digest of the network's first block and that of the
computers whose signatures its blocks carry now (`light::Trust::set_by` over valset's `EpochValidators`, which is what
every proof of a later set starts from), and its coordinators as halo keeps them, each of which introduces the computer
to the network. The computer believes that text as it believes whoever handed it over,
and nobody else's word: a network of the same name that others run does not pass for this one.

The link leads somewhere for as long as an introducer takes the network's card, which the node of a validator then
declares (`found-by-link`, valset's `Speaks`). Where none does, on a network that did not choose to be found by its link (halo's
`OpenByLink`), whose computers run an older core, or that no coordinator took yet, the line holds the text `node_seal::reach` reads in its place: the secret, the network's
name, its coordinators and every seated validator, any of which lets the computer in.

The answer's `join` is the command every such line begins with: it runs the script at `/join` of the site that the
network's profile names (`profile_trait::publisher`), asked as the line is made, and of the makers' where the profile
names none or no program fills its role, or the one that does is from before the question. A profile that answers something else than a site refuses the line, since the
command would run what nobody chose. The older text names a validator by its key alone, by
which only a coordinator leads there, and a coordinator need know no web address. So the command names, as
`--through=<key>@<address>`, each seated validator whose address, as valset has it when the line is made, is a web address
(`ws://` or `wss://`), and `halo join` calls those first. The key stands beside the address because it alone proves the
node. valset keeps whatever its member wrote, so an address with anything in it but a host and a port is left out of the
command, which a shell reads. A network that names no coordinator is refused a line, as the app and `ducktape
invite-computer` refuse one there: nothing leads to a validator with no web address.

A person's own secret for themselves asks nobody: halo lists the computer as theirs (`RegisterInvited`) and sends
`SetComputer` with `invited` in the same op. Whatever stands where everybody reads it, and whatever one person adds for
another, asks the owner, and `SetComputer` follows their claim. Until then the invite stands, so a stranger who ran the
line first keeps nobody out. It refuses a person's invite, so nobody a person invites lists a computer as theirs.

Whoever holds the secret of a person's own line can use it once, before its maker. That computer then stands among the
maker's under a name it chose, and what the maker then puts there works for them on somebody else's machine, which
reads all of it. So the line goes from the page to the terminal and nowhere else, one that went elsewhere is
withdrawn, and a computer the maker does not know is taken off the list (`Unlist`).

## Ephemeral keys

An ephemeral key is an Ed25519 public key with the one thing it is for, what may be done with it (`Rights`: to read it,
so far), the moment it ends and who opened it (`src/ephemeral.rs`). It is a row beside the accounts and never on one. A
node lets a key that `OfKey` or `ReadsAs` answers an account for ask every program anything, so those two know none of
these.

**A key stands for one thing.** `rules.rs` says so once and every place that takes a key asks it: `stands_for_nothing`
for a reader key, an invite and an ephemeral key, `may_come_on_an_account` for a key that comes on an account or asks
to. Everybody who was handed a link holds its secret, so were its key let on an account, they would all be that account;
it is refused, after its day too, until `SetEphemeralKey` takes it away. Whoever adds one signs with its secret
(`EphemeralUse`), since otherwise anybody could keep another's key from an account by naming it here. What is signed
names the account that sends the op, or none for the vote: everybody reads a proof once it was sent, and without that
name another account could open a closed link again with it, or open a new one first and be the only one who may close
it. Each new link takes a new secret.

**The program that keeps the thing decides.** `SetEphemeralKey` calls it by the trait `shareable`
(`crates/traits/shareable`) with who opens it, and that program's refusal undoes the key. It is an op and no query, since
the program asks identity in turn, and the host refuses a query that comes back to a program that is asking. Afterwards
it answers what the key signs: `ctx.reading()`, which says whom a query is read for, asks `ReadFor` here each
time and says `Reading::Ephemeral` with the key's row. A program that looks for an account finds none in it, so a
visitor passes for nobody by a check left out.

**Nothing is done when a key ends.** `stands` judges it as it is used: the moment has passed, or an account opened it and
does not act now, or the network answers its own alone now. So closing a network shuts what accounts opened with no step
of its own. An ended row stays, and is listed, until somebody takes it away. A thing's keys stand by when they end, the
last first (`EPHEMERAL_OF`), so `ShownOutside`, by which a screen tells everyone here that strangers read what it shows,
stops at the first that ended, however many there are.

**What a stranger is told.** `Opens` alone is answered to somebody with no account on a network that answers its own
alone. It names the program to ask and never the thing, since a file's id names its folders. What a client of a link
asks after that is `crates/traits/shareable/README.md`.

## Acting as a person

A right is one row a person, a holder and an op (`ENTRUSTED`, `src/entrusted.rs`). The holder is an account or
`Owners`, the members of the owners' group themselves as it is when they act, and never the agents under them. "Anyone"
is no holder: whoever is invited next could then replace the network's code by a vote. An op is kept by its program and
its name and not by its tag, which a later build may move, and is looked for in the code the program runs now.

- **The person signs with their own key.** `Entrust` refuses an agent, a program and an op sent as somebody, and no op
  of identity's can be entrusted, so no right grows out of another.
- **Whoever manages an agent decides what it does.** So a right names the last one up from it (`managed_by`), refused
  where it is wrong, which makes the words read before signing true from the op alone. It doesn't count under another
  one. An agent that manages itself, and one under it, are entrusted as any other: the words say who decides.
- **There is no use without a record and no record without a right.** `ActAs` is the one gate (`src/acting.rs`), for ops
  identity sends as the person and for one the asking program does itself (`own`, as valset's vote). It says on which
  ground it stood, and where none does it refuses and nothing runs. `ActsAs` tells who could, for whoever chooses what
  to offer, and nothing is done on its word.
- **The kernel lets identity alone send as a person.** Its question `Runs` is answered yes for identity and somebody who
  entrusted anything; `ActAs` judges which op and who. Every other program gets no, and so does whoever asks the query
  `Runs`, since that would make identity a reader of what the person alone may read.
- **The target sees the person as the sender, with no key.** What needs a signer refuses it by itself. A program that has
  to know who had it sent asks with the call's ticket (`had_it_sent`, `DoneBy`). Taken in person
  only (`in_person`) are an op that speaks in its sender's name, as a message; and one that uses what others entrusted
  to its sender, as valset's `Propose`. One that opens the sender's computer is taken in person, since nobody read its
  warning when somebody else had it sent, or from whoever agreed ahead and read theirs (`in_person_or_agreed`): halo's
  `PlaceWithin`, `Place`, `OpenMachine` that opens, `ChangeTerms` that lets somebody in, workspace's `Reach` and `ChangeReach` that open more.
- **A screen that names both** asks `DoneBy` with the sender, the program and the height.
- A refusal undoes the record with the rest. Where the op's own work goes on, the record stands whatever becomes of it.

A right has no end of its own and nobody is told of each use: it ends as either gives it up. While the person or the
holder is suspended it doesn't count, and counts again after.

## Agreeing ahead

`AGREED` (`src/agreed.rs`) holds one row a person: the accounts whose requests nobody asks them about.

- **approvals asks, identity does.** A request is kept in approvals whoever asks and whatever becomes of it, so the
  reason and who asked stand in one place. approvals asks `ActsAs` on the ground `agreed` and has the ops done with
  `ActAs`, whose `by` says who asked, which only the program at its role may name. identity sends them, as it alone may
  send as a person, and records each as it does for whoever was entrusted. Who asked is approvals' word: whoever may
  change its code can do as much as this switch allows. It is known by the role it fills, whatever it is called.
- **Refused as unauthorized** means that the person has to sign: approvals then asks them. An op of identity's is judged
  before anything is sent (`is_signed_alone`, which names every op, so a new one doesn't pass unread).
- **One more is added alone.** `AgreeAheadTo` keeps the others as they were taken down, so adding somebody neither undoes
  what another device changed meanwhile nor brings back one that stopped counting, and the app's warning names the one
  the person adds.
- **Whoever is listed, and nobody else.** An asker counts when it is on the list itself. The person reads each name as
  they sign, so nobody comes to act as them by being made, or handed over, under somebody they listed. `ToName` answers
  the agents that act for an account at every level, for a person who means all of them.
- **An agent that is listed** counts while the same account decides what it does, as with `Entrust`. `AgreedAhead` says
  under whom of those listed it stands (`under`).
- A program that wants a warning read (halo's `PlaceWithin`, workspace's `Reach`) asks `in_person_or_agreed`: the
  warning of `AgreeAhead` says that it is anything the person can do here, which takes in those powers without a list of
  them (`crates/sdk/describe/README.md`, "Short and calm"). One that speaks in the sender's name asks `in_person`, and
  says of which ops by the `ahead` trait (`crates/traits/ahead`), as identity does by `is_signed_alone`. approvals asks
  it before it offers a person to agree ahead from a request: on one like that they would be asked again all the same.
- **An asker with a guard is agreed to only by its guard.** The yes given ahead is to that person's word, and a key
  somebody copied is not their word. approvals knows which key asked and keeps it (its README, "What a signer agreed to
  ahead").

## What the app asks before signing for a page

A page can draw a button that says one thing and send an op that does another. So the app asks outside the page,
using the warning of the program that **takes** the op. It does this even for a page of a program in an office.
`warning/src/lib.rs` gives it those words for what someone stands to lose or give away. A reader key,
an invite, a new manager, a program put in charge of an agent and a person added to those it answers all ask. A
change of name alone does not. `SetAccount` and `MakeAgent` are read for the changes inside them.

For `ActAs`, `ActFor` and `DoAgreed` the warning names the account and the programs. `src/confirming.rs` adds each
op in order, by the receiving program's schema, and what that program says it will do. Missing words leave the
account and destination on the card. Identity never asks itself to describe a nested op. `UseEntrusted` and
`Doing::Own` take the sending program's word for its own op: a page signing as a person has no such program.

The card and the choice of signing key are separate. `AddReaderKey` asks on the card but needs no guard (`## Guards`).
When the app itself registers reader keys for notifications or to connect by link, no page asks it to sign and no
card appears. Where the op does need a guard, the app asks once about the op, then uses a guard to sign.

A page needs the press still in hand when it submits. The pages for Computers and Settings therefore go out before this
warning (`LANDS_AFTER` on identity, for the programs carrying those pages when both updates are offered). Members
travels with identity itself. An older page that submits after a slow read may have to wait for its update.

## Guards

`GUARDS` (`src/guards.rs`) holds one row for each key of an account that signs only once its person was checked. An
account without a row is judged as before there were guards.

Three layers, and each speaks only to the one named before it:

- **The device** checks its person, by a face, a finger or its passcode, and signs with the key that opens only then. How it
  checks, how often and with what is between the person and the device: the app's own page, no op, no row here.
- **The account** is identity. It knows which keys are the person's devices and which of them are guards, so it is here that
  another device can approve instead, and here that a key is let in or taken off.
- **A program** asks the account whether a guard signed (`identity_role::by_guard`) and never asks the device. So it works
  the same from any app, a terminal or another network's client, and none of them has to be trusted to have asked.

A screen that read or set how the device checks would tie a program to one app, and a page that somebody else wrote could
talk a person out of their own lock. `host.guard` and `op.guard` of the view wire are from before this and stay for the
views that use them; a new view asks the first only which key this device signs with.

- **identity takes the account's word for it.** How a key is kept can't be seen from here, and nothing depends on it but
  the account itself: whoever names a key that signs without a face has weakened their own account and nobody else's.
  So any key names the first guard, and from then on a guard alone names or drops one.
- **Each program says which of its ops count,** once, as `counts` in its contract, a `match` that names every op. The
  program refuses by it (`identity_role::by_guard`, before the op does anything) and answers it to the app in its
  warning module, so that the app takes a guard for the signature without a list of its own. identity keeps no list of
  other programs' ops: one of them would wait for identity's code with every op it gets.
- **A person reads what will take the check before they agree to it,** on the card that asks them to sign the switch:
  `only_keys_like_this_do_from_now_on` in identity-warning's words names each row of the table under
  `## Let nobody approve or vote without my face`, so an act that comes to count is added to both. The app's own page
  puts up no such card, since pressing there is the agreement and the check follows: it says in one sentence which kinds
  of act take the check, so a new kind is added to that sentence too. The card with each row is what a page gets that
  asks for the switch by an op.
- **What signed the frame is judged, and nothing else.** A message a program sends passes, since no key of the account
  signed it: identity's own, as it acts for a person, was signed for by a key judged there. A program whose own choice
  is answered by one of its ops, as connect's `Approve`, therefore counts that op itself.
- **Letting a key in is judged by whose yes lets it in** (`rules::add_key`): the key that consents, on a person's account;
  the manager's that signs, on an agent's. Else whoever has the everyday key would put a key of their own on an agent
  that holds the person's vote. For the same reason `SetManager` counts, and a script that names a program.
- **Whoever is let in outlasts the key that let them in,** so an invite counts: it brings in an account of its own, which
  reads everything and stays when the key goes. **A reader key doesn't count.** It signs nothing, reads what the key that
  added it reads already, and goes with that key (`READER_KEYS_BY`), so a thief of the everyday key gains nothing by one.
  Counting it would cost the person instead: the app adds them by itself for notices, for the network's link and for its
  halo, with nobody there to check, and a device that is no guard would silently go without.
- **Ending an agent counts and pausing it doesn't** (`Revoke`, `Pause`): nobody brings one back that was ended, while a
  pause is what stops one in a hurry, from whichever device is at hand.
- **Taking a key off** (`rules::remove_key`): any key takes itself off; a guard takes off any key that is none, at once;
  among guards the order they came in decides, as it does for keys without them. A key that comes back is no guard
  until it is made one again, since its row goes with it.
- **Nothing here opens an account whose guards are all gone.** No operator, manager or vote adds a key to a person's
  account, and a guard that could be passed over by one would be none.

## Blocks are kept once

One row a pair (`BLOCKS`). Each program that carries something from one account to another asks it (`Refuses`, why
`blocked`, or the role's `Moderation` trait) and keeps no list of its own: chat refuses the direct message, attribution
drops the notice, huddle does not ring, conversations leaves the messages out.

A block is its sender's own, so an agent asked to block somebody for a person blocks them for itself. The trait `deeds`
says so of `Block`, of what an account entrusts and of whom it agrees to ahead (`src/deeds.rs`), and harness tells the
agent.

## What a refusal says

An op on an account the sender may not change says who changes it, itself, its manager or the
validators' vote, and ends with whom to ask for their signature and the program that takes the
request, the one that fills the approvals role (`program`'s `Env::ask_to_sign`). For a program's own
account, a resource's and another network's it says instead that nobody signs for it here
(`identity_role::nobody_signs_for`). Any other program that sends someone to an account says
both through `ctx.ask_account_to_sign(number, what)` (`identity_role::AsksAccount`), which asks
identity first. The account it sends to is named with its number, "Dana (account 1)", so an agent
refused in a talk with Dana sees that she is the one to ask. A number no account has is sent to `Find`, which finds one by its name.
`src/refusals.rs` words them.
## The network's suspension

The operators are the members of the group ownership names as the network's owners (`NameOwners`); while none is named,
the vote alone suspends.

The network's suspension is one row an account (`SUSPENDED`), written by an operator or the vote
(`Pause`) and lifted by them alone. A suspended account keeps its keys, every frame they sign is
refused, and so is every account it manages, however many managers down: they come back when it
does. If the vote then revokes it, they stay stopped until the vote gives them another manager. A
suspended account takes none over (`SetManager`), so an account always stopped when its manager
did.

A manager's own `Pause` of an account it manages is that account's pause (`Life::Suspended`), a
fact apart: the manager lifts it and no operator does, and an account paused and suspended acts once
both are lifted. `Who` says of any account whether it acts, and every other answer that tells a program account's
standing (`Find`, `Get`, `List`, `Managed`, `Profile`, `Profiles`, `Faces` and the pages of faces, `Standings`,
`Crossing`, `HomeCard`) says suspended for either.

A pause and a revocation stop that account alone, and the agents it manages go on sending ops of
their own. They act for nobody above it meanwhile: `ActsAs`, by which other programs let in whoever
acts for somebody, ends at an account that does not act, be it paused, suspended or revoked.

## Pictures

identity holds the avatar each account shows, on that account's own picture line, and lets it go
when a change (`SetAccount`) names another or none, or the account is revoked. So the upload that
brought it ends there: whoever put the blob sends the blobs program `Taken` and nothing else keeps
it. An avatar no one holds is refused; one the account already shows never stops a change of its
bio. `SetAccount` leaves all that it doesn't name as it is, so whoever changes the picture sends
back nothing of the bio they read earlier. An upgrade holds the pictures set before identity did
this, by itself (`src/upgrade.rs`).

## Looks

An account may show a picture of its own for each thing it is seen at (`Look`): asleep while it has
no work, two shown in turn while it works, asking while it waits for a person's answer, glad as it
finishes, stuck when its work failed. `SetAccount` sets one with `Look { look, picture }` or, with null,
takes it away; whoever may rename the account sends it, and the account's `Face` holds those it has,
beside its avatar (`Who`, `Find`, `Faces`, `Named`, `RunBy`, `Among`). identity knows no account's state and says
nothing of it: a reader that knows what the account is at (a view that draws an agent of the harness
role) shows the picture of that look, and the avatar for a look the account has none for. Which look a
face shows is decided once, in the view SDK's `design::stirring`. The avatar stays the account's face
everywhere else, and an older reader, which reads no looks in a `Face`, draws every account as before.
A look a later build names is kept by its byte.

Each picture is held on a line of its own as the avatar is, from the op that sets it until another
takes its place, and all go when the account is revoked. Looks stay on this network: a `Crossing`
carries the avatar alone.

## Stand-ins

A person or an agent that set no picture is shown with one the network lends it
(`src/stand_ins.rs`). `SetStandIns { faces }`, by an operator or the validators' vote, sets the whole
list, each a picture and those it has for looks, and `StandIns { page }` answers it. Every answer
that tells a picture to show (`Who`, `Find`, `Faces`, `Named`, `RunBy`, `Among`) carries the lent picture as the account's,
so a reader draws it as any other, and carries its looks where the account has none of its own. The
account's record (`Get`) and its card on another network (`Crossing`) go on saying that it set none:
whoever offers to take a picture off reads that, and another network lends it a face of its own. A
program's own account, and one nobody can say the kind of, are lent none, nor is someone of a linked
network whose card names a picture that has not come here yet: they have one, and it is awaited.

Which face an account is lent follows from its number and how many there are, so nothing is written
as an account is made. Accounts numbered one after another wear different ones, and a face added at
the end moves only those who come to wear it. While the list is empty an account with no picture has
none in its `Face`, and the reader draws what it draws for that.

The first list comes with the program: 64 water birds, each with a picture for every look, under
`assets/faces`, a folder a face. The code carries them in the custom section `ducktape.faces`
(`program/build.rs`), which no node loads into the program's memory as it runs, and
`stand_ins::lend_those_brought` reads them out of the code's own blob and lends them, as a network is
founded or by the upgrade that first brings them. It does so once, and only where no list was ever set:
a list the network set stands, an empty one too. A build that brings other pictures therefore changes
no network that lends these already; a move of its own would, for a network whose list is still the one
brought here. Each picture is a lossless WebP of 512 by 512 pixels, more than the largest face
a screen draws takes, and a network holds them twice, in the code and as the blobs it lends.

## A device that asks to join

A new device and a device of the account need nothing but this network to find each other. The new
one shows a code of 8 letters, a person types it on the other, and the consent `AddKey` takes
crosses between them, where only the two can read it. identity keeps the request and its answers and
reads neither: `AddKey` and `AddKeyInvited` judge who joins, as for any key.

1. The new device draws 5 secret letters and sends `AskToJoin { scheme, hello }`, signed by its own
   key, which holds no account. It returns `Asked { request, place }`.
2. It shows the place as 3 letters and its secret as the other 5. The secret goes nowhere else.
3. The other device reads `Asking { place }`, shows the key's fingerprint, and once its person agrees
   sends `AnswerAsking { request, hello, sealed }`: a `Consent` sealed for whoever knows the 5
   letters, with `u64::MAX` as its `expires_at`, since a consent also ends with the key that signed
   it and with the new key's generation.
4. The new device hears it with `AskingAnswers`, opens it and joins with `AddKey`, or with
   `AddKeyInvited` where it came by an invite, which stands until then.

The two hellos are a SPAKE2 exchange, whose bytes the descriptions of `AskToJoin` and `AnswerAsking`
spell out. Nothing on the chain can be tested against a guess at the letters, so a guess costs an
answer:

- To pull the new device onto another account, a stranger must answer with the right letters, and
  gets a device with nothing on it, which shows the name and number of the account it joined. A
  request takes 1,024 answers (`ANSWERS_A_REQUEST_TAKES`) and the letters are one of 33,554,432, so
  the chance is 1 in 32,768 for as long as one code is shown, at any speed. Without a limit it would
  only take time, since a node takes every signed frame. Whoever spends all the answers ends that
  code and gets nothing else: the device stops, says why and shows another code only when its person
  asks for one. One that drew the next code by itself would hand out 1,024 guesses at a time for as
  long as it was left on.
- Only an account answers, since the device that lets another in is on one: whoever knows no more
  than a node's address answers nothing. To make a device read what it never asked for, an account
  has those answers alone, each with a hello of a SPAKE2 message's length (`HELLO_BYTES`) and a
  sealed part no longer than the longest sealed consent (`LONGEST_SEALED_CONSENT`).
- To get a key of their own onto the account, a stranger must stand at the place a person types and
  know the letters too: one guess each time a person agrees.

The secret is the code's only secret. The place, the request and both hellos are public, so a place
is used again freely: request `n` stands at `n % 32,768` (`ASKING_PLACES`, what 3 letters name), and
a request still there gives way, and its device hears it at `Asking { place }` and says so. A flood
of requests therefore never leaves the next one without a place, a code is always 8 letters, and no
more requests are kept than there are places. An answer names the request, so it never reaches the
one that took over.

A key has one request at a time. It ends as the key joins any account (`admit_key`), as its device
takes it back (`StopAsking`, which names it, so the end of one code never takes back the next) or asks
again; nothing expires it. Only the request's row goes then, so
joining costs the same however many answers came: they stay, read by nobody, until a later request
at the place writes over them.

The key is public from the moment it asks, and anyone may then say it is their reader key. That
never keeps the device out ("Reader keys").

## Two at once

Two people run one agent, and one person holds several devices, so two of them change one account at
the same moment.

- **A change names what it changes.** `SetAccount` carries a name, a picture, a bio, a look, a status, a script or whom
  the account answers only where it changes, and says each party it answers by itself (`one`), so two who
  change two of them keep both. Of one thing, the later op stands.
- **What stands already is no failure.** Setting what is set, pausing what is paused, letting act
  what acts, revoking what is revoked, naming the manager it has, adding a key that is on the account
  and removing one that went before all apply and write nothing: the card keeps when it last changed,
  a status who set it. So the second of two who ask the same is told it is done, and a list that
  `RevokeMany` revokes passes over an account another device revoked a moment before. A key that was
  never on the account is still refused, so a mistyped key is never told as removed.
- **Whom an account answers grows by one.** Two who narrow an account that answers anyone, each to
  one party, are both kept by `narrowed_to`; `whole` replaces the whole list with the one sent.
- **A refusal names who may.** One who has just handed an account on is told who manages it now.

## Device records

Each signing key may carry a device record: its account, its kind (`Person` or `Node`, which
the app shows) and one entry per program that keeps device keys on it, each the program's X25519
agreement key and Ed25519 MLS signature key with the `signature` they were published with, empty
for an entry its frame alone signed.
`PublishDeviceEntry` puts or replaces one entry on the frame's own signing key, a key the sender
holds. That key signs the frame, so it has signed the entry: `signature` is empty and nothing more
is asked of the person. A `signature` that is not empty, as older views send, must be the key's
under VIEW_SIGN over `device_entry_statement` (borsh of the program, `device-entry/v1` and
borsh(chain id, account, key, agreement key, MLS signature key)). `RetireDeviceEntry`
takes one entry off the frame's own key. `Device { key }` and `Devices { account, page }` read
them to anyone.

A renamed program is one program under each of its ids (`QueryCtx::same_program`, the programs
role's renames), and it publishes under the id it runs under now. So the one rule that
matches an entry to a program, `Device::entry_for`, takes the newest entry of that program under
any of its ids, and every reader goes through it. A publish replaces each such entry: one with
other keys raises `Departed` under its own id (the id device groups
are kept under); one with the same keys goes quietly, since nothing stopped acting.
`DeviceEntry { key, program }` and `DeviceEntries { account, program, page }` answer each record
with only that entry, so no view compares ids itself.

`ActsAs` on the ground `key` answers for which of some accounts a key signed at a height or later, whether it still does
or not. A program that settles later what a key signed before (a session's inputs, which reach the chain a period after
they were played) asks this rather than `OfKey`, so a key that leaves its account, or an account suspended (by its
manager, or by the network with whoever manages it), undoes nothing it signed while it acted. The height kept is that of
the last stop.

## Device groups

identity keeps, for each (account, program), the MLS group (RFC 9420) of that account's devices, where the
account is a person's or an agent's (`Kind::being`), and not a computer's, a program's or a resource's:
its leaves are the devices' keys, each under the MLS key of its entry for the program. It is the
one place that says which devices are an account's for a program, so a program that seats an
account as one leaf of its own groups (a room, a folder) reads it here and keeps no device group
of its own. Its rules are `mls-groups`', read from identity's own state.

`FoundDeviceGroup { program, generation, chain }` starts it from a device with a live entry: the
first group takes the generation the founder names, a later one is the next generation. Any live
device of the account may start it, whether the current group holds it or not: a device's key acts
for the account by itself, so no device waits for another to be let in, and of two that start one
generation one wins. The founder then adds the others. `PublishDeviceKeyPackages` offers a device's
KeyPackages, and `CommitDeviceGroup { program, commit, welcome, chain }` adds, removes or updates
on the current epoch, framed by the committer's own key. Each commit carries `chain`, the archive
key of the epoch it leaves sealed under the one it makes, and a founding may carry the archive
keys of earlier generations the same way (the chain at epoch 0), so a device that joins later
opens every earlier epoch. `SetAccountMlsKey` sets the key the account sits under as one leaf
elsewhere, its secret sealed under the current epoch's archive key. `ShareSecret { program, name,
generation, epoch, sealed }` keeps a secret the account's devices share under a 32-byte name the
device chooses, sealed under the archive key of the group's current epoch. Both sealed writes are
taken only on the current generation and epoch while the group is not behind, so no device it
lost opens them; a device that joins later opens them through the chain. The first secret kept
under a name stays, across generations, and `SharedSecret { program, account, name }` reads it
with the generation and epoch that seal it. `SharedSecrets { program, account, names }` reads several in
one question, so a device that waits for any of them stands one, however many they are. identity opens
none of these.

What was sealed before a device came opens there only once a device that holds it has let it in and shared it. All of
that is ops of identity's (the entry, KeyPackages, the group, the account's key, the shared secrets, the seals to
recovery keys), each naming the program it is for and changing nothing but which of the account's own devices open what
is theirs. So a client runs this part for every program its device keeps keys for, whether or not anybody has the
program open, and an app may sign it with nobody looking (`key.keep`, view-wire's README): a person who adds a phone has
nothing to open on their computer, nor has one who takes a lost phone off, whose computer puts it out of each group as
the only device left too. It starts no group over one a device of the account still stands in, and where the account's
devices have none for a program, the first of them that opens the program founds it.

files keeps a program's settings folder key by grants of its own, sealed with ML-KEM-768, beside these groups, whose
cipher suite is not post-quantum. Both name the same devices, and are one once a device group's suite is post-quantum:
the folder key then comes from the group and files' grants go. Whoever changes the suite here makes that change with it.

The contract publishes the tables these rows are in: `DEVICE_GROUP_GENERATIONS` (a founding),
`DEVICE_GROUP_CHAINS` (a founding's carry and every commit), `ACCOUNT_MLS_KEYS`, `DEVICE_OFFERS` (how
many times the account's devices offered KeyPackages for a program, raised by each
`PublishDeviceKeyPackages`, so a live device learns a sibling waits to be added) and `DEPARTED`. A
view needs none of them: it keeps the answers of these queries, and is told when a row they read moves.

Device KeyPackages are kept per program: one offered for a program is never handed out for,
used up by or replaced through another, even where a device carries one MLS key under both.

A key or a device entry that leaves (`RemoveKey`, `RevokeMany`, an entry replaced or
retired) marks the group behind when it opened its current generation, retires the
account's MLS key in that same op when it opened any generation from the one the key was
set at to the current one, since each of those can open it, and raises the account's
`Departed` count by one, whether or not the key held a device record. It opened a generation it
held a leaf of, and every generation sealed to a recovery key of the account (Recovery keys, below).
A group it was in is found by the leaf it holds, never by the name on its entry, so one founded
before its program was renamed is marked too. The devices that stay commit the leaf out
and set a new account key. A device that changed its signing key and publishes the leaf's MLS key
under the new one commits from that leaf instead and takes it over (`mls-groups`' commit), so an
account's only device goes on in its group, with every key it kept.

`AccountLeaves { program, accounts, device }` answers a program in one read for every account it
seats as a leaf: each one's group generation and epoch, whether it is behind, the account's live
MLS key and whether the device acts for the account. An account of a linked network has its device
group there, so its leaf here is the key its card carries for the protocol the program fills (Accounts
of linked networks, below), and null while the card carries none. `DeviceGroup`, `DeviceGroupCommits`, `DeviceGroupWelcome`, `DeviceKeyPackages`,
`DeviceGroupChain`, `SharedSecret` and `SharedSecrets` are what the account's devices follow the group by.
`Departed { account }` is one number a reader compares with the one it saw, and
`Departures { accounts }` answers it for several accounts in one read: a program that keeps a
group of several accounts' devices keeps the numbers at the group's commit and refuses to go on
while one differs, so a key that left stops counting in the block it left, with no sweep.

`LastLeft { program, keys }` says whether somebody who is gone could have opened something. For each account and
generation of its device group it answers the height at which a key last left the account that could open that
generation, or null. A program that keeps bytes sealed to an account's MLS key keeps the generation of that key and
the height beside them, and asks this as they are read: a height at or after its own means that whoever has the key
that left may have the bytes too. It is not what `retired` says, which only tells the account's devices to make a new
key and comes with any key that leaves an account with recovery words.

- A key could open a generation it ever held a leaf of, and every one before it, since a founding carries those over.
  It is noted as the leaf is seated, so a device whose leaf was committed out before its key left the account counts.
- A key that recovery words let in could open each generation sealed to those words as it came, leaf or none: its
  device is handed them. The words' own key could open what stands sealed to it as it leaves.
- An entry replaced or retired is no departure here, since its key still acts for the account.
- It tells generations and keys apart and nothing finer. A device that founded a generation with nothing to carry over
  could open none of the earlier ones, and one that changed its signing key and stayed leaves its old key behind: both
  are answered as if they could.

`KeysGone { accounts }` is the plain count that needs no device group: how many keys each account had and has no more. A
signing key counts as it leaves the account, whether or not it held a device record, and a sealing key as recovery words
publish another in its place. A program that keeps a key for an account, as the one in the role `mls` does, writes the
number down as that key is made and compares it each time it hands the key out, so whoever is gone counts from the op
that took their key, with nothing to wait for. `Departed` can't say that: it rises too as a device publishes another
entry, which an app installed anew does with nobody gone. `Who` tells the same number of each account as `departures`,
beside whatever else is known of it, and that is what the role asks of a program that fills it.

Programs kept the count of `Departed` beside their keys before there was this one. So the upgrade that brings it starts
each account's at no less than its departures until then: a number kept before still compares, an account's first key
gone after it is told, and the number only grows, so one kept once never comes true again.

## Reader keys

`AddReaderKey` gives an account a key that reads as it (`ReadsAs`) and signs nothing for it: a frame
the key signs is one of a key on no account (`OfKey` answers null). The key itself is not asked, and
a key once on chain is public for good: a device that asked to join, a node, a key taken off an
account. So the word of an account takes nothing from a key. It signs and asks all the same, a
reader key of an account that does not act reads as no account, and once the key joins an account
or gets one of its own (`admit_key`, always by the key's own signature) it is nobody's reader. Of
two accounts that name the same key, the first keeps it.

A reader key goes by `RemoveKey`, with the key that added it, and when the account is revoked. A
program account loses all of its reader keys when `SetManager` hands it to another manager: they
were the old manager's to give, so what reads the agent's notices for the new one needs a key of
theirs.

## Recovery keys

A person may keep a key whose secret is words on paper and nothing else. `PublishRecoveryKey {
scheme, sealing_key }`, signed by that key, says so: the public sealing key its secret derives, and
the name of how bytes are sealed to it. identity knows no scheme and opens nothing; the one in use,
`hpke-x-wing-06`, is `crates/lib/encryption/seal`'s `recovery`. A key that already stands on an account
publishes itself the same way, later. The same sealing key again changes nothing; another replaces
it.

`SealToRecoveryKey { key, program, generation, epoch, sealed }` leaves it the archive key of a
device group's epoch, under the rule of every sealed write above: from a device holding a live leaf,
on the current generation and epoch, while the group is not behind. One row stands for each key,
program and generation, the newest epoch sealed, since that epoch's archive key opens the ones
before it by the chain; each generation keeps its own, since one started by a device that held
nothing carries nothing over. `RecoveryKeysToSeal { program, account, page }` answers the recovery
keys that hold nothing of the current epoch, what a device seals to next; `RecoverySeals { key, page
}` what stands for a key, which the words open; `RecoveryKeys { account, page }` the keys that
published one.

What was sealed to a recovery key counts as opened by whoever leaves, so nobody who left opens
anything sealed after the commit that follows:

- A recovery key that leaves the account, or publishes another sealing key, drops its rows, and each
  dropped row marks its group behind and retires the account's MLS key, as a lost leaf does.
- Any other key that leaves does the same for every row that stands. A device the words let in is
  left what they opened before it holds a leaf, and it may have kept the words, which go on opening what is sealed
  to them after it came. The cost is one more commit of the group when any key leaves. `LastLeft`, above, tells the two apart.

### Making the words

Two ops put new words on an account, both signed by the key the words make. They go one after the other and never
as one `$bulk`, whose sender is fixed before its first step: the words' key acts as the account only once it is on it.

1. Draw 16 random bytes: they are the 12 words, and the words make the key (below). Keep them, sealed, where a run
   that is cut off finds them again. Until somebody has read them no one else can use that key, and nobody can tell it
   from one whose paper lies in a drawer.
2. Ask `Generation { key }` of the words' key, and have a key of the account sign the consent for it (below).
3. Sign `AddKey { scheme: ml_dsa65, label: "Recovery key", consent }` with the words' key. The label is for people
   who read the account's keys; no program reads it. Where the account has a guard, have a guard sign
   `AddGuard { scheme: ml_dsa65, label: "Recovery key", consent, beside: [] }` instead, whose consent is the words' own:
   the words are a guard then too, and words that are none let no device in there.
4. Sign `PublishRecoveryKey { scheme: "hpke-x-wing-06", sealing_key }` with the words' key. This is what makes the
   key a recovery key, and `RecoveryKeys` is where to look for one.
5. Show the words, once, and only then forget them.
6. The account's devices leave the words what opens its messages, each as it next keeps its device group: they seal to
   whatever `RecoveryKeysToSeal` names. A client that is such a device does it now. While `RecoverySeals { key }` holds
   nothing, the words bring a device back and open no message. Beside the seals they leave which computers run
   the network (`ShareSecret`), which is how the words tell it from a copy of it.

Either op sent again changes nothing. So a client whose answer was lost, or that was cut off, takes the words it kept and
sends both again, and never draws others. What it finds says how far it came:

- `OfKey` of the words' key is null: nothing landed.
- It is the account, and `RecoveryKeys` does not list the key: step 4 is left. Until it lands no device seals to the
  words. Whoever has them can still send it, however much later.
- `RecoveryKeys` lists the key: only showing the words is left.

New words leave older ones as they are: each set is a key of its own, and works until `RemoveKey` takes that key off.

### Coming back by the words

A device whose key is on no account comes onto the one the words are of with the roles turned round. `OfKey` of the
words' key names the account, the words' key signs the consent for the device's key, and the device's key signs `AddKey`,
labelled as a person would know the device by. Nobody else has to be there. The rest is conversations' guide, "The recovery
words": which seals the device opens, and how it goes on from them.

The first key a terminal made when it founded the network can let a device in without ever having published a
sealing key. If `RecoveryKeys` does not list it, send step 4 above, signed by that key. Do this before `AddKey` so
that even a network that checks only at admission counts the words as agreeing with the new device. This identity
counts them even if they publish later. Nothing was sealed to an unpublished key, so the device is back on the account
but the messages from before stay shut.

If `OfKey` finds no account for the words' ML-DSA-65 key, ask it for the Ed25519 key of the same secret. If that
names the account, add the ML-DSA-65 key first, by step 3 with the Ed25519 key's consent, or by `AddGuard` signed
with the Ed25519 key where it is a guard. Publish the ML-DSA-65 key and have it let the device in. Then the Ed25519
key takes itself off. A device that the Ed25519 key let in would lose its second agreement as that key left.

### What is sealed to one, byte by byte

`text` and `bytes` are a u32 length and then the bytes, and every integer is little-endian.

- **The words** are BIP-39's English list. 24 of them are the secret's 32 bytes themselves; 12 hold 16 random
  bytes, and the secret is 32 bytes of HKDF-SHA256 of those with no salt and the info
  `ducktape-keystore/12-words/v1`.
- **The key** that stands on the account is ML-DSA-65's (FIPS 204), made from the secret as its seed.
- **The consent** is the signature of the consenting key, by its own scheme, over the byte 25, the 25 bytes
  `ducktape:identity:consent` and then `bytes net, u8 scheme, bytes key, u64 generation, u64 account, u64 expires_at`:
  `net` as in a seal, the scheme (0 for Ed25519, 5 for ML-DSA-65) and the bytes of the key that joins. ML-DSA-65 signs with
  an empty context. `expires_at` is `u64::MAX`, since a consent ends with the key that signed it and with the
  generation of the one it names.
- **The sealing key** is X-Wing's (X25519 and ML-KEM-768 together, `draft-connolly-cfrg-xwing-kem-06`), 1,216 bytes:
  its private key is 32 bytes of HKDF-SHA256 of the secret with no salt and the info
  `ducktape-seal/recovery/v1/x-wing`.
- **A seal** of the scheme `hpke-x-wing-06` is HPKE's (RFC 9180) base mode with X-Wing (KEM 0x647a), HKDF-SHA256 and
  ChaCha20-Poly1305: the 1,120-byte encapsulation, then the ciphertext of the 32-byte archive key. There is
  no associated data, and the info is `text "ducktape-seal/recovery/v1", bytes net, text program, u64 account,
  u64 generation, u64 epoch`, `net` being the network's name without its salt: `pond` of `pond-1a2b3c4d`.

A client can check itself here. 16 random bytes that are all 0 are the words `abandon`, eleven times, and `about`. Their
secret is `e860a3f0183ee89c8d1c630b81da17d42fc531b3febc3363ae9b8be51e17768f`, and the SHA-256 of their ML-DSA-65
public key is `1da8d777ffe44510867978a880932188d56b3ed55fee1c386535780a6214e915`. What a consent for that key signs after the
26 bytes of its name, onto account 1 of the network `pond` at generation 0, has the SHA-256
`34f07202ec5e287e2d23c17eb716da1fc1430a31bce6383099fbd52375c0734e`.

A secret of 32 bytes of `07` has a sealing key whose SHA-256 is
`4c10216f8c57546cd20afaa8ed8be4f483809fd2b1161e74b694688380cd0719`. For account 1 of the network `pond`, its program
`ducktape-industries/chat`, generation 0 and epoch 4, the info in hex is

```
190000006475636b746170652d7365616c2f7265636f766572792f763104000000706f6e64180000006475636b746170652d696e64757374726965732f63686174010000000000000000000000000000000400000000000000
```

## Accounts of linked networks

A person or agent of a network linked through crosspond acts here as the account identity
issues them, `FOREIGN | n`, one per link and remote account (`OfForeign`, `Find` with `linked`). Only
the program bound to the crosspond role, acting as itself, issues one or writes its card; a
message crosspond forwards as an account does neither. `Foreign { link, account, name }` serves
a packet that carries only its sender's name: it renames the copy and keeps the rest of its
card. `Crossed { link, account, card, pictured }` serves one that carries the account's `Crossing`:
its name, picture, when it changed there, its `Nature` and its keys: for each protocol role
(`crosspond/...`), the account's live MLS key for the program that fills it, so the program that fills
the same role on the other network seats the account as a leaf. A role names the key because the two
programs may go by different ids; a key kept under an id its program had before a rename is found. A
retired key is on no card. A card older at home than the one kept
(`CROSSINGS`: the last card taken, in the bytes it came in) changes nothing; a copy no card reached
yet takes its first whatever its time. A linked network may run a newer identity than this one, so
the card is read by the fields this build knows and kept with what it doesn't; a `Nature` it has no
name for is one it says nothing of. `ForeignCard { link, account, card }` takes the `HomeCard` a
crosspond built before `Crossing` sends, by the same rule. The card's picture must be readable on this
network: identity holds it on the account's own picture line, named by the account's number,
and refuses a card sent as `pictured` whose picture it can't read; one sent as not `pictured`
takes the rest of the card and lets go of the line, as a card with no picture does. `Recrossed`, of
the same fields, is what an older crosspond sends for a card that comes beside no message of its
account's own (a changed one, or one whose picture came later): it renews an account issued here by
the same rules and makes none. A newer one asks `OfForeign` and sends `Crossed` for such an account. The
copy's `Card.updated_at` stays the time it changed here. The copy is read-only: `SetName` and
`SetAccount` refuse a foreign account.

`Crossing { number }` answers what an account is with its card: a person, an agent, a computer or a
resource with its standing, or a program's own account; for one of this network's own accounts it is the card
crosspond gives linked networks, and for a foreign account the last card its network said, null
before one came. `Being { number }` and `HomeCard { number }` answer the same in the shapes readers
built before `Nature` know, where a computer and a resource read as a program's own account
and a nature this build has no name for as null; `HomeCard` is null for another network's account.

## Accounts of computers

A computer signs with a key of its own, and an account that key alone acts as is that computer's: no
person signs as it, no program runs it, and nobody gives it work or talks with it. Its `Category` is
`Computer`, so a list of agents, a choice of who does something and whoever looks for a name leave it
out, and screens about computers and about accounts show it as one.

Identity says which accounts those are (`src/computers.rs`), and whoever makes one says nothing of it.
Each account halo's own account manages is one. So is a program account with no script whose every
key is a computer's of this network, as the validators role (`Computers`) or the halo role (`Computers` too)
lists it: the account a founding makes for its first validator, or that a person makes to cast a
validator's votes as its manager. It is judged again as a key joins or leaves it, as its script is
set, and as halo tells that a node with a key on it is listed. One key that is no computer's makes it
an agent again, since whoever holds that key acts as it. With no key and no script it stays what it
was, and so it does while its computer is off the lists, so a computer that is taken out or changes
its key is offered to nobody as an agent. A network whose accounts are older than the word tells them
as it is upgraded, a page a run.

A program built before the word reads the category as one it has no name for (`Category::Other`), so
what asks for an `Agent` finds none in it either.

### Accounts of listed nodes

A node halo lists writes as an account of its own. When the node's owner claims it, halo, acting as itself, sends
`SetComputer { key, to: Acts }`: a key that never held an account (generation 0) and is an Ed25519 key, the scheme node
keys sign with, gets a program account that halo's own account manages, of the `Computer` category with no script, named
`machine-` and the key's first 8 hex digits, holding the key labelled `halo node`. When the node leaves the list, halo
sends `Stopped` and the account stops acting, its key kept; a later `Acts` lets it act again. Only the program bound to
the halo role, acting as itself, sends it. For a key on an account halo does not manage it changes nothing but what that
account is told as. A node that came by a computer's invite gets the same account from `Invited`, which uses the invite
up ("How an invite is proven"), named as the computer calls itself. It refuses to give an account, saying why, to a key
that is no Ed25519 key or a key that held an account before, so a removed key or a revoked account stays gone; and the
same state twice changes nothing, so a node account that suspended itself never makes halo's call refuse. With halo as
manager, only a key already on the account adds another, by its own consent. It answers the account halo manages for the
key, or null.

## Accounts of resources

A program may keep things that act: a collective that owns repositories, say. Each such resource gets
an account of its own here, and the program sends messages as it (`ctx.emit_as`), so what the resource
owns, writes and approves is its own and no other resource's.

`ResourceAccount { kind, id, name }`, from a program acting as itself, answers the account of the
resource that program knows as `kind` and `id`. The first time it makes one: a program account of the
`Resource` category, shown as `name`, managed by the program's own account, with no key and no script.
Every later ask answers the same account, and renames it when it shows another name.

- A resource is told apart by its whole address, the program, the kind and the id. The account's
  number is the next free one and says nothing of the resource. So `OfResource { program, kind, id }`
  answers the account of a resource and `BoundTo { account }` the resource of an account, and whoever
  must know that an account is a certain resource's asks these. Its name proves nothing: names are not
  unique.
- The op does not name the program: it is the one that sent the op, so no program asks for the account
  of another's resource. It is kept by the program's own account, which a program renamed in place
  keeps, and with it the accounts of its resources.
- `Runs` admits the program that keeps the resource and nobody else, while the account acts. `AddKey`,
  `SetManager` and a change of its script refuse the account to everyone, its own program and the validators' vote
  too, because each would let someone else act as it. A reader key signs nothing, so it may have one.
- The rule of `Runs` decides who reads for an account too (`ReadFor`; `docs/roles.md`, A query for an account). So
  the program that keeps the resource also reads whatever other programs show that account alone: its
  notices, its direct rooms, its read marks.
- In all else it is a program account. Its program and the account itself name it, pause it and revoke
  it; the network's operators and the validators' vote stop it. forge, ownership, approvals and every
  other program take it as they take any account.

identity does not see a resource go. The program that keeps it says so with `RevokeMany`, once it has
handed on what the account owns, since nothing acts as the account after that. The resource keeps its
revoked account for good, and a later ask for the same kind and id is refused, so nothing made later
under an id used before inherits what the first one owned. A program whose resources can be renamed, or
made again under the same name, therefore asks by an id it never gives twice, and not by the name.

`Resource` came to `Category` after `Category` could grow. A program or view built when `Agent` was its
only word cannot read the `Profile` or `Account` of a resource's account, so a network updates those
that ask before a program there asks for the first one.

## Showing a name and finding one

A screen asks for the accounts it shows: `Who { are }`, by number and more ways besides, answers each one's
name, picture, looks, kind, standing and what it is, without its keys. What an account is called is written
in one place, `Known::called`, and everything that shows or says one takes it from there (a program
through `ctx.called(n)`): an account of this network by its name, and one of a linked network by its
network's name before its own, `harbor/mina`. The network's name is the account's `home`, asked of
crosspond (`Called`), which gives no two networks one name and none of them this network's, so a
`mina` of another network never reads as the `mina` here, whatever their network calls itself. Where
crosspond calls it nothing, it is `link 4/mina`. Never show `name` alone of an account that may be a
linked network's. A name with its number after it is written by `name_and_number` alone, `mina
(account 9)`: round brackets in a name are written square there, so no name carries a number that
reads as the network's.

A person who types part of a name is
answered by `Find` with `Named { starts, programs }`, the accounts a word of whose name starts so, a page
at a time, by that word; a revoked account is found by no name. In a script written without spaces
every letter starts a word, so `철수` finds `김철수` (the words library's `starts`). An account of a linked
network is found by what it is called, `harbor/mina`, so by either part. `LinksFound { text, page }`
(the contract `store::found`) answers the same accounts, called so and without the programs' own, here
or on a linked network, as links with what each one is beside it. Nobody speaks to a program's own
account, a resource's or a computer's, so those are found only where `programs` asks for them. A program that
must know whom a typed name means asks `Who` with a `Name`: the one account of this network that
goes by it, or null where several do. The program accounts whose script calls a program are
`Find` with `RunBy`, under any id the program had; a resource's account has no script and is not
among them. A list of a network's people, of its agents, of its computers' accounts, of its programs'
accounts and their resources', or of the linked networks' users seen here pages through `Find` with `Of(sort)`,
which says too how many there are. None of these reads an account it does not answer, so
nothing walks `Every` account to show a name, to count or to look one up: that is for
the reader that must have every account, such as a program that seats everyone, and for a list of
all of them read a page at a time as it is scrolled.

The rows an account is found by (`by-name/`, what is left of its name from each of its words on,
`run-by/`, the program its script calls, and `among/`, its sort) are written with the account
(`finding::keep`, the one writer of an account). A network whose accounts are older than those rows
lists them as it is upgraded, a page a run, the names (`accounts-called`) apart from the rest
(`accounts-listed`); until the last page of each the finds it serves answer the same by reading every
account.

## Hearing that an account changed

A reader lets its question stand (`Who`, `Find`, `Faces`, `Named`, `RunBy`, `Among`, `Count`, `Get`, `Profile`,
`Answers`, `Being`, `Status`, `Statuses`, `HomeCard`, `Crossing`, `Departed`, `Asking`) and hears
each answer that moved. The contract's `tables` are for this program's own crates: no other names
them.

Another network can ask nothing here, so identity has the change brought to it: whenever the
`Crossing` of one of this network's own accounts comes to say something else (its name, its picture,
its `Nature`, a standing with it, or a key it seals with, set or retired), identity sends the program filling the crosspond role
`BringCard { account }`, and crosspond brings the new card to each linked network that has an older
one. A write that leaves the card as it was, such as a signing key added or a bio, brings nothing; nor does
an account as it is made, a copy of another network's account, or a program renamed in place. An
agent the network suspends, or lets act again, is brought like any other change of its card. One
that stops, or acts again, only with whoever manages it is not, since nothing of its own changed:
another network goes on showing it as the last card that crossed told it, active or suspended, until
a packet it sends or is named in carries its card again. A network that fills no crosspond role
brings nothing, and a refusal there undoes no change.

A program of this network hears that a person came: as `Create` or `CreateInvited` makes a user
account, identity announces it at the subscriptions role (`src/announced.rs`), at the account's own
address (`identity/<n>`), of kind `user-created` (`USER_CREATED_KIND`) and with `UserCreated {
account }` as its event. It names nobody as its cause, since the key that signed held no account
yet. It is sent in a run of its own in the next block (`scheduler_role::run_apart`), so nothing
a listener does stops or undoes the account. An agent, a program's own account, a node's, a copy of
another network's account and a key added are not announced, nor is an account of the founding,
which is made before any program could listen; and where no program fills the role, nothing is.

It hears too that an account stops, so that what waits on it can go to another. As `Pause`
or `RevokeMany` moves how an account stands (`Who`), identity announces it at
the account's own address in the same way, of kind `suspended`, `resumed` or `revoked`
(`Standing::kind`), with `StandingMoved { account, now }` as its event and whoever sent the op as its
cause, or nobody for the validators' vote. An op that moves nothing announces nothing: an agent its
manager resumes while the network still suspends it, an account revoked twice. An account the
network suspends stops every account it manages, however many, and only its own standing is
announced: whoever has to hear that an agent stopped listens at the agent and at each account above
it (`Profile` names its manager), and asks `Who` when any of them is heard of. Who stands above
it moves with `SetManager`, so that is announced there too, of kind `handed-over`
(`HANDED_OVER_KIND`) with `HandedOver { account, manager }` as its event and whoever sent the op as its
cause: whoever listens asks `Profile` again and listens above the new manager. A node's account, which
halo stops as its node leaves, is not announced.

A key that leaves an account and could open what its devices share (`LastLeft`) is announced there too, of kind
`openers-left` (`OPENERS_LEFT_KIND`) with `OpenersLeft { account, height, programs }` as its event: each program
whose device group it could open, with the newest generation. It wakes whoever tells people; `LastLeft` is what says so.

A key that comes to act as an account (`AddKey`, `AddKeyInvited`, `AddGuard`) is announced there, of kind `key-came`
(`KEY_CAME_KIND`) with `KeyCame { account }` as its event. valset hears it: the key may be a validator's, and then somebody
votes for it from now on. The key an account is made with is not announced apart: a person's comes with `user-created`,
and nobody acts as the account halo has made for a node.

Any key that is gone from an account is announced there, of kind `key-gone` (`KEY_GONE_KIND`) with `KeyGone { account }`
as its event, each time the number `KeysGone` answers for the account rises. The announcement comes in the next block and
the number has risen by then, so whoever hears it asks `Who` and takes nothing from the message.

## Link previews

`LinkPreviews { paths, page }` answers the link_previews contract (`store::labels`): an account's
link (`[account]`) reads as its name, and anything else as null.
