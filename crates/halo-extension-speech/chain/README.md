# speech

The speech extension's chain side (program `ducktape-industries/speech`, which
was `voice`): voice sessions with a full-duplex voice model (OpenAI's
gpt-live-1, the Live API) whose backend is an agent. The app's host makes a
WebRTC offer and seals it to a node `Serving` names; `Open` hands it, with the
program's own setup and the data-channel events it allows, to that node through
halo-queue, and keeps the session's answer sealed to the app. The audio then
goes between the app and the model and never through blocks. `Ring` calls a
person back. Shapes: `../contract`; checks: `src/rules.rs`; the placed code:
`../halo`.

## Who may call each op

| Op | Who may call it |
|---|---|
| `Open { session, room, with, node, offer, to, answers }` | speech's owners, or an account `SetOpeners` names; any account while they name none; with `answers`, only the account that ring rings, while it rings. `with` must be an agent (identity names it a program account of the agent category): a session never talks with a person. `offer` is an age file (a plain offer is refused), `node` one `Serving` names, `to` a 32-byte X25519 key |
| `Close { session }` | the account that opened the session, or the account it talks with (`with`) |
| `Ring { ring, to, room, reason }` | an agent, as `Open` names one: a person's ring could not be answered; refused while no node serves, or where `to` may not `Open` |
| `Decline { ring }` | the account the ring rings; declined or run out already, it changes nothing, and answered already, from another device, it is refused |
| `SetSetup { setup }` | speech's owners, over whatever stands there: `WriteSetup` is the one to use |
| `WriteSetup { setup, over }` | speech's owners; refused `stale` where the setup is no longer the one it was written over |
| `RewordSetup { find, with }` | speech's owners; refused where the setup's texts do not say `find` just once |
| `Expire { ring }` | speech's own scheduled run, which `Ring` books |
| `Bill { session, seconds }` | the account that opened the session |
| `SetBudget { cents }` | speech's owners |
| `SetOpeners { accounts }` | speech's owners: names the accounts beside them that may `Open`, replacing the list; `Openers` reads it |
| `SetOpener { account, may }` | speech's owners: puts one account on that list or takes it off, so two owners who each add one both do |
| `Serve { node, endpoint }` | speech's owners: names a node that opens sessions, with the url they are created at and the service's key sealed to that node for speech; `null` names it no more |
| `Relay { node, asked }` | speech's own call from `Open` alone |
| `Answer { id, answer }` | the node the ask was handed to, a block after it was |
| `Lapse { id }` | speech's own scheduled run, for an ask made while asks still had a wait |
| `Lost { node, limit }` | any account, or a node an account claimed; halo has it run when a node stops running speech: that node's open asks end `queue_node_lost`, and once the computer is off halo's list it is no longer named to open sessions |
| `Hear` | any account, or a node an account claimed: names `Lost` to halo, as speech's placed code does when it loads |

The app's side of a call is `crates/app/speech-view` (its README): the call screen, and the delegation handler that posts each ask to the agent and speaks its reply.

A session ends once: refused with its reason, or closed. A `Close` after that
changes nothing. An account has one session open at a time (`open/<account>`),
and its next `Open` closes the one before, so a session whose app died ends
there at the latest.

An ask has no deadline: a session is `Connecting` until its node answers, someone
who may closes it, or its node leaves speech's placements. Closing it while it
connects takes the ask back, so an answer that lands after is refused.

speech checks each of these itself; nothing else gates them. Its owners are the one
account `Config::owner` named from `init`, else the network's owners (ownership's `Owners`), whom
the vote names there; a network founds speech with no params, and `Manages` answers whether an
account is one of them. An open session spends on the service's API key, which is why
opening has a list.

Every query is answered for anyone.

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
(`[room, session]`), which opens the call screen on that room. speech registers these hooks with
conversations in its init, and again as its code is upgraded.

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

`Query::Setup` is the one setup, and its owners write it with `WriteSetup`, which names the setup it
was written over, so an owner who read an older one is told and puts both in. `RewordSetup` puts other
words in the place of ones its texts say just once and leaves the rest, which is how a network says what
language its agents speak or how they greet, with no JSON to write. Until they set one, or a network
brings its own in `Config::setup`, it is `FIRST_SETUP` (`src/first_setup.json`), which names no agent,
no voice and no language: a name, a voice id or a manner of speaking belongs to a network, never to this
crate or to a view.

A setup may write `{agent}` (`AGENT`) in any text. `Open` puts the name of the agent the session
talks with there, as identity's `Profile` answers it, so one setup serves every agent. Of the
functions a setup declares, `hang_up` (`HANG_UP`) ends the call; any other hands the agent an ask
in the fields `question`, `intent` and `opinion`, whatever its name.

## Spending

The service bills a Live session by its audio seconds. The app reports a session's cumulative seconds as the service last told them (`session.usage.updated`, then `session.closed`) with `Bill`, which replaces what it recorded for that session, so a later report never counts twice. The program keeps the total over every session. `SetBudget` records what its owners put on the service's account, in cents. `Spent` answers the budget and the billed seconds, which a view turns into money at the service's rate, and `Manages { account }` whether an account may set them. `Spending`, which names one owner account, answers only where `Config` named one. It counts only sessions opened through speech: the service's account may spend elsewhere too.

## Rings

A ring rings 45 seconds (`RING_MS`, Huddle's ring, the same on a network of
any block speed), until the person answers it by
opening a session that names it or declines it. One nobody could answer never rings: `Ring` is refused
while `Serving` names no node, and for a person who may not `Open`. `Ring` books the program's own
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
seats no program at the role, speech reports nothing. `Words { change }` words a ring for the role: `<caller> is calling`, the
reason it was rung with, and the ring's link, which answers it.

Conversations' `Label` asks speech `Label { kind, id }`: a
ring that rings answers its reason and its link path, and one that ended answers null.
`Discussable` answers null for a ring: nobody posts at one.
