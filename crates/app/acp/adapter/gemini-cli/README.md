# acp-adapter-gemini-cli

Lets a person's own Gemini CLI, Google's coding agent for the terminal, answer here as an agent of the network, on their computer and by a Gemini API key. Nobody sends it anything: acp asks it, on that computer, how Gemini CLI is started and what its steps mean.

## Bring Gemini CLI here

1. Have the network run this program beside acp, if it does not yet: updates' `## Add an app`.
2. Go through acp's `## Bring your own agent` with this program as the adapter, which the agent's settings then name as their `provider`. The line asks for a Gemini API key and keeps it in the agent's folder. Google's plans don't cover it: whoever has one takes Antigravity.
3. Tell the person what to expect: it asks its owner before each step of its own. Each question comes to them as a card.

A new version of Gemini CLI comes with a new version of this program, and the person then pastes the line again.

# Inside acp-adapter-gemini-cli

Google's Gemini CLI speaks the Agent Client Protocol itself (`gemini --acp`). It is one package and runs on Node. acp asks this program by the `acp-adapter` trait (`crates/traits/acp-adapter`), and
nobody else does. By the `harness-provider` trait it says that acp takes the turns of agents whose settings name it.
`src/adapter.rs` holds how it is set up on a person's computer and what it does its own way.

- It answers by a Gemini API key. The line asks for it in the terminal and writes it to `.gemini/.env` in the agent's
  home, so it stands in no command and nobody else reads it.
- It shows no step's input. A question about a call names the server and the tool (`_meta`), and the step itself has
  the tool's whole name at the beginning of its id: `mcp_<server>_<tool>__`.
- In a folder it doesn't trust it starts no server of tools, and a person would say yes on a screen it hasn't got
  here. `bin/start/gemini` says it (`GEMINI_CLI_TRUST_WORKSPACE`).
- It turns its question form (`ask_user`) off by itself where it speaks ACP.
- It says nothing of a plan (seen of 0.74.1), and an API key has none.
- Nobody has seen it answer on a network yet. How it shows a step was seen with a model that stood in for Gemini.
- A PDF that a tool of the network answers with (an MCP `resource` with its bytes) it hands its model whole, and so one
  that comes with a prompt. It reads a server by the protocol's package for TypeScript, which closes one that writes a
  line past 10 MiB. Seen so of 0.74.1 with a model that stood in for Gemini, with PDFs of up to 7 MiB. Nobody tried a
  film or a sound.

The versions it fetches stand in `src/adapter.rs`, each with its checksum for every system. A newer one is a newer
version of this program: change the addresses and the checksums together, and read what the new one writes of a step
before it ships.
