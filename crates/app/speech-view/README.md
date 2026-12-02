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
- **Connected:** the view posts a call header in the room, which tells the
  agent once how to answer (in the thread, first paragraph spoken; speech
  `Close` and `Ring` for a call-back), and each ask goes into that header's
  thread.
- **Delegation:** Responses delegation is the only path, and no ask carries
  the transcript. The setup names a backend model and an `ask_chief` function
  with `question`, `intent` and `opinion`; the backend calls `ask_chief` inside
  a `response.event`, and the view posts exactly those three as a "Voice ask"
  and answers the call at once (`response.item.create`, then
  `response.create`). A call without a question is sent back to ask again. The
  backend's `hang_up` function ends the call as Hang up does. The call's end
  posts only how it ended.
- **Reply:** the agent's next reply in the thread answers every ask still
  open. Its first paragraph is spoken word for word
  (`session.instructions.append` on no delegation; `commentary.append` would
  paraphrase), and the rest stays in chat. The voice speaks it as the agent
  writes it: harness `PostedWork` for the thread is watched, and each sentence
  of the forming post's first paragraph is spoken once it is finished. What was
  spoken is kept for that post alone, by the `post` call `PostedWork`
  names (`posting`), so the posted reply adds only what its own draft did not
  reach and the next answer starts from nothing. A spoken draft that
  never posts (its `post` call failed or was voided, or it broke off
  before any call) is a Problem row, and nothing more of it is spoken.
- **Transcript:** the call keeps its words as fragments (speech `words`), each
  named by who said it: the caller and the agent, or in a huddle whoever the
  room said was speaking at the fragment's `start_ms`. The timeline's lines
  are made from them by `words::lines`, merged by time with the call's steps.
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
- **Setup:** the shipped setup is `src/ask_chief_setup.json`: `ask_chief`
  and `hang_up`, the voice it speaks in, English unless the person asks for
  another language, an interruption policy that holds while the agent's
  answer is spoken, a voice that answers and delegates only speech addressed
  to it, and one that never claims an action it can't do. The voice speaks
  as chief, never as chief's relay: while an ask is open it says at most a
  short filler, and it says the answer as worded. When the speech
  owner starts a call and speech `Setup` is not the shipped one, the view
  sets it with speech `SetSetup` before `Open`; anyone else's call uses the
  setup speech holds.
- **Billing:** each `session.usage.updated` records speech `Bill` with the
  service's cumulative seconds, and the call's end records the last.
- **Failures:** every refused post, read, bill or close is a Problem row on
  the call's timeline, not only a log line. A speech changes feed that ends
  ends a call still connecting with why (its answer can no longer arrive);
  on a live one the view follows speech again and reads the session, so a
  close made meanwhile still ends the call; a chat feed that ends is a Problem row
  (the agent's replies won't arrive). The next Talk follows each again.
- **Reconnecting:** a live call whose network drops shows Reconnecting… and
  goes on; the host's `Connected` brings it back to Live (the host ends it
  once the path has been gone for RFC 7675's 30 s consent window).
- **Ending:** Hang up, the model's `session.closed`, or the speech session's
  row reading `Closed` all end the call. The agent may close the session (it
  is the session's `with`) when the person asked it to end the call, and
  then rings them back with speech `Ring`.

## In a huddle

- **Where:** the route `huddle/<call>/<channel>[/<thread>]`, which the huddle
  view opens when someone in a call presses its voice button. Until Talk here
  takes the lent room, the huddle's line says to pick the agent here, with Open
  Speech to bring this pane back; a pane or lend the host refuses ends that
  line, saying why. The agent is
  picked from the same list of agents the reader writes to; the session's
  room is the huddle's channel, `with` the agent. A members-only channel whose
  owner hasn't seated the agent (chat `Channel` and `Seated`, `admits`) offers
  no Talk and says why.
- **Audio:** `voice.join` in place of `voice.open`: the host hears the huddle
  room the huddle view lent to speech (`voice.lend`), mixing everyone's
  microphone with the reader's, and plays the voice on the reader's speaker
  and on the lent track for everyone. The lend ending (the reader leaves the
  call) ends the call; nothing ends it on a timer.
- **Who speaks:** each `VoiceItem::Room` names who is in the room and who
  speaks, and `at_ms`, how much input audio the call had sent then; the
  transcript names each input fragment by those cues. The huddle view offers
  Call an agent only on a host at wire level 45 or later (`at_ms` and the
  lend's `tracks`); an older host is told to update. A change
  of speakers is told to the model as silent context
  (`session.thinking.append`, "Speaking now: eddy (18)."), and at connect it is
  told it is in a group huddle and speaks only when called by name or plainly
  spoken to. Each Voice ask posted adds who asked (the last speakers heard) and
  who was in the huddle.
- **Shared transcript:** once connected, the call publishes its fragments on
  the seat's `words/{me}` track (lent beside `voice/{me}`) in stream mode, one
  object each, and the whole transcript in a new group whenever a listener
  comes or the host cut a group, so everyone seated reads it from the start.
- **Thread:** the call header is a reply in the huddle's thread (the thread
  the huddle is in, or its start post's), and the asks follow it there; with
  no thread named it is a new post in the channel, as in a direct room.

## Rings

The notifier follows speech and posts each ring that rings the reader as a
`NoticeKind::Call` notice. Its link opens this view in the ring's room
answering that ring, and the notice is withdrawn once speech says the ring
ended. A host that carries many accounts' notices runs it once for all of
them (`recipient`): each account's reader reads only on a speech change that
touches its own ringing.
