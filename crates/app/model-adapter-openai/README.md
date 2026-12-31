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
provider, `src/program.rs` which call each question is, and `src/wire.rs` holds the words.

Every request names the Codex release whose wire it speaks, `wire::CLIENT_VERSION`: the model list as
`/models?client_version=` and the `version` header, each turn and summary as the `version` header, as the
Codex CLI does. The Codex surface lists only the models that release may use, so the number moves when this
adapter is brought to a newer Codex release, and only then. A conversation's `cache_key` goes as the body's
`prompt_cache_key` and as the `session-id`, `thread-id` and `x-client-request-id` headers, as the Codex CLI
sends its session. A login's limits and its email are asked at one address outside its base.

## Web search

`ServerTool::WebSearch` adds the `web_search` hosted tool beside function tools.
`WebFetch` has no tool of its own here. Search runs on the provider; it does not ask
harness to execute a function. The adapter keeps complete `web_search_call` items in server
results, including their actions and any encrypted content. Text annotations become citations;
indices in multiple output-text parts are shifted into the joined text. Continuations to the
same account replay those items and annotations unchanged, with retained source titles/URLs
also rendered in a separate uncited text part. The original cited text and annotation indices
stay unchanged; the extra part contains source metadata, not fetched page content or snippets.
For any other account or provider, `wire::plain` describes the action and gives the cited titles and
addresses. The lane rule puts those in the next user message, without encrypted content or annotations.

## Pictures

`ServerTool::ImageGeneration` adds the `image_generation` hosted tool. The adapter sends
its `model` and `output_format` as asked, using `gpt-image-2.5-flare` and `png` respectively
when omitted. The image model is independent of the turn's `model`. The adapter sends `size`,
`quality`, `background`, `action`, `moderation`, `input_fidelity` and `output_compression` only
when asked, and sends an `input_image_mask` as a data URL when given an `ImageMask { media, data }`.
A turn's reference pictures are its
user `Image` blocks, sent as `input_image`. The models are listed in the catalog's `priority` order, highest first, unranked models last, each `Offered` carrying
its `priority`; a key's list ranks nothing, so its rows carry none, and a turn that draws goes to the first ranked. The completed `image_generation_call` item reads as
`Block::Image { media, data, revised_prompt }`, the image as base64 as the provider sent it,
`media` the item's `output_format` as a media type (`image/<format>`, svg as `image/svg+xml`;
png when the item names none). A call that ends
with no `result` reads as `Block::Undrawn { class, message }`: from the item's `error`, its `code`,
`message` and `moderation_details` (the stage it was stopped at and the categories) as OpenAI wrote them,
`class` `refused` where they turn the words down; an item with no `error`, which OpenAI fills for a
moderation stop and only when it has the details, says its `status` and that no reason came. The model may
say something beside it, which stays a text block of its own. A call that has a `result` drew it,
whatever its `status`: OpenAI leaves some at `generating`.

## Summaries, refusals and limits

A summary is one more turn that asks for it, with no tools (model-adapter `summary`). `Fold::used` answers
what it cost only where the terminal event reported both the input and the output count; explicit zeros are
a count.

A 401 refuses the key or the login's access token. Model asks for a replacement token once, even before
expiry. A 429 names in `Failure.limit` the full window, and its `reset` is that
window's own, else `retry-after`. `invalid_prompt`, `moderation_blocked`, any error of type
`image_generation_user_error`, and a 400 whose `param` is in `input` turn the words down (`refused`). Every
window its headers tell of is kept, by its length, and one of another family under that family's name
(`codex-spark/primary`). A place a plan leaves empty comes as one with nothing used, no length and no reset,
and is no limit, as in OpenAI's own client.
