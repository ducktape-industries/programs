# push

A phone is woken by its maker's service, and only the publisher of an app may ask that service to wake it. So a
network does not reach a phone by itself. One of its computers runs push, follows every account's notices, seals
each one that rings or alerts for that person's phone, and hands it to the app publisher's relay, which wakes the
phone without being able to read it. Which computer that is and which relay it uses is the network's route. With
no route the network works as ever, but its notices and calls show only in an app that is open.

What becomes a notice, and how loud, is not push's to say: that is attribution's, whose guide tells how to reach
somebody who is away.

## When a phone stays quiet

Go down these in order. The first that answers as described is the reason.

1. `"routed"` answers null: nobody's phone rings on this network. Say so and offer to turn it on, which is below.
2. `{"devices": {"account": 12, "page": {"after": null, "limit": null}}}` answers no device: the app was never
   opened on a phone of theirs while signed in to this network, or never allowed notifications in a browser. They do
   that once, on that device. A phone stands here even where its own settings keep the app's notifications from
   showing, which nobody but its person can see: have them look there too.
3. `"waking"` answers null while there is a route: the link to the relay's network is closed, and crosspond's `Link`
   says why, or push no longer runs on the computer named by the route's `key`: halo's `Does` for that key.
4. That computer is off. Nothing goes out until it is on again.
5. `"handed"` answers `failed` with why, and stays so when you ask again: the relay is down or turns this network
   away. The sender keeps the notices and hands them over until the relay takes them, so they ring late and are not
   lost. Tell whoever runs the relay. One that is `out` for minutes was given to a computer that sleeps, and goes
   by another with the next notice.
6. Their computer was up. An alert then waits a minute for them to see it there, and goes to no phone if they did.
   A call waits for nobody.
7. They have more than one phone. Only the one whose app enrolled last is woken.
8. The route goes over a link and that network turned this one's phone notifications off: crosspond's
   `{"connection": {"network": "<their genesis id>"}}` lists `push` under `theirs` as declined, or not at all. Its relay
   then drops what this network sends, and nothing here says so: `handed` reads `over`. Only its people turn it on
   again, and notices go at once from then on, without those of the time between.
9. That network lets only so many of this one's go a day, and as many went: `"waking"` answers `limit_reached` with the
   `day` and how many it takes, `a_day`. No phone here rings, for a call neither, until that day is over in UTC.
   People find what came meanwhile in the app. Say until when in their own time, and ask that network's people for
   more if it was an ordinary day.
10. What happened doesn't ring at all, or they silenced it themselves, the whole app or one room: attribution's
    guide, `## Reach a person who is away`.

Say which one it was in a sentence, not the list you went through.

## Turn phone notices on

