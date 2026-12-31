# model-adapter

The `model-adapter` trait: one AI provider's own wire, behind a program of its own. A provider is added to a
network by adding such a program, with no new version of the model program, harness, the app or a node.
Every type and what it means stands in `src/lib.rs` and `src/about.rs`; how to write an adapter, step by
step, is the model program's guide (`## Write an adapter`), which every network carries.

An adapter is asked and does nothing else. It is shown no key, sends nothing and keeps nothing: it answers
which call asks a provider something (`Write`), what an answer says as it comes (`Hear`) or whole (`Read`),
and what a person knows of the provider (`About`). The model program sends the call, to the account's own
server alone, and puts the account's key in it. It runs the adapter's code beside itself on the computer
that makes the call (`QUERY_HERE`), so no conversation leaves that computer to be put in a provider's words,
and nothing waits on another computer while an answer comes. Run so, an adapter has nothing of the network
to read. It does read each conversation it is asked about and writes what its model is heard to say, so the
network's owners turn one on.

A way to an account (`Way`) may keep a part of its address for whoever adds one, such as the name of their own
resource (`KeyAt`). The model program fills it with letters, digits and hyphens alone, so what a person writes
there can never send their key to another server, and it goes by the filled address as by any other from then on.

Beside the questions stand what most adapters share, each written once: server-sent events cut anywhere
(`events`), the end of an answer whose model has lost its place in a tool call (`input`), a summary asked as
one more turn (`summary`), a provider's limits read by their length (`usage`), one list of tools for a model
that takes no change to it (`tools`), and how models are shown by family and release (`naming`). `program!`
makes an `Adapter` a whole program.

## How much of a summary came (`summary`)

When a summary breaks off, the adapter can say how far it got without giving away any of it. Keep
`summary::Progress` in the turn's fold, add one to `events` for each provider event, return it from
`Metered::progress` and use its `dropped()` for an unfinished reply. `Summing` counts Unicode scalar
values in the text or reasoning a block opens with and in every `Delta`, and the run of whitespace
at the end, across pieces. It never stops the answer. One provider event can give several deltas
or none.

Flatten `Progress` into the fold to keep its `events` field where it was. Only a summary begun with
these counts has the extra `summary` field. If a summary was already under way, only its provider
event count is known. `public_counts` reconstructs the fixed count messages from numbers alone:
a `dropped` failure can also hold words from the conversation, so its message cannot go out as is.

## A model that has lost its place (`input`)

A provider that holds a tool call's input to JSON lets a model that wrote a key wrong go on with a colon or
with blanks alone, and a model that takes to blanks writes them until the provider cuts the answer, a quarter
of an hour later at OpenAI. Nothing that comes on the way can become a call. So `events` ends such an answer
as `dropped` at the 1,000th blank in a row outside a JSON string, and harness asks again as after any answer
that broke off. No clock is read, so an answer that only takes long goes on. A model that writes an input as
it should puts no blank or one between two parts, and one that lays it out in lines as many as the part is
deep. Blanks inside a string are what the model means to say, and are not counted.

## The lane rule (`fit`)

The model program fits a request before it asks the adapter to write it, by who wrote each assistant block
and who reads the call. What only a block's writer can put in words, its writer's adapter is asked for
first (`Plain`), so an adapter never meets a seal of another provider:

- User text, images, tool results, assistant text and tool calls always go, as they were said: an id its
  provider refuses is the adapter's to respell, and a change to the tools the adapter's to tell.
- A reasoning seal goes back only to what reads it, by the reader's `Seals`: the same model (Anthropic's
  signatures), or the same model and account (OpenAI's encrypted reasoning, Gemini's thought signatures).
  Where its provider seals none, a model's own reasoning goes back to it as words. Otherwise the reasoning
  is left out, never sent as words: the new model would read them as its own reply.
- Only the provider and account that ran a server tool get its blocks back as they were. Elsewhere,
  including when either account is unknown, the assistant's text stays exactly what it said, without
  native citations. What the tool looked up and found, and the titles and addresses the writer adds
  to a cited text, go as a quote in the next user message. `Plain` describes the activity in words,
  never as a call to imitate. If the writer is absent, its evidence is absent, not the assistant's text.
- A server tool's use and result travel together, both native or both in words. A use can be deferred
  until the next turn, which may name another account. Sending the use alone then gets the request
  refused. Only its own account gets an unanswered use, and only in the newest turn, where the API
  can still run it. Elsewhere it is left out, along with any reasoning left trailing. There is no
  evidence of a search that did not run.
- Across adjacent assistant turns the quotes wait for the next user message. They follow tool results,
  never separating a call from its result. Where the API takes only results after a deferred use, its
  adapter puts the quote inside the last result like anything else beside it.
- A turn paused at a server tool (`pause_turn`) stays last for the account that can resume it. Any
  earlier quotes go before that turn. Another account gets the quotes with the request to go on.
  If nothing remains of the assistant's turn, the original question stands, with any findings but
  without an invented reply or a request to continue it.
- A sealed summary goes back to its own provider; any other reads its words. One that covers a tool
  change has no seal: Anthropic records the change in the block (`tool_changes`), under its signature, and
  would put it over the `tools` sent beside it, so its own provider reads its words too.
