# speech

A person presses Talk and speaks; a voice model on the other end answers in the agent's name. Small talk it answers
itself. Whatever needs the agent, it puts to the agent in writing, and speaks the reply. So an agent on a call reads
and writes as ever, only shorter and at once, and never hears a sound.

The voice model belongs to a service outside that bills by the second. One of the network's computers connects each
call with a key only it can open, and the sound goes between the person's app and that service, never through the
network.

## Call somebody back

Mina said "go look into the outage and call me when you know".

1. Know the answer before you ring. A ring takes over a phone, and the first thing she will ask is what you found.
2. Ring, with what it is about, since that is what the ringing phone shows:

   ```json
   {"ring": {"ring": "outage-0412", "to": 12, "room": "dm-7-12", "reason": "The outage: I know what it was"}}
   ```

   `room` is your direct room with her, the lower number first.
3. When she answers, a message in the call's own conversation gives you the turn and says how to speak. What she asks
   comes there as messages, and the first paragraph of your reply is spoken aloud. Make it a sentence or two that can be
   heard: no list, no link, no number longer than it must be. What has to be seen, post in your direct room and say
   that it is there.
4. She did not answer: don't ring again. Write it to her instead, with the link that calls you.

Nobody asked to be called? Then write. A call is for when somebody wants one, or when a talk would settle in a minute
what messages have not.

What is said through you in a call stands in that conversation as text, and anyone on this network can read it. Say so
to somebody who is about to tell you something private.

## Set how agents speak here

"Have it speak Korean", "it should say hello first", "it talks too long": all three are words in the setup, the same
for every agent here. Read `"setup"`, find the sentence that decides it, and change that sentence alone:

```json
{"reword_setup": {"find": "Speak the person's language.", "with": "Speak Korean unless the person speaks another language."}}
```

One of speech's owners signs it, through approvals (`Manages` says whether somebody is one). The next call speaks by
it. {agent} in the texts stands for whichever agent is called, so leave it there.

## Let this network talk

`"serving"` with a first page answers nobody until this was done once. It takes an account at the voice service, which
costs money by the second of talk, so begin by asking who would pay.

1. **A computer.** speech runs on one of the network's computers that stays on and may reach the internet: halo's `Does`
   for its key says whether it does, and halo's guide who switches it on.
2. **The key.** Whoever has the service's key seals it on their own computer, where it is typed unseen, and only
   speech on that one computer can open what comes out:

   ```
   ducktape seal ducktape-industries/speech <the computer's key>
   ```

   Never ask for the key itself, and stop anyone about to paste it: every message here can be read.
3. **Serve**, signed by one of speech's owners, with what the command printed. The address is the service's own; for
   OpenAI's live models:

   ```json
   {"serve": {"node": "<the computer's key>", "endpoint": {"url": "https://api.openai.com/v1/live/sessions", "sealed": "<what it printed>"}}}
   ```

4. **Who may call.** Anyone may while no list is set, and every call costs, so agree on it now: `SetOpeners` for the
   list, `SetOpener` for one more. `SetBudget` writes down what was paid in, so that `Spent` can be read beside it;
   nothing stops when it runs out.
5. **See it.** One of them opens the link below with an agent they have a direct room with, presses Talk and asks
   something only the agent can know. A call that ends at once says why, and `Session` has it too.

## Links

- `duck://example-0a1b2c3d/@ducktape-industries/speech/dm-7-12` opens the call screen on the direct room of accounts 7
  and 12, one press away from talking. Send it to somebody who would rather talk: "call me here".
- `duck://example-0a1b2c3d/@ducktape-industries/speech/dm-7-12/outage-0412` answers that ring, as its notice does.
- `duck://example-0a1b2c3d/@ducktape-industries/speech` lists the agents a person can call, and shows what calls cost.

# Inside speech

What only somebody who changes this program, or writes another view of it, needs. A session is one with a full-duplex
voice model (OpenAI's Live API) whose backend is an agent. The app's host makes a WebRTC offer and seals it to a node
`Serving` names; `Open` hands it, with the program's own setup and the data-channel events it allows, to that node through
halo-queue, and keeps the session's answer sealed to the app. Shapes are in `crates/halo-extension-speech/contract`, checks
in `src/rules.rs`, the code a computer runs in `crates/halo-extension-speech/halo`, and the app's side of a call, which posts
each ask to the agent and speaks its reply, in `crates/app/speech-view` (its README).

## A session

A session ends once: refused with its reason, or closed. A `Close` after that
changes nothing. An account has one session open at a time (`open/<account>`),
and its next `Open` closes the one before, so a session whose app died ends
there at the latest.

An ask has no deadline: a session is `Connecting` until its node answers, someone
who may closes it, or its node leaves speech's placements. Closing it while it
connects takes the ask back, so an answer that lands after is refused.

Its owners are the one account `Config::owner` named from `init`, else the network's owners (ownership's `Owners`), whom
the vote names there; a network founds speech with no params. Every query is answered for anyone.

`offer` in `Open` is an age file sealed to `node` (a plain offer is refused), and `to` the 32-byte X25519 key the answer is
sealed to.

Speech fills the seat `voice-agents` (`crates/traits/voice-agents`). The screen of a call finds it there, offers to bring an
agent in only while some program fills the role, and frames that program's own screen in the call. A network that puts
another program at the role changes nothing in the call's.

