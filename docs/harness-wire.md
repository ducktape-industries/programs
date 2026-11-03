# The harness wire

How harness asks a model, whoever serves it. harness speaks only this wire to a route's services
(harness `SetRoute`, wire `harness`); each egress service that serves models adapts it to its
provider (Anthropic Messages, OpenAI Responses, the Codex catalog) itself, with model-wire's
`adapt` steps (`crates/lib/model-wire/src/adapt.rs`). A provider harness has never heard of is
an egress service that speaks this wire: its owner registers it and names it in a route, and no
program changes.

This is a public contract: it only grows. A field or a path is added, never renamed or removed,
and a reader ignores what it does not know, so an adapter written against it keeps working.
The types are model-wire's (`crates/lib/model-wire/src/lib.rs`), as JSON.

## Asks

| ask | body | answer |
|---|---|---|
| `POST /turn` | a `Request` | server-sent events, each `data:` one `Event` (`block`, `delta`, `end`), ending in one `reply` or `failed`; a line that starts with `:` keeps the stream alive and is skipped |
| `POST /summary` | a `Request`, its `compaction_instruction` the words the summary is asked with (none: model-wire `adapt::SUMMARIZE`) | a `Summarized`; asked with `accept: text/event-stream`, a service may answer comment lines then one `SummaryEvent` |
| `GET /models/{name}` | none | a `Model`: its provider, context window and picture limits |
| `GET /models` | none | the provider's own list, `[{id, name}]` (`Offered`) |

An answer that is no reply is a `Failure` (`class`: dropped, provider, overloaded, wire,
overflow, pictures, limited; `message`; a limit's `reset`) under the provider's own status, or
502 where the provider said 200 but nothing reads.

## Accounts

`Request.target` names the account a service answers as: `pinned {service, account}` that
account alone, `preferred {service, account}` that one first and another if it is limited,
`unpinned` or `unnamed` the service's choice.

## Answer headers

Each answer names its account and usage windows in harness's own words (model-wire `budget`):
`x-harness-window-<length>-used`, `-reset`, `-status` for each window (`5h`, `7d`),
`x-harness-status`, `x-harness-account` (the label a pin names) and `x-harness-pool` (the
accounts the service could have answered with). harness reads them for its budget and pins.