People get calls and mentions on a locked phone. It takes a link to a network that already keeps the relay's keys,
most often the one the app comes from, and one computer of this network that sends. That computer reads each notice
to seal it; the relay and the phone's maker can't. It is worth offering once a network has such a link, and when
somebody asks why their phone is quiet. A founding may have left its founder one request for all of it: look among
what waits for them (approvals' `Asked`), and point to that one.

1. **A computer that sends.** Pick one that stays on. halo's `Does` for its key should list both push and egress
   with `stands` filled and nothing in `lacks` or `kept_back`; push reaches the relay through egress, which needs
   `http` there. A network founded with both has this from the start. Where something is missing, halo's guide says
   who puts it right. If push itself does not run here, its people add Phone notices on the app's Software page.
2. **The route.** `route_through` names the network whose relay is to be used, by its genesis id as crosspond's `Links`
   answers it, and the computer that sends:

   ```json
   {"route_through": {"network": "<their genesis id>", "key": "<the computer's node key>"}}
   ```

   That network's push answers with the relay it uses itself, so nobody copies one. The op is the validators' vote's,
   or whoever holds this program's name. Ask them to sign it, through approvals, and say in the request that phones ring
   from then on and that `{"set_route": {"route": null}}` takes it back. It may be asked before that link is open, and
   waits for it.
3. **How it went.** `"route_asked"` says what it still waits for, or `ended` with why: their crosspond does not open
   `push` to this network, their push is older than this, or they have no relay either. One that ended is not tried
   again: ask anew once that has changed. Where they can't answer but told you their relay, name it yourself:

   ```json
   {"set_route": {"route": {"link": 1, "key": "<the computer's node key>", "relay": {
     "at": "https://push.example.org", "key": "<their relay key>", "web": "<their relay's web key, or null>"}}}}
   ```

   A network that keeps the public web closed names a service of its own in `at`: register one in egress with the
   relay's address as its `base`.
4. **See it.** `Waking` answers that key. People whose app is open are enrolled by it, so `Devices` begins to answer
   for them; have one lock their phone, mention them in a room, and ask whether it lit up.

## Limit what linked networks send

Only for the network whose relay the others use: here `routed` answers a route with `link` null. Its name stands behind
every notification of theirs, and a linked network that goes wrong can send without end.

1. **See who sends how many.** `{"sent": {"page": {"after": null, "limit": 500}}}` answers each of them with its `name`,
   its `total` and, in `days`, what it sent on each of the last days it sent any. Today is the newest block's time
   divided by 86400000. Many more than on its days before is what to look at first.
2. **Limit them.** One number holds for all of them, and one that needs more than the others, or should get less,
   has its own:

   ```json
   {"set_limit": {"a_day": 5000, "network": null}}
   {"set_limit": {"a_day": 40000, "network": "<its genesis id>"}}
   ```

   `a_day` null takes either away, and `"limits"` answers what stands. Take a number far above the busiest day `sent`
   shows: an ordinary day must never reach it. A network past it rings no phone, for a call neither, until the next
   day begins in UTC. What it sent meanwhile is not sent later, its people find it in the app, and `kept_back` counts
   it. Its own `"waking"` tells them so. Whom crosspond's `Holder` names sets it, else the validators' vote: ask them
   through approvals.
3. **Stop one.** crosspond keeps who may do what here, so it is asked there, by whom `Holder` names or the vote:

   ```json
   {"decide": {"network": "<its genesis id>", "decision": {"stop_taking": {"role": "push"}}}}
   ```

   Its notifications end with its next batch, and `{"take": {"role": "push", "welcome": null}}` as the decision lets it
   send again. Until then its people's phones stay quiet for everything, calls too.

## Links

push has no screen. The card of a task or a call is put on a lock screen from that thing's own page in the app, by
its person: an op of yours can't put one there.

# Inside push

What only somebody who changes this program, or writes a device, a sender or a relay for it, needs. What the three
say to each other is the `push-role` crate (`crates/roles/push`), which any program in the push role answers by. An
installed phone reads it for as long as it is installed, so its shapes only grow; `push-contract`
(`crates/app/push/contract`) is that and what this program, its node code and the relay have beside it. A shape that
is sealed is still in the interface: `Sealed<T>` and `Reads<T>` carry their `T`, so a deploy that would change what
an installed phone reads is refused as any break is. The relay is the app publisher's HTTPS daemon (`pushd`). No
notice travels through crosspond.

## The route and the ops around it

- Over a link, `SetRoute` sends the peer `Delegated { key }`. Setting another route, or null, revokes the key at the
  former link first. `Update` returns the former link and the revocation's sequence, or `Disconnected` when none can
  travel on it, and the new grant's sequence if one was sent: a peer still holds a revoked key until the revocation
  or its own link's end. Only a crosspond delivery proven to come from the peer's push role sets or clears the key
  kept for that link.
- `RouteThrough` needs none of the relay's values. Once a link to that network is open, the role sends the same
  `Delegated`, which answers `RelaySaid`: the relay that network's own sender uses, by the URL another network reaches
  it at (one it names as an egress service, by the base egress answers for that service), or why it has none to say.
  That answer is the route from then on, as if `SetRoute` had named it, and until it comes the route that stood keeps
  standing. push hears of a new link at crosspond's address and asks over it in a run of its own (`AskOver`), since
  asking waits for the packet's number and a delivery waits for nothing.
- A network keeps the key it is told, whatever it answers. One that named no relay is told the key of the route that
  goes over the link, or that none does.
- An answer counts only for the asking it answers. `SetRoute` or another `RouteThrough` in between ends the first, whose
  peer is told that the key holds no longer.
- `Waking` is null while no route is set, its link is closed or push has no place on the computer that holds its key.
  Somebody who stops push there leaves the route as it was, so whoever shows whether phone notices are on reads this
  and never `Routed`.
- `Enroll` takes the next enrollment order. `Unregister` works route or none.
- `RaiseCard` is refused too where no program is at the `subscriptions` role, since nothing would move the card.
- `Seen` is kept under `seen/` only while another device of the account is registered with that sender, and until
  the sending key took it in.
- `Wait` books `Waited` with the program at the `scheduler` role a minute (`WAIT_MS`) on, which writes
  `waited/<account>` for the sender to follow.
- `SendBatch` is a batch's signed header, its body and, in the body's order, the registration each wake was built
  from. Push posts the body to the relay at `/v1/batch` through egress, with the header in `push-batch`, and reads
  the relay's `Receipt`. A row is removed only while it still holds the ciphertext the batch names.
- The answer comes blocks after the op applied, and an op that waits tells nobody how it ended, so push writes how
  the batch stands to `handed`, which the sender follows and `Handed` answers. It is `Out` as the op applies, `Over`
  once the relay took it or says that it never will (400, 421), and `Failed` with why by anything else: no
  computer took the request, the connection was cut, another status, a body that is no receipt. New code of push
  ends the runs that wait, so a batch that is out then fails as the code changes. Where a batch was handed twice, it
  is over by either answer and failed by the newest try alone. Push holds the body as a blob while the batch is out.
- A route set before relays named a web key (`route`) is no route any more: the network runs `SetRoute` once, which
  revokes the key at that route's link if it names another, and until then no notice reaches a phone. A device
  registered under it stays unread, so the sender drops it when it next looks for a phone of that account, and it is
  woken again once its app enrolls it. The sender's batches count on from the ones it built for that route, because
  a relay sends no batch of a key whose number it took already.
- `MaySend` is what a relay asks before each batch: the sender of a link, the limit, the day and what it told of that
  day so far. It names a linked network's key only while crosspond lets that network use `push` here (`opened_by`),
  asked as the relay asks and kept nowhere, so turning that off ends its notices with the next batch. The key itself
  stays with the link and counts again once the network is let back in, since its push has no reason to send it twice.
  The relay answers a batch of a network that none is named for with 421, or that network's sender would hand it again
  with no end. `Sender` answers the key alone, for a relay from before there was a limit.
- `SetLimit` keeps the number for all, `limit`, and one network's own, `limits/`, which goes before it. Who may set
  them is who says what linked networks use here, since it is the same decision: crosspond's holder or the vote
  (`lets::by_whoever_holds_links`). The relay reads what holds with each batch, lets so many wakes through that the
  day's count does not pass it, and keeps the rest of the batch back. It takes such a batch like any other, or its
  sender would hand it again for hours and ring all of it at midnight.
- The sending network learns that its limit is reached from the relay alone: the answer to each batch says it in the
  header `push-limit-reached`, as `<day> <a day>`, for as long as it is so. It is no field of `Receipt`, since a push
  from before batches were handed again takes a longer receipt for a fault. push keeps what the newest answer said
  (`limit-reached`), and `Waking` answers it until that day is over here. Another route forgets it.
- Only the relay knows how many went, since no notice travels over this chain. So it tells: `Tally` holds what it
  counted of each network from the start of a day, and the same told again, or less of it, adds nothing. It is signed
  with the relay's own key, which `routed` names and which holds no account, so it is let past the first line of
  `execute` for this op alone, and only while the route is this network's own. That key can write these counts and
  nothing else. What it told stands under the network, `sent/`, and not under the link, so linking anew starts no new
  count. The newest 31 days it sent on are kept beside the total, and one before them, told late, counts no more:
  nothing is left to say whether it was told before.
- The day is that of this network's newest block, in UTC, and the relay counts by it. It starts a day from what it told
  of it before, so one that starts again goes on counting, and lacks at most what it had not told yet.
- A registration counts as active
  while its key holds, at the generation enrolled, and its sender is the route's.

## What a device enrolls, and what it is told

A device seals an `Enrollment` to the sender: who holds it (`Holder`: network, account, key and that
key's generation), the key its letters are sealed to, and its provider token, itself sealed to the
relay with the network's name, so the sender never reads the token and the relay refuses it from
another network. A card's `Enrollment` holds the same of the card: the address it shows, the key
its words are sealed to, the token that moves that one card, and how many bytes of words its device has
room for.

A device's last field, `by_digest`, says that it reads a letter whose holder has the SHA-256 of its key in the
key's place. A key of ML-DSA-65 is 1952 bytes, three quarters of a letter, so a device that says nothing of it, as
one from before does, is sent its key whole and has no room left for more than a few words of a notice.
`Letter::open` takes a letter that names the key either way.

Each wake carries one `Letter`, sealed to the device. `Told { holder, change, what, says, pad, in_short }` says of which of
the device's networks and accounts it is, the number of the notice's change at the notifications role,
and what to do:

- `Notice`: show it, as `says` has it. A phone woken for a notice has seconds to show it and may have no way
  to its network just then, so what the notice says comes with it.
- `Ring { by }`: someone is waiting now. `by` names the caller, because a phone must name one before it
  can ask anything. Where no account rings it is none, and the phone says the title `says` has.
- `Over { added }`: the notice or ring that change `added` told is over, or its person saw it on another
  device. Take it down.

`Says` is what the notifications role's `Told` answered push of the notice as the sender wrote the letter: the
notice, its words and what it is made of, so the words are the programs' and change with them, never with the
app. Beside them stands who said it: the name, the blob of the face and whether it is an agent. The chain keeps
the letter as ciphertext. A notice taken back later is told so by its own `Over`. Every letter takes
`cards::ROOM` bytes, so that a push holds it and its size tells the relay and the provider nothing of what it
says: `pad` fills up a shorter one, and a longer message is cut, body and text, and ends in `…`. Neither is cut
to less than `LEAST` bytes, about what a locked phone shows of a message, since a device shows what `says` has and
asks no network for the rest. A ring alone is said with less, for its title is all a phone shows of it. `says` is
none, and the device reads the notice from its own network (`Told` there), where

- the program at the notifications role has nothing left to say of it;
- it does not fit once its text is cut that far, or holds a message said sealed that does not fit whole, since what is
  sealed cannot be cut. `in_short` then has the notice without it, in the words that stand for it, and the device
  says those where its network does not answer in the time its system gives it;
- the sender was built before letters said it, or before a ring's did.

`Letter::open` answers none where the letter is another key's, and `Unread` where it is this device's
but in a shape it does not know, so a phone says that something came from that network rather than
nothing.

A phone reads and writes these for as long as the app is installed, and its network, the relay and the
app each change on their own day. So an `Enrollment`, a `Token`, a `Letter` and a `Saw` are each sealed
as an `Open`, and `Routed` and `Registered` answer one: a field added last is passed over by an end built
before it. The relay also opens a token sealed bare, as apps installed before that seal it: its first
length is its network name's, and so never that of all that follows, as an `Open`'s is. A new kind of
letter or of `what` reads as `Unread` on such a phone.

The relay learns the class alone, in the clear: `alert`, `ring`, `ring over`, `withdraw` or `card`. It
picks the provider request from it. A card's class also says when the move was made, the number of the
stage under way and whether it is the card's last, because the phone's system reads those itself. A card's
words are not filled up as a letter is, so their size tells how long they are.

## Cards

A card shows how far along one thing is (a task, a call) outside the app, for as long as the thing is
under way. Its person puts it up, from the app: push starts none, since a card nobody asked for is
noise and Apple refuses an app that pushes one. push knows no program that has cards. A device names an
address and how that address's program is asked its `link_progress` (`ProgressAsk`, the two tags), and
that is all a program owes to be shown: it answers the query, with how the card looks, and it announces
at the thing's address what changes the answer (the store crate's `progress`).

`RaiseCard` keeps the card under its device, `cards/`, and under its address, `cards-at/`, and
subscribes push to the address with the first card of it; the last one to go unsubscribes. What is
announced there puts the next order in `moved/<address>`, and so does raising a card, so a card is sent
how things stand once it is raised even where they moved while its op was on its way.

The sender follows `moved/`. For each address that moved it asks the program its progress once per card
standing there, as anyone may read it, takes the card the program drew of it, or for a device from before
that (`EnrolledCard::draws`) and a drawing too large its words cut to the room the card's device has, and
never past what one push holds (`Progress::within`), fills it up to that room with zeros behind, so that
its size tells the relay and the provider nothing of what it says, and seals it to the key that card alone
holds: the phone's system draws the card with the app closed, and may read no key kept anywhere else
then. A thing that is over is told as such, and its card's end is sent in the next batch, since the
relay hands one batch's wakes out together, to come down after as long as the program says it `stays`;
one that no longer answers, because it went into a personal folder say, ends at once with no words.
A program that refuses or answers in another shape moves no card.

Each push of a card carries a time later than the last one sent, since a phone passes over an older
one. The node keeps that time as `cards`, apart from the notices' `place`. It keeps no count of the
moves it told: a row stands only for a card that is up and a push says how things stand now, so a
placement that starts again tells every one of them, and what stopped or was refused half way is told
then.

A card's row goes in one of three ways:

- its device says so: it took the card down (`LowerCard`) or unregistered;
- the relay calls it gone, since its end arrived or its token is dead. An end the phone's maker did not
  take leaves the row, and is sent again when the placement starts again;
- the sender can send it nothing (`DropCards`): the route's sender or the key's membership moved since
  it was raised, its seal does not open, or nothing seals to the key it gave. The sender meets such a
  card at the next move of its thing, or as it starts to follow the cards, and it holds up no other.
  A device that sees its card's row gone raises it again.

## Sending

The placement on the sending node hears of the notices from whichever program fills the `notifications` role.
That program answers them to push alone (the trait's `ToCarry` and `Told`), and push passes them on, by its own
`ToCarry` and `Received`, to the key its route names alone. The placement follows how far the notices go: a
`ToCarry` with a limit of 0, by the trait `followed`. So whatever rows the notices lie in, one more of them wakes
it, and so does another program in the role or another route. A notice wakes devices by its strength: a ring
as a ring, an alert as an alert, the end of either as `Over`; anything else wakes nothing. What is over before
its letter is written is not sent.

A notice goes to one device of the account, the one enrolled last, called its phone here. A ring goes at
once, since someone waits for the person now. An alert goes at once too, unless another of the account's
devices is up, such as a computer that is never turned off. That device shows the alert as well, but that
a device showed it says nothing of whether its person saw it, so what one device received still goes to
the phone: the alert waits a minute first, and goes if nobody saw it by then.

- **Another device is up** while the account's last alert was received by another key than the phone's
  (`Received`). An alert that comes while one waits
  waits too, for that device may not have said yet that it received the one before. The first alert after
  the device went off still waits; when its wait ends and the device never received it, everything that
  waits goes, and the next alert goes at once.
- **What was seen** the account's devices say with `Seen`, sealed so that no one but the sender learns
  which notices those were. An alert that still waits is dropped. One that went is taken down on the phone
  with an `Over`, unless the phone itself says it. A notice no alert was made of is passed over.
- **The minute** is the chain's, since a placement has no clock. The sender lands one `Wait` for a page
  of notices before it keeps its place among them, and follows `waited/`. A run that stops between the two
  books that wait again, and the second to end finds nothing left to send.

An alert seen while it waited, or taken back before its letter was written, never went, yet its end is
sent once the sender's page reaches it, and the phone finds nothing to take down.

When the phone goes (it unregistered, or the relay called it gone), every alert and ring that went to it
goes to the device enrolled before it, but for those that are over or were seen. So the sender keeps each
that went with the enrollment it went to, for as long as the account has such a device. A device enrolled
later is owed nothing from before: its app is open as it enrolls and shows what stands, and a phone that
only enrolled anew had it all already. What waits while an account has no device left goes nowhere.

While this node cannot send (the network has no route, its link is closed, another node holds it) the
sender passes the notices by, and what came then wakes nobody, nor does a batch the relay was not done
with. It keeps the notice it reads on from, and one whose key the route does not name is told of none
until it does. What it knew of an account's alerts before that is no longer
known to stand, so of those none that waited goes, and none goes to a device enrolled before. What
devices said was seen meanwhile still lies under `seen/`, which every run empties, and is taken down on
the phone.

One batch is out at a time. The relay keeps the last number it took of a sender: it answers that one with
the first receipt and wakes nobody by a lower one, so a batch that overtook another would lose it. So the
sender goes on only once `handed` says that its batch is over:

- **It failed.** That is what has the sender hand the same batch over again, at once and under its own
  number, as often as it fails. While the relay is down that is an op and a request every few blocks, of
  the size of the batch.
- **It is out.** The sender waits. Where a computer that egress gave the request to never answers,
  nothing says so. So for each alert and ring that comes to somebody with a phone after the newest try,
  the batch that is out is handed again once, by whichever computer egress picks then, and the relay
  wakes nobody twice. Until such a notice comes, a batch that a silent computer holds waits, and what is
  due behind it, a card's move too.
- **It is over**, or its route is gone. The next batch takes everything that is due by then.

What is due meanwhile stays where it is found, so what goes in the end is how things stand by then: the
notices are not read on while a batch is out, `seen/` keeps what was seen, and the node keeps as `left` the
accounts whose enrollments moved or whose wait ended and the cards that moved. As a letter is written the
notifications role is asked what the notice says, and one that it says nothing of, as one taken back
meanwhile, is not sent. A card is told once how its thing stands, however often that moved. One batch
holds a page of each, and cards in the room that is left, so none of them waits for another to run dry.

The sender keeps, in one write, which program tells the notices, the notice and the enrollment it has read through,
its count of batches, the batch the relay is not done with, body and all, and what that batch makes of each
account's alerts: through which one it met them, which wait, and which went to which enrollment. So
whatever fails or stops, an account counts as told exactly what a kept batch holds. That write is the
only one a batch waits for: what it makes of each account's alerts goes under the account once it is
handed. A device is woken once unless the relay lost its own record. A placement that starts again is
handed every enrollment, and takes those past the ones it had read through as if just written. A device
whose key nothing seals to is passed over. One whose enrollment does not read (an older app's shape, a
seal to another key) is passed over too and named in `DropDevices`: its row goes, so nobody takes it for
a phone that is reached, and an app that sees its row gone enrolls again.

When another program takes the `notifications` role, the sender goes on with that one's notices at once, from
its newest. What became of an account's alerts is kept with the program whose numbers they are, and a number is
never read against another's.

All of it is kept in the node's own store, as `place`, `followed`, `left`, `handed.<account>` and
`cards`. What a sender from before alerts waited kept as `marked.<account>`, and in `place` beside it, is
read once and kept anew. So is a batch whose body an older sender put on the node: it is read from its bundle, which is
let go. A node takes only letters, digits, `.`, `_` and `-` in such a name, not led by `.`, and
refuses any other: the run ends there and wakes nobody. The node the tests play refuses the same names.

Each batch's header, signed under the program's `push-batch/v1` purpose, binds the path, the relay, the
number, and the length and digest of the body. The relay reads the sender's authority from the network
that keeps its trusted keys and checks the signature before it reads the body.
