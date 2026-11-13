# speech-view

The `speech` program's view: a person talks to an agent by voice. The voice
model (the program's setup, gpt-live-1 on duckpond) answers what it can
itself and hands the rest to the agent, whose reply it speaks.
Shapes: `src/lib.rs`; the call's words and open work: `src/talk.rs`; screen:
`src/ui.rs`; notifier: `src/notifier.rs`.

## A call

- **Where:** the view's route names the direct room (`dm-<a>-<b>`) and,
  optionally, the ring it answers (`<room>/<ring>`). With no route, it lists
  the direct rooms the reader writes in (chat `PostedIn`) whose other account
  is an agent (identity `Profile`: a program account of the agent category).
  A room with a person offers no Talk, and speech `Open` refuses a `with` that
  isn't an agent. A refused read says so, with Try again, rather than an empty
  list.
- **Talk** (a press) first asks `op.allow` for chat: the person's one yes, for
  as long as the view is open, to the call's posts, which come from the call's
  events and never from a press. A no ends the call before it opens. Then it
  opens `voice.open` on the app's voice I/O with the data
  channel `oai-events`, and hands `voice.farewell` the `session.close` the host
  sends if the window closes mid-call. On the host's offer the view reads the first node
  speech `Serving` names and asks `voice.seal` for the offer sealed to that
  node for speech, with the call's one-time key; both go to speech `Open {
  session, room, with: agent, node, offer, to, answers }`. The session id is
  `<account>.<random hex>`. The view follows the session's row and hands its
  sealed answer to `voice.accept`, which the host opens with that key. A row
  opened before sealing ends the call.
- **Connected:** the view posts a call header in the room, and each ask goes
  into that header's thread.
- **Delegation:** no ask carries the transcript. Under Responses delegation
  (the owner's setup names a backend model and an `ask_chief` function with
  `question`, `intent` and `opinion`), the backend calls `ask_chief` inside a
  `response.event`; the view posts exactly those three as a "Voice ask" and
  answers the call at once (`response.item.create`, then `response.create`). A
  call without a question is sent back to ask again. The backend's `hang_up`
  function ends the call as Hang up does. Under client delegation,
  whose `session.delegation.created` carries no task text (OpenAI's live
  delegation guide), the ask is the person's words since the last delegation,
  up to its `offset_ms`. The call's end posts only how it ended.
- **Reply:** the agent's next reply in the thread answers every delegation
  still open. Its first paragraph is spoken (`session.commentary.append` for
  the newest client delegation, `session.thinking.append` for older ones;
  under Responses delegation one commentary on no delegation), and the rest
  stays in chat.
- **Cost:** the call's status line reads Live · time billed · its cost, beside
  the cost figures; the figure is the service's billed voice audio, which
  does not count a Responses backend's tokens.
- **Speaker:** a call on a host that lists both a loudspeaker and an earpiece
  (`microphone.devices`, a phone's) shows Plays on Speaker | Earpiece. The
  choice marks where the host says the call plays (the listing's `default`;
  neither while a headset plays it), read again once the call is live and
  after each pick. A pick asks `voice.output` unless the call plays there
  already, and a refusal is a Problem row. A host that lists no earpiece shows
  no choice.
- **Owner setup:** the Budget sheet's Use ask_chief delegation switch reads
  speech `Setup`. On sets the shipped Responses setup
  (`src/ask_chief_setup.json`: `ask_chief` and `hang_up`, and a voice that
  never claims an action it can't do) with speech `SetSetup`; off sets the same
  shipped client-route setup (`src/client_setup.json`), whose voice tells the
  person to tap Hang up rather than claim it. In both setups the voice answers
  and delegates only speech addressed to it, not people talking nearby. Only the budget's owner sees the
  sheet, and speech refuses anyone else's setup.
- **Billing:** each `session.usage.updated` records speech `Bill` with the
  service's cumulative seconds, and the call's end records the last.
- **Failures:** every refused post, read, bill or close is a Problem row on
  the call's timeline, not only a log line. A speech changes feed that ends
  ends a call still connecting with why (its answer can no longer arrive)
  and is a Problem row on a live one; a chat feed that ends is a Problem row
  (the agent's replies won't arrive). The next Talk follows each again.
- **Reconnecting:** a live call whose network drops shows Reconnecting… and
  goes on; the host's `Connected` brings it back to Live (the host ends it
  once the path has been gone for RFC 7675's 30 s consent window).
- **Ending:** Hang up, the model's `session.closed`, or the speech session's
  row reading `Closed` all end the call. The agent may close the session (it
  is the session's `with`) when the person asked it to end the call, and
  then rings them back with speech `Ring`.

## Rings

The notifier follows speech and posts each ring that rings the reader as a
`NoticeKind::Call` notice. Its link opens this view in the ring's room
answering that ring, and the notice is withdrawn once speech says the ring
ended. A host that carries many accounts' notices runs it once for all of
them (`recipient`): each account's reader reads only on a speech change that
touches its own ringing.
