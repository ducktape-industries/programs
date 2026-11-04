# Key delivery

One way a secret reaches a person, a node or an agent's computer: age ephemeral request/accept.
The receiver asks with a one-time X25519 recipient whose secret only it keeps, the sender seals
the value to that recipient as an age v1 file, and the receiver accepts the file once, which drops
the key. No secret is sealed to a long-lived key, and there is one format.

## The primitive

Core's `delivery` crate (`crates/networking/delivery`). It has no transport and draws no
randomness, so a node, the app, a wasm view and local-harness all link it.

- `Pending::from_seed(seed)`: the receiver's one-time key from 32 random bytes. `recipient()` is
  the public half to send with the request; `seed()` is what the receiver keeps until the answer.
- `seal(recipient, &Seeds { ephemeral, file_key, nonce }, value)`: the sender's age v1 file
  (age-encryption.org/v1, one X25519 stanza, the header HMAC and the 64 KiB ChaCha20-Poly1305
  payload), from the sender's own random bytes.
- `Pending::accept(file)`: the value. It takes the pending key by value, so it opens once.
- `Refused`: `LowOrderKey` (the recipient is not a key), `Unopenable` (not sealed to this key, or
  changed on the way), `TooLong`, `NoRecipient`.

The files are plain age: the `age` tool opens one with the receiver's X25519 identity, and
`delivery` opens what `age` seals.

## Carriers

Each carrier moves the recipient one way and the age file back. None opens anything.

### chat: between people, or an agent and a person

- `RequestKey { channel_id, message_id, label, recipient }` posts a key-request notice. `label`
  names the secret, never its value. The notice's seq names the request.
- `AnswerKey { channel_id, request, message_id, sealed }`: anyone who may post in the room answers
  an open request once, with `sealed` the age file to its recipient. It posts in the request's
  thread and closes it.
- `WithdrawKeyRequest { channel_id, request, message_id }`: the asker closes it unanswered.
- `Keys { channel_id, seqs }` reads each request's `KeyRow`: its recipient and its state (open,
  answered with the age file, or withdrawn).
- Not in a sealed room. A direct room's text is public on chain; the value never is, since only the
  age file is posted.

In the app, on desktop and phone, the composer's lock asks for a secret by name. The other side's
card has a secure field and Send, which seals the paste to the request's recipient. The asker's
card opens the answer with the key its device kept, behind a secure field with Copy, and then drops
the key.

### Node HTTP: the app to its own node

The app's Models screen hands a provider token to its own node over `/v1/model/accounts`. It asks
`Recipient` and gets a one-time recipient, which the node keeps until an answer names it. Then it
sends `AddKey` or `FinishLogin` carrying `Sealed { to, file }`. The node accepts the file with the
key `to` names, which drops it. A restarted node has forgotten its pending keys, so the app asks
again.

### local-harness: an agent's computer

The value lands on the computer and never passes through the model.

1. The agent calls `keys_request` (`POST /v1/keys/request`). The computer keeps a one-time key in
   memory and answers `{recipient}` in hex.
2. The agent posts `RequestKey` with that recipient in the room it asks in, and a person answers it
   there.
3. The agent reads the answer's `sealed` from chat's `Keys` and calls `keys_accept`
   (`POST /v1/keys/accept`, `{recipient, sealed, path}`). The computer opens it and drops the
   key. It writes the value at `path` through its confined tool child, mode `600`, and answers
   `{path, size}`.

An answer that does not open still spends the key, so the agent asks again. A value that does not
land (`path` is a folder, say) keeps the key, so the agent calls `keys_accept` again with another
path.

## The guide's sealed gateway

This is a sealed channel to a service, not a one-time secret drop, but it uses the same format. A
guide turn is an age file to the gateway's registered key (harness `SetGateway`; the key is the
gateway's identity), prefixed by its stanza's 32-byte one-time public share, which harness matches
the answer by. The turn names a one-time reply recipient, and the gateway seals its answer to it.
See services `harness-model-adapter` (Sealed turns).

## What node-seal keeps

Only the setup code a node shows at its first start. Sealing secrets to a node's long-lived key
is gone, and so is that key.
