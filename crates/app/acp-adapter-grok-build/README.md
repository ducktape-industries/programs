# acp-adapter-grok-build

Grok Build can answer here from your own computer. You sign in to xAI there, not through a different app's login. The computer must be on for the agent to answer.

## Bring Grok Build here

1. Have the network run this program beside acp. Follow acp's `## Bring your own agent` with this adapter. Check that your plan allows this use before signing in. xAI describes [connecting your own app](https://github.com/xai-org/grok-build/blob/main/crates/codegen/xai-grok-pager/docs/user-guide/15-agent-mode.md) but that guide does not say which subscriptions cover an agent here.
2. Choose a folder of its own, outside your projects. The line ends in Grok's device sign-in. Use the address and code it shows you yourself, never in a message. Grok keeps the sign-in in the agent's home on that computer. The agent can read and change files there.
3. Approve the command as acp shows it. It starts a separate Grok process in ask mode. Grok decides which steps to ask about. Its questions come to you as cards, including calls this adapter cannot identify.

# Inside acp-adapter-grok-build

This program answers the `acp-adapter` trait and names acp as the program that takes the agent's turns. It has no sign-in, command or state of its own.

- `src/install.rs` pins each download by version and checksum. The file from xAI is one gzip stream, not a tar archive for `Line`. It is checked and unpacked in a fresh folder before replacing the executable. For a new build, check its protocol, change the version and checksums together, and have the person run the line again.
- `src/adapter.rs` recognizes the `grokShell` marker in the reply to `initialize`. The network's instructions go in the new session's `rules` beside Grok's own prompt. On both creation and resume, `yoloMode: false` and `autoMode: false` select ask mode over the defaults in the writable home. Grok's session mode selector is for work, not permission.
- Grok offers `use_tool` to its model, not the names of the tools behind it. Only Grok's registry stamp for that dispatcher and an inline input with this server's tool name and an object of arguments count as a network call. The question adds the `UseTool` variant. Grok asks separately about reading a file. Its later preview has the same typed input as an inline call but adds a source path to the title, so we refuse any typed input whose title isn't exactly the tool name. A title alone never identifies a call.
- The greeting was seen on Linux without signing in. The steps in `src/tests.rs` follow [Grok's source](https://github.com/xai-org/grok-build/tree/2bdd1d6a6369de0e8c68132ea4539e9abd9e14a8/crates/codegen), not a turn answered by a signed-in account. No plan balance, extra file types or support for another prompt during a turn is claimed.
