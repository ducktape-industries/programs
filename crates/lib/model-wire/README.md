# model-wire

The harness wire: the one vocabulary harness speaks to a model, and an adapter per provider that
translates it to that provider's own wire and back. harness (on chain) writes requests and reads
events in it; the model program's placed code (`crates/halo-extension-model/halo`) runs the
adapters. A provider's field names appear only in its adapter's module: `anthropic` (Messages,
`/v1/`), `google` (Gemini's `generateContent`, streamed as `:streamGenerateContent?alt=sse` under
`https://generativelanguage.googleapis.com/v1beta`, an API key in `x-goog-api-key`; see Google
below) and `codex` (OpenAI's Responses, `/responses` under the account's base: the Codex surface
a ChatGPT plan opens, `https://chatgpt.com/backend-api/codex`, or the public API an API key opens,
`https://api.openai.com/v1`; one body serves both, under the Codex surface's rules: the system
prompt rides as the developer's message, no `max_output_tokens`, `store: false`).
A Google AI Ultra plan sign-in is a `google` account whose credential is a login, and `interactions`
speaks for it (Google's Interactions API, `interactions:createPerUserQuota` under the same base, the
plan's access token as a Bearer token; see Google AI Ultra plan below).
Every request the `codex` adapter sends names the Codex release whose wire it speaks,
`codex::CLIENT_VERSION`: the model list as `/models?client_version=` and the `version` header,
each turn and summary as the `version` header, as the Codex CLI does. The Codex surface lists only
the models that release may use, so the number moves when this adapter is brought to a newer Codex
release, and only then.

## Asks the model extension answers

| | request | answer |
|---|---|---|
| `POST /turn` | a `Request` | server-sent events, each `data:` one `Event`; the stream ends with exactly one `reply` or `failed`. Every line sent is a write on the chain, so what says nothing is not sent: neither a provider event that makes no `Event` nor a `delta` with no text (`adapt::Folding`) |
| `POST /summary` | a `Request`; `Accept: text/event-stream` asks for the answer as an event | a `Summarized` (200), else a `Failure`; every provider's summary is asked streamed (Anthropic's compaction too, so its connection never sits silent), and asked as an event the answer is one `SummaryEvent` (`summary` or `failed`), then ends |
| `GET /models/{name}` | | a `Model` (200), else a `Failure` |

An answer that is no reply carries a `Failure` as its body, under the provider's own status, with
the provider's own headers (its rate-limit windows) passed back as they came.
An answer that refuses the account itself rather than the one request (`adapt::account_refused`:
Anthropic's 401, or its 403 that the organization allows no OAuth login; OpenAI's 401) is not
passed back: the placed code tells model the account was refused, and model marks it lapsed and
hands the call to another ready account. A login's 401 refuses the access it was sent with, not the
login: model marks the login lapsed only until its node holds a later access, and while the login is
being renewed its calls wait for that.
Every answer also names the account that gave it in `x-harness-account` (`budget::ACCOUNT`), by the name
a `pinned` or `preferred` target gives it where the service names its accounts, else the provider's own id for it.
What an account has used is model's to read from its provider (model `Usage`), never an answer
header. A provider's own rate-limit windows are read here (`usage_windows`), every one its answer
holds and none dropped: a window is named as model keeps it (`five_hour`, `seven_day`, else the
provider's own name under its family, `unified/7d_oi`, `codex-spark/primary`), so a window no code
here knows still reaches model and the Models page. A refusal (`refused`) names in `Failure.limit`
the limit its provider says was hit, in that same naming (Anthropic: the window whose unified
status is `rejected`, else its representative claim; Codex: the full window; Google: the
QuotaFailure's `quotaId`), and its `reset` is that window's own, else `retry-after`.

A new provider plugs in as one more wire module beside these: its `usage_windows` maps every usage
or rate-limit item its answer carries into `Window` (name, share, reset), keeping an item it does not
recognise under the provider's own name rather than dropping it, and its `refused` fills
`Failure.limit` and `reset` from what the provider says was hit. Nothing past this crate names a
provider's items: model stores each `Window` as it comes and the Models view draws every one.
How the vocabulary grows, and what each side does with a word it was not built for, is
`docs/harness-wire.md`'s to say; `tests/later.rs` holds both sides to it.

## The vocabulary

- `Request`: model, max_tokens, thinking (`off`, `low`, `medium`, `high`, `xhigh` or `max`: each
  adapter sends a level under its provider's own name for that level, and the nearest one
  where the provider has none; a model that takes fewer levels than its provider refuses the
  others itself), system, tools (name, description, JSON schema), server
  tools, messages, the `target` the call goes to (`pinned` to a service and account, `preferred`:
  that account first and any other if it can't answer, `unpinned`, or `unnamed` from a harness
  that names none; harness names the account that last answered, else `unpinned`, and the node
  that answers pins the request to the account model gave the call before it fits it), and a `cache_key` the conversation's calls share
  (harness sends its conversation's number; the Codex surface sends it as the body's
  `prompt_cache_key` and as the `session-id`, `thread-id` and `x-client-request-id` headers, as
  the Codex CLI does). A user message holds text, images, tool results and tool changes; an image whose media
  is `application/pdf` (`PDF`) is a PDF, which each adapter sends as its provider's document;
  a tool change (`tools`) names the tools defined anew or differently (`defined`) and the ones taken
  away (`withdrawn`) from that message on, while `tools` stays as first sent, so what a provider
  cached of the conversation stays valid. Anthropic is told each change right after its message
  (a `system` message of `tool_addition` and `tool_removal` blocks) where the model takes one
  (`anthropic::takes_tool_changes`); for every other model and provider `fit` makes one list of them;
  an assistant message holds `Block`s and the
  `Lane` that wrote it: provider, model, and the egress service and account that answered.
- `Model`: the provider, the context window, and the picture limits where the provider states them.
- `Block`: text (with the provider's citations), reasoning (with its seal), redacted reasoning, a
  tool use, a server-tool use and result, and a summary. `sealed` and `citations` hold what a
  provider issued and takes back verbatim; nothing on harness's side reads them.
- `Event`: a block opens at its place in the reply (`block`), grows by text (`delta`: its text, its
  reasoning or its input's JSON, never empty) and ends (`end`); then `reply` (the authority on the turn) or
  `failed`. A signature or other seal never streams: it arrives in the reply.
- `Usage`: input (the prompt's uncached share), output (reasoning included), cache read and write.
  `Reply.prompt` is the prompt's own size where the provider reports it before answering, and
  `Reply.context` the tokens a reply's last pass left in context where it ran in several (server
  tools), while `usage` stays the sum, what the reply cost.
- `Failure`: a `Class` (dropped, provider, overloaded, wire, overflow, pictures, limited, refused), the
  words, for a limited or busy account the reset it waits for (seconds since the epoch), and for a
  limited one the limit its provider said was hit (`limit`, null where it named none). harness
  waits on that reset; it reads no provider header for it. A refusal that names a PDF
  (`blames_a_pdf`), whole or as the reply streams, is `pictures`, as one that names an image is, so
  harness asks again with words in its place. `refused` says the words asked were turned down, so
  asking them again is answered the same: a summary whose answer finished with none in it, or a refusal in
  which the provider names the words (Anthropic: an `invalid_request_error` that opens with the path
  of a message, `messages.3.content`, or names its content filtering policy; OpenAI: `invalid_prompt`,
  `moderation_blocked`, any error of type `image_generation_user_error`, or a 400 whose `param` is in
  `input`; Google names nothing that tells them apart). harness drops from a
  context what a summary of this class would have covered, so an adapter gives it only where the provider said so:
  a refusal it does not know (an unpaid account, a timeout) stays `provider`.

The optional `Request.compaction_instruction` sets Anthropic native `compaction.instructions`
on summary requests and replaces the appended Codex instruction on
`POST /summary` only. Missing keeps the existing default. On summary requests, blank values
are refused by the adapter. Ordinary turns do not consume this field. Harness sends it only for summaries,
outside the system prompt. `fit` preserves it. It is omitted from serialized requests when absent.
An Anthropic summary request is its turn's request with `compaction` beside it, tools and cache marks
included, so it reads the conversation from the cache its turns wrote. The model may therefore call a
tool: the instructions end by asking it not to (Anthropic's own default says so itself), and a
summary that stopped at a tool call is `dropped`, so harness asks again. A Codex summary
carries no tools.

A user message answering a turn whose server tool the API deferred (a `server_tool_use` with no
result in its own message, which the API runs once that turn's calls are answered) holds only
`tool_result` blocks, as the Messages API requires there. Each result keeps what it carries, a
failed result holding a note in place of each image (it may hold only text); whatever else the
message carries goes inside its last result, which then holds the cache mark.

A turn is spelled from its request alone: the adapter adds nothing about the account that sends
it.

## Codex web search

`ServerTool::WebSearch` adds the Codex `web_search` hosted tool beside function tools.
`WebFetch` has no separate Codex tool mapping. Search runs on the provider; it does not ask
harness to execute a function. The adapter keeps complete `web_search_call` items in server
results, including their actions and any encrypted content. Text annotations become citations;
indices in multiple output-text parts are shifted into the joined text. Continuations to the
same account replay those items and annotations unchanged, with retained source titles/URLs
also rendered in a separate uncited text part. The original cited text and annotation indices
stay unchanged; the extra part contains source metadata, not fetched page content or snippets.
Other accounts/providers keep their existing search-action and cited-title/URL text conversion,
never encrypted content or native annotations.
Provider entitlement and search availability are determined by the serving account, not by
request serialization. harness sends foreign server blocks and citations as they were said, and
`fit` alone turns them into words, by the originating provider's conversion.

## Codex image generation

`ServerTool::ImageGeneration` adds the Codex `image_generation` hosted tool. The adapter sends
its `model` and `output_format` as asked, using `gpt-image-2.5-flare` and `png` respectively
when omitted. The image model is independent of the turn's `model`. The adapter sends `size`,
`quality`, `background`, `action`, `moderation`, `input_fidelity` and `output_compression` only
when asked, and sends an `input_image_mask` as a data URL when given an `ImageMask { media, data }`.
A turn's reference pictures are its
user `Image` blocks, sent as `input_image`. The Codex adapter answers `GET /models`
in the catalog's `priority` order, highest first, unranked models last, each `Offered` carrying
its `priority`; a key's `/v1/models` and Anthropic's list rank nothing, so their rows carry none. The completed `image_generation_call` item reads as
`Block::Image { media, data, revised_prompt }`, the image as base64 as the provider sent it,
`media` the item's `output_format` as a media type (`image/<format>`, svg as `image/svg+xml`;
png when the item names none). The model node keeps it before it says it: it puts the image as files chunk blobs (1 MiB,
kind `chunk`) and says `Block::Kept { media, chunks, size, revised_prompt }`, `chunks` their
sha256 ids in hex, so a reply harness reads names the image and never carries it. A call that ends
with no `result` reads as `Block::Undrawn { class, message }`: from the item's `error`, its `code`,
`message` and `moderation_details` (the stage it was stopped at and the categories) as OpenAI wrote them,
`class` `refused` where they turn the words down; an item with no `error`, which OpenAI fills for a
moderation stop and only when it has the details, says its `status` and that no reason came. The model may
say something beside it, which stays a text block of its own. A call that has a `result` drew it,
whatever its `status`: OpenAI leaves some at `generating`. No adapter
sends any of the three back to a provider (codex, anthropic and `fit` leave them out of history), and the
Anthropic adapter, which has no image tool, leaves `ImageGeneration` out of its request.

## Google

The `google` adapter speaks Gemini's `generateContent` for an API key from Google AI Studio. The
system prompt rides as `systemInstruction`, `max_tokens` as `maxOutputTokens`, thinking as
`thinkingLevel` (`off` and `low` ask `low`, `xhigh` and `max` ask `high`; Gemini 4 thinks always) with
`includeThoughts`, tools as `functionDeclarations` whose schema goes whole as
`parametersJsonSchema`, `WebSearch` as `googleSearch` and `WebFetch` as `urlContext` (with
`includeServerSideToolInvocations`), and a tool result as a `functionResponse` named for its call
(its words under `output`, or `error` when it failed), its pictures as `inlineData` beside it.
The model list is `/models?pageSize=1000`, the models that offer `generateContent` (image models
marked `draws: true`); a model's window is its `inputTokenLimit`. `ServerTool::ImageGeneration`
requests `responseModalities: ["IMAGE", "TEXT"]` with `imageConfig` (`aspectRatio`, `imageSize`,
uppercase `background`), tags the base reference image and `input_image_mask` with `imageMetadata`
(`BASE_IMAGE` / `MASK`), and folds non-thought `inlineData` parts into `Block::Image` (failing as `Class::Wire` when an image part names no media type).

A chunk's thought text reads as reasoning, which never goes back. A `thoughtSignature` reads as a
reasoning block of its own whose seal is `{"thoughtSignature": …}`, placed before the function call
it came on, or after the text it came on; it goes back on the next part (the call), else alone
in an empty text part, and only to the same model and account (`fit`). Gemini refuses a step of
the current turn whose first function call carries no signature, so a model message whose calls
carry none (another model's, another account's) gets Google's documented skip value,
`google::SKIP_SIGNATURE`, on its first call. A server tool's part (`toolCall`, `toolResponse`,
`executableCode`, `codeExecutionResult`) is kept whole as a server result and goes back as it came
to the same account. A call with no `id` from Google gets one of ours (`google::MADE_ID`), which
is never sent back.
The reply ends at the chunk that carries `finishReason`: `STOP` (a tool use where a call came),
`MAX_TOKENS`, a safety or recitation reason (a refusal whose `stop_details` are the reason and
Google's `finishMessage`), else a failure in the same words.
Usage: input is `promptTokenCount` less `cachedContentTokenCount` (Gemini's implicit cache) plus
`toolUsePromptTokenCount`, output is `candidatesTokenCount` plus `thoughtsTokenCount`.
A refusal reads `error.status`: `RESOURCE_EXHAUSTED` is limited until `RetryInfo.retryDelay`,
`UNAVAILABLE`, `INTERNAL` and `DEADLINE_EXCEEDED` busy, a token-count `INVALID_ARGUMENT` overflow;
401, 403 or the reason `API_KEY_INVALID` refuses the account itself.

## Google AI Ultra plan

A Google account signed in to its Google AI Ultra plan is a `google` account whose credential is a
login (`Credential::Login`), and `interactions` speaks for it: each turn and summary is
`POST /interactions:createPerUserQuota` under the Gemini API's base, with `store: false`,
`stream: true` and the whole conversation as typed steps. A user's words and pictures go as
`user_input`, a tool result as `function_result` (its words, or its words and pictures; `is_error`
when it failed), the model's words as `model_output`, its calls as `function_call` and its signed
reasoning as `thought` with its `signature` and summary. The system prompt rides as
`system_instruction`, tools as `function` tools whose schema goes whole as `parameters`,
`max_tokens` as `max_output_tokens` when positive, thinking as `thinking_level` as for a key, with
`thinking_summaries: auto`. Google's per-user quota endpoint (`interactions:createPerUserQuota`) does
not support image generation, so `Provider::draws_with(Credential::Login)` is `false`,
`interactions::MODELS` lists only the five supported text/coding models (`draws: false`), and
`interactions::body` refuses `ServerTool::ImageGeneration` with a `Class::Wire` error naming a
Google API key (`google.rs` / `generateContent`). Other server tools are not sent.
`Provider::draws_with`, `Provider::default_image_model` and `adapt::image_turn_model` own each
provider's drawing capability, default model and turn-model selection.

The answer streams step events: `step.start`, `step.delta` (`text`, `thought_summary`,
`thought_signature`, `arguments_delta`) and `step.stop` open, grow and end a block. A thought's
signature seals it as `{"thoughtSignature": …}`, which goes back as a key's does, only to the same
model and account (`fit`); a model message whose calls carry none gets `google::SKIP_SIGNATURE` in
a thought before them. `interaction.completed` ends the reply: `completed` (a tool use where a call
came), `requires_action` a tool use, `incomplete` out of tokens, anything else a failure; an `error`
event fails as Google's refusals do. Usage: input is `total_input_tokens` less
`total_cached_tokens`, output `total_output_tokens` plus `total_thought_tokens`. The plan has no
model list, so `adapt::known` answers the list with `interactions::MODELS` and a model with no
window, without asking.

The plan's grant is bound to a key (RFC 9449), and `dpop` signs for it: `dpop::Key` is the P-256
key the sign-in makes and the grant keeps (`kty`, `crv`, `x`, `y`, `d`), and `dpop::proof` the
ES256 proof each token request carries in its `dpop` header, whose header shows only the public
half and whose `jti` is `dpop::id_of` the code a sign-in trades, or of a refresh's own seed. A
refresh Google answers `use_dpop_nonce` is asked again once with the `dpop-nonce` it gave
(RFC 9449 §8). Only the refresh token is bound: Google's token answer names the access token's
`token_type`, and the plan's access token goes to turns, usage and userinfo as a plain Bearer
token, as Pi's Google AI Ultra client (earendil-works/pi, `packages/ai/src/auth/oauth/google-ai-ultra.ts`)
sends it. A token answer whose `token_type` is `DPoP` (`dpop::binds_access`) would bind the access
token too, which nothing here signs for, so the sign-in refuses it and a refresh lapses the grant
saying so.

model-wire links into program wasm (harness, model), where nothing may reach getrandom: the
program build turns on getrandom backends that link wasm-bindgen, which a program's wasm must not
import. So `dpop` signs with p256 0.14, deterministically (RFC 6979), whose graph carries
rand_core 0.10 and no getrandom; p256 0.13's rand_core 0.6 reaches getrandom 0.2.

## The sign-in catalog (`sign_in`)

Every fact of how an account is had from a provider lives here, so a provider or a way is added
or changed by a programs change and a Set, never by an app or node build. `sign_in::OFFERINGS`
lists each provider the model program serves, by its `adapt::Provider`, with its name and its
ways; each provider's ways are in its adapter module (`anthropic::WAYS`, `codex::WAYS`,
`google::WAYS`). A way has an id (`claude`, `anthropic-key`, `chatgpt`, `openai-key`,
`gemini-key`, `google-ai-ultra`), the name a person reads (`Said`: in each language the catalog
is written in), the base its account calls, and either a key (`Keyed`: the header the key rides
in and its prefix) or a sign-in plan (`Plan`): the authorize and token URLs, the client id and
any client secret, the scopes, the redirect, whether the token request is a form, the extra
authorize parameters, whether the grant is bound to a key (`bound`, DPoP), the issuers and the
scope the answer must carry, the headers and ID-token claims the account keeps, and any `terms`
a person is shown first. `adapt::Provider::serving` and `Provider::hosts` read their hosts from
the same ways, so the model program tells a base's provider from this one list.

Only the model program reads it. Its chain answers `Ways` (each way's id, name and whether it
is a plan, with its `terms`), `WaysIn` (the same, worded in the languages the asker names) and
`SignIn` (`Plan::authorize` for the challenge, state and nonce a signer drew, and the redirect
when `Plan::comes_back_here`); its halo reads the code from what came back, trades it at
`token_url` with the same plan, and makes the account. A signer (model-view, the founding
procedure) reads those answers and links none of the catalog, so the page a sign-in opens and
the exchange that ends it come from one copy, the model program's.

## The lane rule (`fit`)

Each adapter fits a request before it spells it, by who wrote each assistant block and who reads
the call:

- User text, images, tool results, assistant text and tool calls always go. A tool call's id is
  rewritten (the same way in its result) only where the target refuses its pattern.
- A reasoning seal goes back only to what reads it: Anthropic's signatures and redacted thinking
  to the same model, Codex's encrypted reasoning and Gemini's thought signatures to the same
  model and account. Otherwise the
  reasoning is left out, never sent as words: the new model would read them as its own reply.
- A server tool's blocks and cited text go back as they were only to the same provider and
  account; otherwise as their words, with each cited page's title and address.
- A server tool's use and its result go back as they were together or as words together. The API
  runs a use it deferred at the start of the next turn, so the two can sit in turns that name
  different accounts, or none (a turn cut off before its answer named one); a use sent without its
  result is refused, on every ask. A use no result answers goes as it was only in the newest turn,
  to its own account, where the API still runs it. Anywhere else it is left out, with the reasoning
  it would leave last: nobody else can run it, and as words behind the turn's tool calls it reads as a
  prefill, which newer Claude models refuse. The model that reads the turn searches again if it needs to.
- A turn paused at a server tool (`pause_turn`) ends the request that has it go on, which only its
  own account takes. Any other is asked to go on in a user message after it, or, where the turn holds
  nothing else that account reads, asked afresh without it.
- A sealed summary goes back to its own provider; any other reads its words. One that covers a tool
  change has no seal: Anthropic records the change in the block (`tool_changes`), under its signature, and
  would put it over the `tools` sent beside it, so its own provider reads its words too.

A request with an `unnamed` target comes from a harness that judged accounts itself, so its server
tool's blocks and cited text go as harness sent them. Codex's encrypted reasoning, which that
harness never judged, goes only to a pinned or preferred, matching account, and is left out
otherwise.

A `preferred` target reads as a pin to its account, so the fitted request carries that account's
seals. Whoever sends it asks that account first; when the account refuses it or answers 429, the
same request is fitted again as `unpinned` and asked once more of any account, so no seal reaches
an account that did not mint it.

`Summarized` optionally preserves `model` (as actually reported, distinct from the selected
seal lane) and `usage` (the four reported billed token counts). Missing fields remain absent
when an old summary is decoded and re-encoded. `tokens` remains the compacted context/output
size used by compaction; consumers must not substitute it for billed input/cache usage.
Anthropic summary usage sums complete reported iterations, since the aggregate leaves a compaction's
own iteration out, and uses complete reported aggregate input/output counts where no complete iterations
are reported. An incomplete compaction iteration is
unavailable, not an all-zero usage record. Adapters completing a summary through an ordinary
model turn preserve that reply's reported model and usage.
`codex::Fold::reported_usage()` preserves whether the terminal provider object actually reported
both required input and output counters. Missing/partial evidence returns `None`; explicit zero
counts return `Some(Usage::default())`. Summary producers use this evidence rather than wrapping
the ordinary reply's default-filled counters as present.
