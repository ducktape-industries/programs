# gemini-generate

The words of Gemini's `generateContent`, streamed as `:streamGenerateContent?alt=sse`: a harness request as the body of
one, its chunks folded into harness events, and its refusals. Google's own adapter speaks them
(`crates/app/model/adapter/google`), and so does Google Cloud's service (`crates/app/model/adapter/hosted`).

The system prompt rides as `systemInstruction`, `max_tokens` as `maxOutputTokens`, thinking as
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
in an empty text part, and only to the same model and account (the lane rule, model-adapter `fit`). Gemini refuses a step of
the current turn whose first function call carries no signature, so a model message whose calls
carry none (another model's, another account's) gets Google's documented skip value,
`SKIP_SIGNATURE`, on its first call. A server tool's part (`toolCall`, `toolResponse`,
`executableCode`, `codeExecutionResult`) is kept whole as a server result and goes back as it came
to the same account. A call with no `id` from Google gets one of ours (`MADE_ID`), which
is never sent back.
The reply ends at the chunk that carries `finishReason`: `STOP` (a tool use where a call came),
`MAX_TOKENS`, a safety or recitation reason (a refusal whose `stop_details` are the reason and
Google's `finishMessage`), else a failure in the same words.
Usage: input is `promptTokenCount` less `cachedContentTokenCount` (Gemini's implicit cache) plus
`toolUsePromptTokenCount`, output is `candidatesTokenCount` plus `thoughtsTokenCount`.
A refusal reads `error.status`: `RESOURCE_EXHAUSTED` is limited until `RetryInfo.retryDelay`,
`UNAVAILABLE`, `INTERNAL` and `DEADLINE_EXCEEDED` busy, a token-count `INVALID_ARGUMENT` overflow;
401, 403 or the reason `API_KEY_INVALID` refuses the account itself.

A summary is one more turn that asks for it, with no tools (model-adapter `summary`).
