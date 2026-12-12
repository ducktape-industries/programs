# Huddle program

Private invitations and public rooms use the same Call lifecycle and
per-account live seat. Start keeps its invitation semantics; StartPublic
alone adds public/<id> metadata. No legacy call becomes public. The stored
Call fields/encoding are unchanged, and new Op/Query/Reply variants append.

Public Join needs no invitation or admission. It writes the joining
account's camera/microphone/screen grant and subscription, never a wildcard seat.
It does not manufacture a ring. Leave revokes that person's seat before
last-person closure; End also revokes non-invited joined people. The last
Leave or End removes public metadata. Public rooms remain available while not ended and at least one account is
joined, including a lone host after private invitation waits expire. Private
Call.over semantics are unchanged. Discovery adds no timer.

PublicRooms uses SDK PageRequest/PageResponse over public metadata keys,
then filters eligible calls. The explicit default scans20 candidates
because this pinned SDK otherwise defaults to an unbounded page. Caller
limits are preserved. Empty filtered pages can have a next cursor; clients
must not treat them as the end. Rows contain id, optional title, creator and
joined count, not full rosters. PublicRoom is the bounded by-id read.

Tests cover unchanged private admission, public direct joining without
rings/wildcard seats, End/Leave/rejoin cleanup, and cursor traversal past
empty pages to all later eligible rooms. These source tests do not establish
native device release, network-bandwidth adaptation or deployed UI behavior.

## Calls held at a place

StartIn starts a call held at a chat channel, or at a thread under one of
its messages; anyone may send it whom that channel lets post (open, its
owner, or seated in a members-only room, as chat's `ChannelRow::admits`
says), and the channel must not be archived. huddle asks chat's `Channel`
and `Seated` queries, so the place is chat's to say. One call is live at a
place at a time: StartIn there is refused while it is, and takes the place
once it is over. Join takes, besides those asked and public joiners,
anyone the call's place lets post. InPlace, InChannels and HeldAt read
what is live where; LinkPreviews labels `call/<id>` links for chat. Each
seat also publishes `voice/{account}`, the voice its holder called in, and
`words/{account}`, that voice's transcript, which everyone seated reads.

## What is asked, and how it runs out

A ring (Start, StartIn, Invite), a knock (Knock) and a let in (Admit) each
stand as one row, ask/<call>/<account>, from the op that asks until
something ends it: a Join, a Decline, a Leave, an answer at the door, the
call's end, or its run-out. The op that asks books a RunOut with the
scheduler RING_BLOCKS, KNOCK_BLOCKS or LET_IN_BLOCKS blocks on, and that
run takes the row away if it is still the same ask, so every end of a
ring, a knock or a let in is a write its readers hear; none of them reads
the clock. Ringing, Knocks, Doors and LetIn read these rows, and a call is
not over while a ring or a knock stands in it. RunOut is this program's own
scheduled run alone. A call's own wait for knocks (WAIT_SECONDS) and a seat
unheard for as long still go by the chain's time.
