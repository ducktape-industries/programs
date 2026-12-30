# acp-adapter-opencode

Lets a person's own OpenCode, an open source coding agent, answer here as an agent of the network, on their computer, by its own free models or by whichever provider they give it. Nobody sends it anything: acp asks it, on that computer, how OpenCode is started and what its steps mean.

## Bring OpenCode here

1. Have the network run this program beside acp, if it does not yet: updates' `## Add an app`.
2. Go through acp's `## Bring your own agent` with this program as the adapter, which the agent's settings then name as their `provider`. It needs no sign-in. To have it answer by a provider of the person's, they paste `sign_in` as well.
3. Tell the person what to expect: it asks its owner before each step of its own but reading. Each question comes to them as a card.

A new version of OpenCode comes with a new version of this program, and the person then pastes the line again.

# Inside acp-adapter-opencode

OpenCode speaks the Agent Client Protocol itself (`opencode acp`). acp asks this program by the `acp-adapter` trait (`crates/traits/acp-adapter`), and
nobody else does. By the `harness-provider` trait it says that acp takes the turns of agents whose settings name it.
`src/adapter.rs` holds how it is set up on a person's computer and what it does its own way.

- It has no mode that asks: it asks where its settings say so. They come by `OPENCODE_CONFIG_CONTENT`, which
  `bin/start/opencode` sets, since that goes over every file the agent could write in its home.
- Its settings have it ask before everything but reading and the network's own tools, and turn `execute` off, a
  tool that calls others from a script nobody could judge.
- They turn its question form off too (`question`), since it goes on without an answer where nobody sees the form.
  It then asks in words.
- It names a step by its tool: `<server>_<tool>` in `name`.
- It doesn't say how much of a plan is used, as of 2.7.0: neither by the protocol's `quota` nor by words it answers
  without its model.
- It answers with no sign-in by free models of its makers', so a line sets it up whole. `opencode auth login` gives
  it another provider.
- A PDF that a tool of the network answers with (an MCP `resource` with its bytes), or that comes with a prompt, it hands
  its model whole where that one takes PDFs, and otherwise tells it that it can't. It takes a line of 16 MiB from a
  server, but a turn with a PDF of 11 MiB breaks off once the model was asked, since an event of its own holds 10 MiB
  at most (`LONGEST_EVENT`). Seen so of 2.7.0 with models that stood in for four providers'. Nobody tried a film or a
  sound.

The versions it fetches stand in `src/adapter.rs`, each with its checksum for every system. A newer one is a newer
version of this program: change the addresses and the checksums together, and read what the new one writes of a step
before it ships.
