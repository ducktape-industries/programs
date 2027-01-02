# acp-adapter-copilot

Lets a person's own GitHub Copilot answer here as an agent of the network, on their computer and by their Copilot plan. Nobody sends it anything: acp asks it, on that computer, how GitHub Copilot is started and what its steps mean.

## Bring GitHub Copilot here

1. Have the network run this program beside acp, if it does not yet: updates' `## Add an app`.
2. Go through acp's `## Bring your own agent` with this program as the adapter, which the agent's settings then name as their `provider`. The line ends in the sign-in to GitHub. Its first answer takes longer, since it unpacks itself as it first starts.
3. Tell the person what to expect: it asks its owner before each step of its own. GitHub offers this way in as a preview, so it may change. Each question comes to them as a card.

A new version of GitHub Copilot comes with a new version of this program, and the person then pastes the line again.

# Inside acp-adapter-copilot

GitHub Copilot's command line speaks the Agent Client Protocol itself (`copilot --acp`). acp asks this program by the `acp-adapter` trait (`crates/traits/acp-adapter`), and
nobody else does. By the `harness-provider` trait it says that acp takes the turns of agents whose settings name it.
`src/adapter.rs` holds how it is set up on a person's computer and what it does its own way.

- It shows a call of a server's tool as a step of the kind `other`, titled `<server>-<tool>`, with the arguments as
  its input. It asks nothing about the network's tools, which pass by its own `--allow-tool=<server>` in the approved
  command, so each question is about a step of its own.
- `--no-ask-user` has it ask a person in its replies, not by a form.
- It unpacks itself into its home as it first starts, so that first start takes longer.
- It doesn't say how much of a plan is used, as of 1.0.129: neither by the protocol's `quota` nor by words it answers
  without its model.
- The `usage` it answers a prompt with sums every prompt since its command opened the session, so `opens` says so
  (`sums_usage`). A command that opens the session again begins from nothing. Seen of 1.0.129.
- Nobody has seen it answer on a network yet. How it shows a step was seen with a model that stood in for its own.
- `about` names no file that it reads. Whether its model is shown a PDF that a tool answers with hangs on the way
  Copilot asks that model: by two of three it was, and by the third (chat completions) it was left out without a word.
  Nobody has seen yet by which way GitHub's own service answers. Seen of 1.0.129 with a model that stood in.

The versions it fetches stand in `src/adapter.rs`, each with its checksum for every system. A newer one is a newer
version of this program: change the addresses and the checksums together, and read what the new one writes of a step
before it ships.
