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

Beside the questions stand what most adapters share, each written once: server-sent events cut anywhere
(`events`), the end of an answer whose model has lost its place in a tool call (`input`), a summary asked as
one more turn (`summary`), a provider's limits read by their length (`usage`), one list of tools for a model
that takes no change to it (`tools`), and how models are shown by family and release (`naming`). `program!`
makes an `Adapter` a whole program.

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
