# acp-adapter-codex

Lets a person's own Codex, OpenAI's coding agent, answer here as an agent of the network, on their computer and by their ChatGPT plan. Nobody sends it anything: acp asks it, on that computer, how Codex is started and what its steps mean.

## Bring Codex here

1. Have the network run this program beside acp, if it does not yet: updates' `## Add an app`.
2. Go through acp's `## Bring your own agent` with this program as the adapter, which the agent's settings then name as their `provider`. The line ends in the sign-in to ChatGPT, by a code the person types on OpenAI's page.
3. Tell the person what to expect: it asks its owner before each command and each change of a file. Each question comes to them as a card.

A new version of Codex comes with a new version of this program, and the person then pastes the line again.

# Inside acp-adapter-codex

OpenAI's Codex runs by `codex-acp`, which the protocol's own project publishes. That runs on Node and starts Codex's
own program, so three archives make one agent. acp asks this program by the `acp-adapter` trait (`crates/traits/acp-adapter`), and
nobody else does. By the `harness-provider` trait it says that acp takes the turns of agents whose settings name it.
`src/adapter.rs` holds how it is set up on a person's computer and what it does its own way.

- It asks before each command and each change only in `external-sandbox`, a mode it offers where it is told that it
  runs confined (`CODEX_ACP_EXTERNAL_SANDBOX`). Its other modes set up a sandbox of their own, which can't stand
  inside the one a computer of the network runs it in.
- Its question form (`request_user_input`) belongs to its plan mode, in which nobody puts it here. In any other mode
  Codex refuses it by itself, and asks in words.
- An approved command has no variables, so `bin/start/codex-acp` sets them.
- A call of a server's tool has `server`, `tool` and `arguments` as its whole input.
- It tells how much of a plan is used by the protocol's `quota`, which acp reads itself. Seen of 2.18.0, signed out alone:
  nobody has seen its figures here yet.
- Nobody has seen it answer on a network yet. How it shows a step was seen with a model that stood in for OpenAI's.
- It reads no PDF, film or sound, so `about` names none. A file that a tool of the network answers with (an MCP
  `resource` with its bytes) it writes out to its model as JSON, cut after some ten thousand tokens of base64, and one
  that comes with a prompt goes in as letters, which breaks the turn off past 1,048,576 of them. Seen of 2.18.0 with
  Codex 0.180.0 and a model that stood in for OpenAI's.

The versions it fetches stand in `src/adapter.rs`, each with its checksum for every system. A newer one is a newer
version of this program: change the addresses and the checksums together, and read what the new one writes of a step
before it ships.
