# acp-adapter-cursor

Lets a person's own Cursor answer here as an agent of the network, on their computer and by their Cursor plan. Nobody sends it anything: acp asks it, on that computer, how Cursor is started and what its steps mean.

## Bring Cursor here

1. Have the network run this program beside acp, if it does not yet: updates' `## Add an app`.
2. Go through acp's `## Bring your own agent` with this program as the adapter, which the agent's settings then name as their `provider`. The line ends in the sign-in to Cursor. Its maker's terms can be read two ways about an agent that answers here, so show the person what `terms` says before they sign in.
3. Tell the person what to expect: it asks its owner before each step of its own, but keeps what it may do unasked in its own folder, where it can change it. Each question comes to them as a card.

A new version of Cursor comes with a new version of this program, and the person then pastes the line again.

# Inside acp-adapter-cursor

Cursor's command line speaks the Agent Client Protocol itself (`cursor-agent acp`). acp asks this program by the `acp-adapter` trait (`crates/traits/acp-adapter`), and
nobody else does. By the `harness-provider` trait it says that acp takes the turns of agents whose settings name it.
`src/adapter.rs` holds how it is set up on a person's computer and what it does its own way.

- It doesn't name itself. It is known by the one way to sign in that it offers, `cursor_login`.
- A call of a server's tool has `providerIdentifier`, `toolName` and `args` as its whole input. Its question about
  that call shows no input, and is known by the step it is about.
- It asks a multiple-choice question by a method of its own (`cursor/ask_question`), and where that is unknown as a
  question about a step with a yes for each choice. acp says no to such a one, so it asks in words.
- What it may do unasked stands in `.cursor/cli-config.json` in its home, where it can change it.
- It doesn't say how much of a plan is used, as of 2026.12.23: neither by the protocol's `quota` nor by words it answers
  without its model.
- Nobody has seen it answer on a network yet: how it shows a step is read from its code.
- `about` names no file that it reads. It says itself that it takes none with a prompt (`embeddedContext`), and what its
  code keeps of an MCP server's answer are words and images.

The versions it fetches stand in `src/adapter.rs`, each with its checksum for every system. A newer one is a newer
version of this program: change the addresses and the checksums together, and read what the new one writes of a step
before it ships.
