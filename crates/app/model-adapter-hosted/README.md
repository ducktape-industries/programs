# model-adapter-hosted

Puts the models of one AI company within reach of a network's agents: the one this program's own name ends in, such as `model-adapter-openrouter`. Nobody sends it anything. model asks it, on the computer that holds an account of that company, how a call is written and what came back, and makes the call itself, so the program never sees a key. The same code runs for each of these companies, once under each name, and a network runs only those it wants:

| Its name ends in | Models of | An account is |
| --- | --- | --- |
| `amazon-bedrock` | Amazon Bedrock | a Bedrock API key and its AWS Region |
| `ant-ling` | Ant Ling | a key |
| `azure` | Azure OpenAI | a key and the name of the resource |
| `baseten` | Baseten | a key |
| `cerebras` | Cerebras | a key |
| `cloudflare` | Cloudflare Workers AI | an API token and the account's ID |
| `deepseek` | DeepSeek | a key |
| `fireworks` | Fireworks AI | a key |
| `groq` | Groq | a key |
| `huggingface` | Hugging Face | a token |
| `kimi-code` | Kimi Code, the plan | a key of the plan |
| `meta` | Meta's Muse | a key |
| `minimax` | MiniMax, here and in China | a key, of the token plan too |
| `mistral` | Mistral | a key |
| `moonshot` | Kimi, here and in China | a key |
| `nvidia` | NVIDIA | a key |
| `opencode` | OpenCode Zen | a key |
| `opencode-go` | OpenCode Go, the plan | a key |
| `openrouter` | OpenRouter | a sign-in on its page, or a key |
| `qwen` | Qwen's token plan, here and in China | a key of the plan |
| `together` | Together AI | a key |
| `vercel` | Vercel AI Gateway | a key |
| `vertex-ai` | Google's Vertex AI | a key |
| `xai` | xAI's Grok | a key |
| `xiaomi` | Xiaomi MiMo, and its token plan by region | a key |
| `zai` | Z.ai's GLM and its coding plan, here and in China | a key |

For now model takes a key or a plan's sign-in alone. So `amazon-bedrock`, `azure`, `cloudflare` and `kimi-code` take no account and Software doesn't offer them, and `openrouter` takes its key alone. What is said here of the other ways in holds once model takes them.

## Use one of these companies

1. Have the network run the company's program beside model, if it does not yet: updates' `## Add an app`.
2. The person whose account it is adds it in Agents under AI accounts: `duck://<network>/@ducktape-industries/harness/accounts/<the word above>`. They paste the key there, or sign in, and fill in what the company tells its customers apart by. Never ask for a key in a message.
3. An agent whose settings name the program as the provider (`ducktape-industries/model-adapter-openrouter`) and one of its models answers from then on. The model picker in Agents lists the models by the names the company gives them.

Three of them tell a person something first. Kimi Code is a plan for one person's own work, and the screen says so before a key is given. Azure asks for a model by the name of its deployment, which has to be the model's. And Hugging Face and NVIDIA show their list to anybody, so a wrong key is found out at an agent's first turn and not as it is added.

An agent's `thinking` reaches a model where its company has a word that every model there takes: at Azure, Amazon, DeepSeek, Meta, OpenCode, OpenRouter, Qwen, Together AI, Vercel, Vertex AI, xAI, Xiaomi, Ant Ling and Z.ai, and for `gpt-oss` everywhere. Elsewhere each model thinks as much as it does by itself, since the company refuses a call that says it to a model without the word. No agent has web search from these companies.

# Inside model-adapter-hosted

`src/services.rs` holds a row for each company, and what is common to them all is `src/service.rs`. The program finds
its row by the name it is asked as (`Adapter::under`), which is the program's own, whoever publishes it. So the code
is one, is built once, and no company's row can be reached under another's name.

- Most of these companies answer in OpenAI's chat completions (`crates/lib/chat-completions`). A model that is better
  asked in its maker's words is asked in those: Anthropic's (`crates/lib/anthropic-messages`), OpenAI's Responses
  (`crates/lib/openai-responses`) or Google's (`crates/lib/gemini-generate`). `words` says which by the model's name,
  since a turn names nothing else. Each of those three leaves out what only its maker's own server is sure to know
  (`elsewhere`).
- `first` names the best line of models a company has, and its newest release leads the list. A network founded with
  such an account starts its first agent on the first of the list, so it has to be one that uses tools well.
- `talks` keeps out of the list what is no model to converse with. A company that says so of each row is read by
  that, and any other by the models' names.
- OpenCode takes each model in one maker's words, and its list says which. `words` can't read the list, so a model
  whose row says another than `words` does is left out, and a test holds the two together over the whole list.
- MiniMax is asked in Anthropic's words, since its chat completions put what a model thinks among what it says.
- xAI's 4.20 is older than its 4.3, though it sorts after it, so it stays out of the list.
- NVIDIA loads a model as it is asked for, and `nvcf-poll-seconds` says how long a call may wait for that.
- Vertex AI lists its models to no key. The ones offered are its documents' (31 December 2026), and a new key is tried
  by counting the tokens of a word.

## Add a company

1. Read what its own documents say of its address, its key, its list and what a call may hold, then ask it for its list
   and for a turn with a key that is none. Put the refusal in `tests/recorded/refused.json`, and its list in
   `listed.json` where it shows it to anybody.
2. Write its row in `src/services.rs`, by its word. A field no other company needs goes into `Server`
   (`crates/lib/chat-completions`) or beside `says.rs`'s, with what the company does without it.
3. Add it to the table above, and to `crates/sdk/founding/catalog.toml` with `runs = "model-adapter-hosted"`, so that
   the Software page offers it, and to `founding.toml` beside it, so that a new network starts with it.

`tests/recorded` was asked on 31 December 2026. `refused.json` holds each answer to a key that is none, byte for byte.
`listed.json` holds the rows of the lists that anybody may read, less the fields nothing here reads: OpenCode's two and
NVIDIA's whole, and some rows of the others.
