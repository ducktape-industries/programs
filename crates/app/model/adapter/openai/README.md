# model-adapter-openai

Puts OpenAI's models within reach of the network's agents. Nobody sends it anything: model asks it, on the computer that holds an account, how a call to OpenAI is written and what came back.

## Use OpenAI's models on a network

1. Have the network run this program beside model, if it does not yet: updates' `## Add an app`.
2. Somebody with a ChatGPT plan or an OpenAI API key adds it on their own screen: model's `## Adding an account`, with `openai` as the provider.
3. An agent whose settings name `ducktape-industries/model-adapter-openai` as the provider and a model of it answers from then on. harness's `list_models`, then `provider_models`, say which there are.

A new model needs nothing here as long as it is asked as the others are. Where one is asked otherwise, a new version of this program brings it, and nothing else on the network changes.

# Inside model-adapter-openai

OpenAI's adapter: the Responses API, `/responses` under the account's base, which is the Codex surface
a ChatGPT plan opens (`https://chatgpt.com/backend-api/codex`) or the public API a key opens
(`https://api.openai.com/v1`). One body serves both, under the Codex surface's rules: the system prompt
rides as the developer's message, no `max_output_tokens`, `store: false`. It answers the
`model-adapter` trait (`crates/traits/model-adapter`), and by the `harness-provider` trait that model
takes the turns of agents whose settings name it: `src/about.rs` says what a person knows of the
provider, `src/program.rs` which call each question is, and `crates/app/model/openai-responses` holds the words.

Every request names the Codex release whose wire it speaks, `CLIENT_VERSION`: the model list as
`/models?client_version=` and the `version` header, each turn and summary as the `version` header, as the
Codex CLI does. The Codex surface lists only the models that release may use, so the number moves when this
adapter is brought to a newer Codex release, and only then. A conversation's `cache_key` goes as the body's
`prompt_cache_key` and as the `session-id`, `thread-id` and `x-client-request-id` headers, as the Codex CLI
sends its session. A login's limits and its email are asked at one address outside its base.
