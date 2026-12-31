# openai-responses

The words of OpenAI's Responses API (`/responses`): a harness request as the body of one, its events folded into harness
events, and its refusals and limits. OpenAI's own adapter speaks them (`crates/app/model-adapter-openai`), and so do
companies whose service takes them (`crates/app/model-adapter-hosted`).

## Web search

`ServerTool::WebSearch` adds the `web_search` hosted tool beside function tools.
`WebFetch` has no tool of its own here. Search runs on the provider; it does not ask
harness to execute a function. The adapter keeps complete `web_search_call` items in server
results, including their actions and any encrypted content. Text annotations become citations;
indices in multiple output-text parts are shifted into the joined text. Continuations to the
same account replay those items and annotations unchanged, with retained source titles/URLs
also rendered in a separate uncited text part. The original cited text and annotation indices
stay unchanged; the extra part contains source metadata, not fetched page content or snippets.
For any other account or provider, `plain` describes the action and gives the cited titles and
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

## A server of somebody else

`elsewhere` is the body as a server that is not OpenAI's own takes it: without the fields only that one is sure to know,
and with a model of another maker told to think as hard as every one of them can, at `low`, `medium` or `high`.
