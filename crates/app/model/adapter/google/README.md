# model-adapter-google

Puts Google's models, Gemini, within reach of the network's agents. Nobody sends it anything: model asks it, on the computer that holds an account, how a call to the Gemini API is written and what came back.

## Use Gemini on a network

1. Have the network run this program beside model, if it does not yet: updates' `## Add an app`.
2. Somebody with a Gemini API key adds it on their own screen: model's `## Adding an account`, with `google` as the provider.
3. An agent whose settings name `ducktape-industries/model-adapter-google` as the provider and a model of it answers from then on. harness's `list_models`, then `provider_models`, say which there are.

A new Gemini model needs nothing here as long as it is asked as the others are. Where one is asked otherwise, a new version of this program brings it, and nothing else on the network changes.

# Inside model-adapter-google

Google's adapter: Gemini's `generateContent`, streamed as `:streamGenerateContent?alt=sse` under
`https://generativelanguage.googleapis.com/v1beta`, by an API key in `x-goog-api-key`. A Google plan
has no way here: Google lets only its own programs use one. It answers the `model-adapter` trait
(`crates/traits/model-adapter`), and by the `harness-provider` trait that model takes the turns of
agents whose settings name it: `src/about.rs` says what a person knows of the provider,
`src/program.rs` which call each question is, and `crates/app/model/gemini-generate` holds the words.
