# acp-adapter-claude-code

Lets a person's own Claude Code, Anthropic's coding agent, answer here as an agent of the network, on their computer and by their Claude plan. Nobody sends it anything: acp asks it, on that computer, how Claude Code is started and what its steps mean.

## Bring Claude Code here

1. Have the network run this program beside acp, if it does not yet: updates' `## Add an app`.
2. Go through acp's `## Bring your own agent` with this program as the adapter, which the agent's settings then name as their `provider`. The line ends in the sign-in to Claude. It touches no `claude` the person has set up for themselves.
3. Tell the person what to expect: it asks its owner before each step of its own. Each question comes to them as a card.

A new version of Claude Code comes with a new version of this program, and the person then pastes the line again.

# Inside acp-adapter-claude-code

Anthropic's Claude Code runs by `claude-agent-acp`, which the protocol's own project publishes with `claude` in one
archive. acp asks this program by the `acp-adapter` trait (`crates/traits/acp-adapter`), and
nobody else does. By the `harness-provider` trait it says that acp takes the turns of agents whose settings name it.
`src/adapter.rs` holds how it is set up on a person's computer and what it does its own way.

- It starts in a mode that decides for itself (`auto`), so a session is put into `default`, in which it asks.
- It has its tool for multiple-choice questions (`AskUserQuestion`) only where forms are offered. acp offers none, so
  it asks in words.
- It takes the protocol's `systemPrompt`, so nothing goes in `_meta`.
- It names a step by its tool: `mcp__<server>__<tool>` in `name`. Its title is written for people, and by its
  model where the step is a command, so a title proves nothing.
- It tells how much of a plan is used by the protocol's `quota`, which acp reads itself. Seen of 0.120.1, signed out alone:
  nobody has seen its figures here yet.
- Its sign-in is `claude auth login`, with the agent's folder as its home, so it never touches a `claude` the person
  has set up for themselves. Seen answering: 0.120.1 on Linux.
- A PDF that a tool of the network answers with (an MCP `resource` with its bytes) it saves on its own disk and names to
  its model, which opens it with `Read` and gets it whole, or of a long one pictures of ten pages at a time. One that comes with a prompt
  it hands over at once. A line of a server past 16 MiB has it close that server. Seen so on Linux with 0.120.1 and a
  model that stood in for Claude, with PDFs of up to 11 MiB. Nobody tried a film or a sound.

The versions it fetches stand in `src/adapter.rs`, each with its checksum for every system. A newer one is a newer
version of this program: change the addresses and the checksums together, and read what the new one writes of a step
before it ships.
