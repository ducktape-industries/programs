# model-adapter

The translation between the harness wire and each model provider's own wire, as a program anyone
may query. harness asks it in-frame; nothing it answers touches state, and it holds none.
The steps are model-wire's `adapt` module; this program is their on-chain surface. A node that
serves a model holds the provider's accounts and relays bytes, and knows no provider's wire.

Providers: `anthropic` (Messages, `/v1/messages`, the Claude agent identity first in `system`)
and `openai` (Responses, `/responses` under the account's base: `https://chatgpt.com/backend-api/codex`
for a ChatGPT plan, `https://api.openai.com/v1` for an API key).

## Queries

Every query is answered for anyone, and none touches state. It holds no ops. harness asks `Known`, `Head`, `Translate`, `Read` and `Budget` in-frame and `Body` through its reads.

| query | answers |
|---|---|
| `Known { provider, ask }` | the answer an ask has without being sent (a `model` on `openai`, read as `Read` reads one), or none: then it is sent. |
| `Head { provider, ask, header, sealed, target }` | the provider request line for a harness-wire request, from its header part alone (`header`, the request's JSON with its messages left out or empty): method, target, headers, and whether its answer streams. `sealed` says the messages carry a summary the provider sealed; `target` (JSON) the account the gateway answers as, for its `x-gateway-*` headers. `ask` is `turn`, `summary`, `model { name }` or `models`, the provider's own list (Anthropic's `GET /v1/models?limit=1000`, the Codex catalog's `GET /models?client_version=…`, which an API key's `/models` answers too), read by `Read` as `[{id, name}]`. Refused for an unknown provider, a header that is not the harness wire, a blank compaction instruction, or an ask `Known` answers. |
| `Body { provider, ask, parts }` | the provider's request body, as its bytes and not encoded, for the harness-wire request whose JSON is the blobs `parts` joined. It reads every part, so a caller asks it off the block path (a `$reads` read); its answer is then the egress request's body as it stands. |
| `Translate { provider, ask, model, fold, events }` | each streamed provider event's harness-wire server-sent event lines, in order, and the fold to carry into the next call (empty `fold` starts one). The caller judges the end: a stream that stopped before the provider finished is the caller's to fail. An `openai` summary answers one summary line once its turn ends. |
| `Read { provider, ask, model, status, headers, body, now }` | a whole provider answer read into the harness wire: a model or a summary (200), else the provider's failure under its status. `now` is seconds since the epoch, for a limit's reset. An `openai` model answers without an answer: send it with any status and an empty body. |
| `Budget { provider, headers }` | the provider's usage-window headers in harness's own words (`x-harness-window-*`, `x-harness-status`). |