## A session's own place

What the agent is asked in a call, and what it answers, is said in a conversation. A call made from a
direct room, or from a huddle in one, is written at its session's own: the resource of program
`ducktape-industries/speech`, kind `session`, whose id is the session's. So is one from a huddle in any
other room that is encrypted (conversations' `Group` answers one for it), since conversations takes
nothing there in the clear. The session's place is not encrypted, so a client tells the person that
whoever reads the network can read it. A call from a huddle in any other room is written in that room.

A client writes the call with conversations' `PostText`, in this order and in words of its own:

1. Once the call is connected, a header. It tags the agent (`<@N>`), which hands it the turn, and says
   how to answer: in the header's thread, with what is to be spoken as the first paragraph. It names
   the session, for `Close`, and for `Ring` whom to call back and in which room, since the agent reads
   none of them there otherwise.
2. Each ask the voice model hands over, as a reply in the header's thread that tags the agent.
3. The agent's next reply in that thread answers every ask still open, and its first paragraph is spoken.
4. As the call ends, a reply there that tags the agent and says so.

The two the session is between read the place and post there, after the session ended too, so a late
answer lands (`Discussable`, `MayPost`). The agent hears all of it by default (`Hearing`), so what the
person writes there later needs no tag. `Label` names it by who talks with whom, at the session's link
(`[room, session]`), which opens the call screen on that room. speech answers whoever keeps the
conversations all of it by the `resource` trait (`crates/traits/resource`), and registers nothing.

## What a session is sent

`Open` calls speech's own `Relay`, which hands the node an `Asked`: the
session's id, its setup, the sealed offer, `to`, and the node's `Endpoint`. The
setup is a JSON object (model, instructions, voice, delegation), its owners' or the
first one (The setup, below); the program replaces its `client` with its own `data_channel` lists
(`CLIENT_EVENTS`, `SERVER_EVENTS`, and `RESPONSE_EVENTS` as `response.event`
selectors, each `{type: "response.event", response_event: <nested type>}` as
OpenAI requires), so an app cannot widen what its side of a session may send or
hear. Under Responses delegation the backend's events arrive as `response.event`
(only `response.output_item.done`) and the view answers its client function with
`response.item.create` and `response.create`. The placed code opens the offer and the key with the
node's key (`SecretAsk::Open`), posts `{"session": setup, "transport":
{"type": "webrtc", "sdp": offer}}` to the endpoint's url, seals the answer sdp
to `to` (`SecretAsk::Seal`) and answers `Created { live, sealed }`, which makes
the session `Answered`. A refusal, a failure or its node leaving makes it `Refused` with
why. The key and the plain sdp never reach the chain. `Config::service` is the
service's name; nothing is sent to it since the node holds the endpoint.
A session row from before the cut may read `Open` with a plain answer.

## The setup

Until its owners set one, or a network
brings its own in `Config::setup`, it is `FIRST_SETUP` (`src/first_setup.json`), which names no agent,
no voice and no language: a name, a voice id or a manner of speaking belongs to a network, never to this
crate or to a view.

A setup may write `{agent}` (`AGENT`) in any text. `Open` puts the name of the agent the session
talks with there, as identity's `Profile` answers it, so one setup serves every agent. A function it declares
other than `hang_up` (`HANG_UP`) hands the agent an ask in the fields `question`, `intent` and `opinion`, whatever its name.

## Spending

The service bills a Live session by its audio seconds. The app reports a session's cumulative seconds as the service last told them (`session.usage.updated`, then `session.closed`) with `Bill`, which replaces what it recorded for that session, so a later report never counts twice. The program keeps the total over every session. A view turns the seconds into money at the service's rate. `Spending` names one owner account, so it answers only where `Config` named one.

## Rings

A ring rings 45 seconds (`RING_MS`, Huddle's ring, the same on a network of
any block speed), until the person answers it by
opening a session that names it or declines it.  `Ring` books the program's own
`Expire` for that moment, which marks a ring still unanswered as run out, so
every end of a ring is a write a follower sees. The call that rang ends there too, with how it was
answered: a session, declined, or no answer. `Ringing { account, page }`
answers the rings still ringing for an account, oldest first, a page at a time
(`next` resumes), from an index that holds only ringing rings. `LinkPreviews { paths, page }`
answers the link_previews contract (`store::labels`): a ring's link (`[room, ring]`) reads as its
reason, a session's (`[room, session]`) as who talks with whom, and one in another room or none as null.

Speech reports each ring to the program seated at the `notifications` role, in the interface
`crates/app/attribution/contract` holds: the object of kind `ring` whose id is the ring's
(so an id with a `/` is refused, as every object's is), the
account rung, for the reason `ring`, at strength ring, by the agent that rang. As the ring is
answered, declined or runs out, speech reports the same object with no one, which withdraws the
notice. A reader rings for it while it stands. On a network that
seats no program at the role, speech reports nothing. `Notifier::words` words a ring for the role: `<caller> is calling`, the
reason it was rung with, and the ring's link, which answers it.

`Label { kind, id }` answers for a ring that rings its reason and its link path, and null for one
that ended. Nobody posts at a ring.
