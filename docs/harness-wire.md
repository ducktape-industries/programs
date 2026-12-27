# The harness wire

How harness asks a model, whoever serves it. harness speaks only this wire, to program `ducktape-industries/model`,
which names the call to the node of an account of the network's one pool; that node adapts it to
its provider (Anthropic Messages, OpenAI Responses, the Codex catalog) with model-wire's `adapt`
steps (`crates/lib/model-wire/src/adapt.rs`).

This is a public contract, and this page is where its rule stands: it only grows. A field, a kind
or a path is added, never renamed, removed or given another meaning. harness and the node that
answers it are built at different times, so each side reads what the other was built to say later:

- **An answer is read past what is not known.** A later field is passed over. A later event, block,
  stop reason or failure class reads as `Unknown`: the event or block is left out of the reply, the
  stop ends the turn, and the failure is the provider's. A turn a provider answered and charged is
  never lost because its reader is older.
- **A request is refused by the name of what is not known.** A field, a tool, a target or a user
  block the reader was not built for answers a `Failure` of class `wire` that names it, so nothing
  runs as less than was asked.

A request names a picture by the blobs that hold its bytes (`Kept`) and never carries what the network
holds already, so whoever answers one reads blobs of the network it serves.

The types are model-wire's (`crates/lib/model-wire/src/lib.rs`), as JSON;
`crates/lib/model-wire/tests/later.rs` holds both rules.

## Asks

| ask | body | answer |
|---|---|---|
| `POST /turn` | a `Request` | server-sent events, each `data:` one `Event` (`block`, `delta`, `end`), ending in one `reply` or `failed`; a line that starts with `:` says nothing and is skipped, and program model sends none, since every line it sends is a write on the chain |
| `POST /summary` | a `Request`, its `compaction_instruction` the words the summary is asked with (none: model-wire `adapt::SUMMARIZE`) | a `Summarized`; asked with `accept: text/event-stream`, a service may answer comment lines then one `SummaryEvent` |
| `GET /models/{name}` | none | a `Model`: its provider, context window and picture limits |
| `GET /models` | none | the provider's own list, `[{id, name}]` (`Offered`) |

An answer that is no reply is a `Failure` (`class`: dropped, provider, overloaded, wire,
overflow, pictures, limited, refused; `message`; a limit's `reset`) under the provider's own status, or
502 where the provider said 200 but nothing reads.

## Accounts

`Request.target` names the account a service answers as: `pinned {service, account}` that
account alone, `unpinned` the service's choice, which a request that names no target is.

## Answer header

Each answer names the account that gave it in `x-harness-account` (model-wire `budget::ACCOUNT`),
the label a pin names, and harness pins the conversation to it. What an account has used is model's
to read (`Usage`), never an answer header.
