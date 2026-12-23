# Push

The program at a network's `push` role gets the network's notices to phones and browsers whose app is
closed. It holds the network's route: the key of the node that sends, and the relay that hands each
wake to a phone maker's push service. The relay is the app publisher's HTTPS daemon (`pushd`), because
only the publisher of an app may push to it, and it takes batches from the sending keys one network
keeps. No notice travels through crosspond, and neither the relay nor the chain reads one.

What a device, a sender and a relay say to each other is the `push-contract` crate
(`crates/app/push/contract`), and an installed phone reads it for as long as it is installed, so its
shapes only grow. A shape that is sealed is still in the interface: `Sealed<T>` and `Reads<T>` carry
their `T`, so a deploy that would change what an installed phone reads is refused as any break is.

## Giving a network push

`SetRoute { route }`, by the validators' vote or the holder of this program's name. A network that has
no route shows its notices only while the app is open, and `Routed` answers null.

- `key`: the node key of the node this program is placed on, whose placement signs every batch.
- `relay`: where the relay is reached (`at`), the key a device seals its provider token to (`key`) and
  the key a browser subscribes with (`web`, null where the relay reaches no browser). The keys are the
  app publisher's, and a network that already sends through that relay answers them in its own `Routed`.
  `at` is the relay's https URL, asked through egress's public `http` service, or the name of an egress
  service registered on this network whose endpoint's base is that URL. With a named service a
  network can keep `http` closed, which any program may ask for any public URL. A name means nothing on
  another network: there, read the URL from the `base` that network's egress answers in `Endpoint`.
- `link`: the crosspond link to the network that keeps the sending keys the relay trusts, or null on
  that network itself. Over a link the role sends its peer `Delegated { key }` and returns the packet's
  sequence, so the caller can follow crosspond's status; submission is not the peer's acceptance.

Setting another route, or null, revokes the key at the former link first. `Update` returns the former
link and the revocation's sequence, or `Disconnected` when none can travel on it, and the new grant's
sequence if one was sent: a peer still holds a revoked key until the revocation or its own link's end.

## Operations

- `SetRoute`: above.
- `Delegated`: only a crosspond delivery proven to come from the peer's push role sets or clears the
  key kept for that delivery's link.
- `Enroll { sender, sealed }`: a device key, for its own account. It replaces the device's sealed
  enrollment for the current sender and takes the next enrollment order. `Unregister` removes the
  device's own row, route or none.
- `Send`: signed by the route's sending key: a batch's signed header, a blob of its body and, in the
  body's order, the registration each wake was built from. Push posts the body to the relay at
  `/v1/batch` through egress, with the header in `push-batch`, and reads the relay's `Receipt`. Each
  wake it calls gone removes its registration while the row still holds that ciphertext. A relay that
  says the batch can never be taken (400, 421) ends it with no receipt; any other answer fails the op,
  and the sender keeps the batch.
- `SetSender` and `Register` are refused, and `Route` answers null: an app that knows only them reads
  no letter of today's, so it finds no route and enrolls nowhere. A route `SetSender` set before is no
  route any more: the network runs `SetRoute` once, which revokes the key at that route's link if it
  names another, and until then no notice reaches a phone. A device registered then is passed over
  until its app enrolls it. The sender's batches count on from the ones it built for that route,
  because a relay sends no batch of a key whose number it took already.

## Queries

`Routed` reads the route. `Sender { link }` answers the key and path in effect for a peer's link, or
for this network where `link` is null: what a relay asks, in the bytes `sender_query` and
`sender_reply` hold. `Outbound` is the key and path the home sender signs with. `Devices` pages an
account's registrations still active for the home sender: its keys hold, at the generation enrolled,
and the sender is the route's. `Registered` is one device's row as kept, by which a device sees that
its enrollment no longer stands. `Registration` answers the same bare, to an app installed before
`Registered`, which asks it before it leaves. All are public and answer ciphertext.

## What a device enrolls, and what it is told

A device seals an `Enrollment` to the sender: who holds it (`Holder`: network, account, key and that
key's generation), the key its letters are sealed to, and its provider token, itself sealed to the
relay with the network's name, so the sender never reads the token and the relay refuses it from
another network.

Each wake carries one `Letter`, sealed to the device. `Told { holder, change, what }` says of which of
the device's networks and accounts it is, the number of the notice's change at the notifications role,
and what to do:

- `Notice`: show it. The device reads its words from its own network (the notifications role's
  `Told`), so the words are the programs' and change with them, never with the app. A device that opens a
  letter asks nothing older, so a network Sets the program in that role before this one.
- `Ring { by }`: someone is waiting now. `by` names the caller, because a phone must name one before it
  can ask anything.
- `Over { added }`: the notice or ring that change `added` told is over. Take it down.

`Letter::open` answers none where the letter is another key's, and `Unread` where it is this device's
but in a shape it does not know, so a phone says that something came from that network rather than
nothing.

A phone reads and writes these for as long as the app is installed, and its network, the relay and the
app each change on their own day. So an `Enrollment`, a `Token` and a `Letter` are each sealed as an
`Open`, and `Routed` and `Registered` answer one: a field added last is passed over by an end built
before it. The relay also opens a token sealed bare, as apps installed before that seal it:
its first length is its network name's, and so never that of all that follows, as an `Open`'s is. A new
kind of letter or of `what` reads as `Unread` on such a phone.

The relay learns the class alone, in the clear: `alert`, `ring`, `ring over` or `withdraw`. It picks the
provider request from it.

## Sending

The placement on the sending node follows the record of the program at the `notifications` role through
the keys `notifications-contract` names. A notice wakes devices by the strength its change carries
there: a ring as a ring, an alert as an alert, the end of either as `Over`; anything else wakes nothing.
What is over before it left wakes nobody, and an end goes only to a device that was handed the notice.

A notice goes to one device of the account, the one enrolled last. Once any device has said it received
through a number (`received/<account>`), no alert at or below it goes to another (orthory, engineering
18421): a notice one device has received is not sent to the next. A ring is sent all the same, since
someone waits for the person now and an open app on another device receives it at once. When the
account's first device goes (it unregistered, the relay called it gone, a newer one enrolled) before
the account received what it was handed, what is still unreceived and still stands goes to the next.

The sender keeps, in one write, the record it follows, the change and the enrollment it has read
through, its count of batches, the batch not yet answered, and through which change that batch hands
each account its notices. So whatever fails or stops, an account counts as handed exactly what a kept
batch holds. A batch is written there before it leaves and stays until the relay answers it: any
failure hands the same batch over again, under its own number, at the sender's next event, before any
later one. The relay answers a number it has already taken with that batch's first receipt and sends
nothing, so a device is woken once unless the relay lost its own record. A placement that starts again
is handed every enrollment, and takes those past the one it had read through as if just written.

The sender follows the role's own row too (`tables::ROLES` of `programs-contract`), so when another
program takes the `notifications` role it goes on with that one's record at once, from its newest
change. What an account was handed is kept with the record its number is of, and a number is never read
against another record.

All of it is kept in the node's own store, as `place` and `marked.<account>`. A node takes only letters,
digits, `.`, `_` and `-` in such a name, not led by `.`, and refuses any other: the run ends there and
wakes nobody. The node the tests play refuses the same names.

Each batch's header, signed under the program's `push-batch/v1` purpose, binds the path, the relay, the
number, and the length and digest of the body. The relay reads the sender's authority from the network
that keeps its trusted keys and checks the signature before it reads the body.
