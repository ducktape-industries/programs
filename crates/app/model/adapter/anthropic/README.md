# model-adapter-anthropic

Puts Anthropic's models, Claude, within reach of the network's agents. Nobody sends it anything: model asks it, on the computer that holds an account, how a call to Anthropic is written and what came back.

## Use Claude on a network

1. Have the network run this program beside model, if it does not yet: updates' `## Add an app`.
2. Somebody with a Claude plan or an Anthropic API key adds it on their own screen: model's `## Adding an account`, with `anthropic` as the provider.
3. An agent whose settings name `ducktape-industries/model-adapter-anthropic` as the provider and a model of it answers from then on. harness's `list_models`, then `provider_models`, say which there are.

A new Claude model needs nothing here as long as it is asked as the others are. Where one is asked otherwise, a new version of this program brings it, and nothing else on the network changes.

# Inside model-adapter-anthropic

Anthropic's adapter: the Messages API under `https://api.anthropic.com`, by a Claude plan a person
signs in to or by an API key. It answers the `model-adapter` trait (`crates/traits/model-adapter`), and
by the `harness-provider` trait that model takes the turns of agents whose settings name it:
`src/about.rs` says what a person knows of the provider, `src/program.rs` which call each question is,
and `crates/app/model/anthropic-messages` holds the words.

A login's requests open with the line that names the program it was given to (`AGENT_IDENTITY`), and
a key's never do, whichever the prompt opened with. Its usage, and whose it is, are asked at two addresses
of the same server that take a login alone.
