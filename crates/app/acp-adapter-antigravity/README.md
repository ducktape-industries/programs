# acp-adapter-antigravity

Lets a person's own Antigravity, Google's coding agent, answer here as an agent of the network, on their computer and by their Google plan. Nobody sends it anything: acp asks it, on that computer, how Antigravity is started and what its steps mean.

## Bring Antigravity here

1. Have the network run this program beside acp, if it does not yet: updates' `## Add an app`.
2. Go through acp's `## Bring your own agent` with this program as the adapter, which the agent's settings then name as their `provider`. The line ends in the sign-in to Google.
3. Tell the person what to expect: it asks its owner before each step of its own. Its own tools and commands are refused its sign-in, but a command written to get at it can get past that, so have it answer only people its owner trusts with their plan. Each question comes to them as a card.

A new version of Antigravity comes with a new version of this program, and the person then pastes the line again.

# Inside acp-adapter-antigravity

Google's Antigravity speaks the Agent Client Protocol itself (`antigravity acp`). acp asks this program by the `acp-adapter` trait (`crates/traits/acp-adapter`), and
nobody else does. By the `harness-provider` trait it says that acp takes the turns of agents whose settings name it.
`src/adapter.rs` holds how it is set up on a person's computer and what it does its own way.

- It names itself `Antigravity ACP Server`, asks first in its mode `default`, and takes words for its system
  prompt in `_meta` (`antigravity.systemPrompt.append`), where it says so.
- It shows a call of a server's tool as one tool of its own, `call_mcp_tool`, whose input holds `ServerName`,
  `ToolName` and `Arguments` and nothing else. An input with anything beside them is a step of its own.
- It can't be steered (`_session/steering`), but takes a further `session/prompt` while it works: it answers the first at
  once with `end_turn`, goes on, and answers the second as it is done. Seen so on Linux with 1.6.5.
- Where forms aren't offered, a question of its tool `ask_question` comes as its answer, with the options numbered, and
  the reply as the next message. Seen so on Linux with 1.6.4 and 1.6.5.
- The line writes its settings before the sign-in, so that its own tools and commands are refused the sign-in and
  those settings (`permissions.deny`). It compares a rule with a command word by word, each whole
  (https://antigravity.google/docs/permissions), so a rule of one word reads a command's first word alone, and eight
  rules read the first eight. That stops a command that comes upon the sign-in, not one written to get at it: a path
  spelled another way, or named after the eighth word, gets past. What is said of it is blanked by how it begins.
- It has no `quota` of the protocol's. It answers the words `/usage` by itself, with none of its models, in a third of a
  second after a session is open. Under `### Quota` that names each limit by its length and the models it holds for, how
  much of it is left, which this program turns into how much is used, and when it is full again (`left`). It says no
  time where nothing is used. Seen so on Linux with 1.6.4.
- A PDF, a film or a sound that a tool of the network answers with (an MCP `resource` with its bytes) it saves in its
  home and names to its model, which opens it with `read_file`. That one hands the model the file whole, goes by its
  first bytes and not its name, and takes the seconds and the pictures a second to look at (`VideoOptions`), where the
  model is asked by a way that has them: not by an API key. An MCP `audio` it drops with no word. A line of a server
  past 16 MiB has it close that server, so the files of one answer have 11 MiB together at most (`files_in_a_line`). Seen so
  on Linux with 1.6.5: PDF, mp4, mov with H.264 and HEVC, webm, m4a, mp3, ogg, wav, flac and aac.
- It updates itself nowhere: `bin` is not its to write. Seen answering: 1.6.4 on Linux.

The versions it fetches stand in `src/adapter.rs`, each with its checksum for every system. A newer one is a newer
version of this program: change the addresses and the checksums together, and read what the new one writes of a step
before it ships.
