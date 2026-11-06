# voice

Voice sessions with a full-duplex voice model (OpenAI's gpt-live-1, the Live
API) whose backend is an agent. The app makes a WebRTC offer; `Open` sends it,
with the program's own setup and the data-channel events it allows, in one
egress request to the configured service, and keeps the answer. The audio then
goes between the app and the model and never through blocks. `Ring` calls a
person back. Shapes: `src/lib.rs`; checks: `src/rules.rs`.

## Who may call each op

| Op | Who may call it |
|---|---|
| `Open { session, room, with, offer, answers }` | `Config::owner`, or an account `SetOpeners` names; anyone while the owner names none; with `answers`, only the account that ring rings, while it rings. `with` must be an agent (identity names it a program account of the agent category): a session never talks with a person |
| `Close { session }` | the account that opened the session, or the account it talks with (`with`) |
| `Ring { ring, to, room, reason }` | an agent, as `Open` names one: a person's ring could not be answered |

The app's side of a call is `crates/app/voice-view` (its README): the call screen, the delegation handler that posts each ask to the agent's room and speaks its reply, and the notifier that rings.

A session closed while the service is still answering its `Open` stays
closed: the answer that lands after it is not kept.
| `Decline { ring }` | the account the ring rings, while it rings |
| `SetSetup { setup }` | `Config::owner` alone |
| `Expire { ring }` | voice's own scheduled run, which `Ring` books |
| `Bill { session, seconds }` | the account that opened the session |
| `SetBudget { cents }` | `Config::owner` alone |
| `SetOpeners { accounts }` | `Config::owner` alone: names the accounts beside the owner that may `Open`, replacing the list; `Openers` reads it |

voice checks each of these itself against `Config::owner` from `init`; nothing
else gates them. An open session spends on the service's API key, which is why
opening has a list.

Every query is answered for anyone.

## What a session is sent

`Config::service` names the egress service, registered and served by whoever
holds the model's API key: the key never reaches the program or the app.
`Open` posts `{"session": setup, "transport": {"type": "webrtc", "sdp": offer}}`
to `/v1/live/sessions`. The setup is the owner's JSON object (model,
instructions, voice, delegation); the program replaces its `client` with its
own `data_channel` lists (`CLIENT_EVENTS`, `SERVER_EVENTS`), so an app cannot
widen what its side of a session may send or hear. A 2xx answer's
`session.id` and `transport.sdp` make the session `Open`; anything else makes
it `Refused` with the status and the service's message.

## Spending

The service bills a Live session by its audio seconds. The app reports a session's cumulative seconds as the service last told them (`session.usage.updated`, then `session.closed`) with `Bill`, which replaces what it recorded for that session, so a later report never counts twice. The program keeps the total over every session. `SetBudget` records what the owner put on the service's account, in cents. `Spending` answers the owner, the budget and the billed seconds, which a view turns into money at the service's rate. It counts only sessions opened through voice: the service's account may spend elsewhere too.

## Rings

A ring rings `RING_BLOCKS` (45 blocks, Huddle's 45-second ring at the
network's one-second block) from its block, until the person answers it by
opening a session that names it or declines it. `Ring` books the program's own
`Expire` at that height, which marks a ring still unanswered as run out, so
every end of a ring is a write a follower sees. `Ringing { account, page }`
answers the rings still ringing for an account, oldest first, a page at a time
(`next` resumes), from an index that holds only ringing rings.
