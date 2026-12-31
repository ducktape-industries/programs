# speech-view

The `speech` program's view: a person talks to an agent by voice. The voice
model (the program's setup) answers what it can
itself and hands the rest to the agent, whose reply it speaks.
The screen, whom it has picked to call and the budget: `src/lib.rs`; one call, from
Talk to the next Talk: `src/call.rs`; the call's words and open work: `src/talk.rs`;
what is drawn: `src/ui.rs`; what is told aloud: `src/heard.rs`.

## A call

- **One value:** Talk makes a `Call` from whom the screen has picked then: the agent,
  the room, the huddle, the ring. The call keeps them, and its posts, the replies it
  speaks and its end follow them alone. A route opened mid-call changes the pick, not
  the call; the screen shows the call until it ends, then whom was picked since. The
  next Talk makes another `Call` and lets this one go whole, though one that still
  posts to its thread or closes its session lasts until that is done.
- **Reply in** (`src/language.rs`) offers Auto and each language this view brings.
  In each pack `this_language` is its name in that language. `model_language` is
  its distinct, stable name in English: the model hears it and the screen and
  call remember it, including the choices made before there were packs. Neither
  comes from a network edit. The setup still applies to all calls. An explicit
  choice goes to the voice model as silent context when the call connects;
  changing it on a call tells the model once, even changing back to Auto.
- **Where:** the view's route names the direct room (`dm-<a>-<b>`) and,
  optionally, the ring it answers (`<room>/<ring>`), sent only if it rings still as
  the call opens (speech `Ring`): speech refuses a call that answers one answered,
  declined or run out. A route that names no direct room leaves the pick as it is and is
  said over it. With no route, it lists
  the agents the reader has a direct room with (`rooms`' `Directs`) and may ask
  (`agents`' `Askable`), a page of its rooms at a time with Show more, so it reads
  its own rooms and never the network's agents. A room with a person offers no Talk, and speech `Open` refuses a `with` that
  isn't an agent. A refused read says so, with Try again, rather than an empty
  list, and where nobody reads (no account here, or this device's key not open) the
  screen says that instead (`view::nobody`).
- **Its own place:** a call made from a direct room, or from a huddle in one, is written at its
  session's own conversation (speech's resource `session/<session>`, `speech_contract::told::place`)
  and never in the room, encrypted or not. So is one from a huddle in any other room that is
  encrypted, where `messaging`'s `Heads` says so: the keys to a room are its own view's
  alone, and nothing is taken in an encrypted one in the clear. It is settled as the call
  is made (`With::is_written_apart`). What is asked there and answered
  anyone who reads the network can read, so the screen says that above its controls (in a huddle,
  under whom it calls) before a call and while it goes on. "Open in thread" opens that place.
- **Talk** (a press) first asks `op.allow` for the program that fills `messaging`: the person's one yes, for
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
  opened before sealing ends the call. An `Open` in
  doubt is waited out until the block that carried it says how it ended, and one no
  block took ends the call: it never reached the network.
- **Connected:** the view posts a call header at the call's place, which tells the
  agent once how to answer (in the thread, first paragraph spoken; speech
  `Close` and `Ring` for a call-back, with whom to ring and the direct room, which the agent
  reads nowhere else), and each ask goes into that header's
  thread. The header, each ask and the ending tag the agent (`<@N>`), which is
  how a post hands an agent the turn wherever it stands: without the tag a
  huddle's thread gives it to whichever agent answered there last, or to none.
- **Delegation:** Responses delegation is the only path, and no ask carries
  the transcript. The setup names a backend model and a function
  with `question`, `intent` and `opinion`, under any name; the backend calls it inside
  a `response.event`, and the view posts exactly those three as a "Voice ask"
  and answers the call at once (`response.item.create`, then
  `response.create`). A call without a question is sent back to ask again. The
  backend's `hang_up` function ends the call as Hang up does. The call's end
  posts only how it ended.
- **Reply:** the agent's next reply in the thread answers every ask still
  open. Its first paragraph is spoken word for word
  (`session.instructions.append` on no delegation; `commentary.append` would
  paraphrase), and the rest stays in the thread. At the call's own place the host is told the
  person has each reply the call showed (`host.shown`), so none is left unread behind it; one that
  came with nothing asked is not shown, and stays unread with all after it. The voice speaks it as the agent
  writes it: who `agents` says is at work in the thread (`At`) is watched, and the words of the
  conversation they name are heard as they form (`working_view::Heard`),
  or come with its `Now` where the host hears none. Each sentence of the first
  paragraph is spoken once it is finished. One post is spoken at a time, known by
  the message it becomes, until it is over (`Talk::awaits`): its message landed,
  which adds only what was not spoken, or it never will. That is for whoever runs the agent to
  say and never the feed's (`call::fate`, the fates of `agents`' `Now`): the post failed, it was taken back,
  or the reply that said it ended without it.
  Then what was spoken of it is a Problem row, and the next post starts from
  nothing.
- **Transcript:** the call keeps its words as fragments (speech `words`), each
  named by who said it: the caller and the agent, or in a huddle whoever the
  room said was speaking at the fragment's `start_ms`. The timeline's lines
  are made from them by `words::lines`, merged by time with the call's steps.
- **Orb:** a live call shows what its voice is at (`orb.rs`). It speaks while
  its last words reach further into the call than anything heard since, thinks
  while an ask of it is open or its agent works, and listens otherwise. It
  moves at a pace of its own, since a view is told no sound level, and is not
  drawn while the call connects or once it ends.
- **Told:** a person who does not see the screen is told where the call stands
  (Calling, Connected, Reconnecting, Call ended and why), what went wrong, and
  that they muted or unmuted themselves (`heard.rs`). That the voice speaks,
  thinks or listens is read from the orb and never told: what a reader says aloud
  is heard in the call.
- **Cost:** the call's status line reads Live · time billed · its cost, beside
  the cost figures; the figure is the service's billed voice audio, which
  does not count a Responses backend's tokens.
- **Speaker:** a call on a host that lists both a loudspeaker and an earpiece
  (`microphone.devices`, a phone's) shows Plays on Speaker | Earpiece. The
  choice marks where the host says the call plays (the listing's `default`;
  neither while a headset plays it), read again once the call is live and
  after each pick. A pick asks `voice.output` unless the call plays there
  already, and a refusal is a Problem row. A host that lists no earpiece shows
  no choice. What is wrong with the speaker (`VoiceItem::Speaker`) is a Problem
  row, and stands where the call says Live for as long as it holds.
- **Setup:** the program's, which its owner alone writes (speech `WriteSetup`, or `RewordSetup` for some of its words);
  the view reads and sends none. What every setup keeps to is in
  `crates/halo-extension-speech/chain/README.md`, "The setup".
- **Billing:** each `session.usage.updated` records speech `Bill` with the
  service's cumulative seconds, and the call's end records the last. The budget sheet left as it
  opened sends nothing, so one owner never puts an old budget back over another's.
- **Failures:** every post, read, bill or close refused, or left with no answer, is a Problem row
  on the call's timeline, not only a log line. A refusal is told in two forms, made in one place
  (`refused` in `src/lib.rs`): the app's log gets it whole, with its code, and the screen, the call's
  thread and the huddle a call was drawn in get its sentence alone (`design::sentence`). An op in
  doubt is told once its block says how it ended. A post of an earlier call that failed is told on
  the call that took its place. The session, the agent's replies and what voice spent are questions
  that stand, so a refused one says why once and is answered again by itself: a call still
  connecting connects once its session answers, and a close made meanwhile still ends a live one.
- **Reconnecting:** a live call whose network drops shows Reconnecting… and
  goes on; the host's `Connected` brings it back to Live (the host ends it
  once the path has been gone for RFC 7675's 30 s consent window).
- **Ending:** Hang up, the model's `session.closed`, or the speech session's
  row reading `Closed` all end the call. The agent may close the session (it
  is the session's `with`) when the person asked it to end the call, and
  then rings them back with speech `Ring`. A call is the view instance's own: one
  restored from a snapshot mid-call (its code was updated, or the app started
  again) holds no connection for it, so it ends the call as it attaches, billing
  and closing its session. A window closed mid-call runs none of this: the view
  leaves the host speech `Close` before it asks `Open` (`op.farewell`, sent as
  the view goes) and takes it back once it closed the session itself, so only
  the seconds since the last `Bill` go unrecorded. After a crash the app says it
  as it next runs, and the person's next `Open` closes the session it left if
  that comes first.

## In a huddle

- **Where:** the route a call gives a lent room (`voice_agents_trait::Lent`:
  `huddle/<call>/<channel>[/<thread>]`), which the huddle view draws inside the call
  (`embed(..).body().fits()`) when someone in it presses Call an agent: nobody leaves
  the call to call one. Fitted there, this view draws two things alone: the agents to
  pick from, where one press picks and calls, and the call it is in (the agent, where
  it stands, and the timeline). It never stands taller than the frame it is given: the
  agents scroll there, and the timeline gives way to the line above it, down to none,
  which is how a small huddle window shows it. It is one call long: when the call ends, is cut by
  new code or never opens, it tells the huddle why (`host.frame_tell`,
  `voice_agents_trait::VOICE_LEFT`, the reason as its body) before it lets the lent room go, and the huddle takes it off the
  screen and says so. The huddle's Dismiss, or its person leaving, takes it off
  mid-call: the session is then closed by the farewell, as when a window closes. The agent is
  picked from the same list of agents, so it is known for one before its account is read:
  its words are its own from the first. The session's
  room is the huddle's channel, `with` the agent. A members-only channel whose
  owner hasn't seated the agent (`resource`'s `Admits`, asked of the room's program) offers
  no Talk and says why; inside the call it calls no one, and the agents stay there to
  pick another.
- **Audio:** `voice.join` in place of `voice.open`: the host hears the huddle
  room the huddle view lent to speech (`voice.lend`), mixing everyone's
  microphone with the reader's, and plays the voice on the reader's speaker
  and on the lent track for everyone. The lend ending (the reader leaves the
  call) ends the call; nothing ends it on a timer.
- **Who speaks:** each `VoiceItem::Room` names who is in the room and who
  speaks, and `at_ms`, how much input audio the call had sent then; the
  transcript names each input fragment by those cues. The huddle view offers
  Call an agent only on a host that lists `voice.lend` and `host.framing` (a fitted
  frame, from wire level 74; `at_ms` and the lend's `tracks` are older), and draws no
  such button on any other: an app from before them, or a web page. A change
  of speakers is told to the model as silent context
  (`session.thinking.append`, "Speaking now: ada (7)."), and at connect it is
  told it is in a group huddle and speaks only when called by name or plainly
  spoken to. Each Voice ask posted adds who asked (the last speakers heard) and
  who was in the huddle.
- **Shared transcript:** once connected, the call publishes its fragments on
  the seat's `words/{me}` track (lent beside `voice/{me}`) in stream mode, one
  `voice_agents_trait::words::Fragment` an object, and the whole transcript in a new group whenever a listener
  comes, the host cut a group, or the track opens again after its way to the node was
  lost, so everyone seated reads it from the start.
- **Thread:** the call header is a reply in the huddle's thread (the thread
  the huddle is in, or its start post's), and the asks follow it there; with
  no thread named it is a new post in the channel. A huddle held in a direct room, or in an
  encrypted one, asks at the call's own place. Who may be called into a huddle is its room's to
  say either way (chat's `admits`): no agent is a member of an encrypted room, so only one that
  owns it is let in.

## Rings

This view posts no notice. Speech reports each ring to the notifications role and words it
(`crates/halo-extension-speech/chain/src/told.rs`); sidebar's notifier raises it as a
`NoticeKind::Call` notice and takes it down once speech says the ring ended. Its link opens this view in
the ring's room answering that ring.
