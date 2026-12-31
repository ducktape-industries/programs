# model-wire

The harness wire: the one vocabulary harness speaks to a model. harness (on chain) writes requests and
reads events in it, and the model program's placed code (`crates/halo-extension-model/halo`) answers, or that of
acp (`crates/halo-extension-acp/halo`) for an agent somebody else made, whose turns are whole. No
provider is named here: the node has the provider's adapter, a program that answers the `model-adapter`
trait (`crates/traits/model-adapter`), put each request in the provider's own words and read its answer
back into these.

## Asks the model program answers

| | request | answer |
|---|---|---|
| `POST /turn` | a `Request` | server-sent events, each `data:` one `Event`; the stream ends with exactly one `reply` or `failed`, or, from who does the whole turn itself, one `over`. Every line sent is a write on the chain, so an event that says nothing (`Event::says_nothing`) is not sent |
| `POST /summary` | a `Request`; `Accept: text/event-stream` asks for the answer as an event | a `Summarized` (200), else a `Failure`; asked as an event the answer is one `SummaryEvent` (`summary` or `failed`), then ends |
| `GET /models` | | the models offered, each an `Offered` (200), else a `Failure` |
| `GET /models/{name}` | | a `Model` (200), else a `Failure` |

An answer that is no reply carries a `Failure` as its body, under the provider's own status, with the
provider's own headers passed back as they came. An answer that refuses the account itself rather than
the one request, which its adapter says (`Told::Refused`), is not passed back: the placed code tells model
the account was refused. A key lapses, but a login's 401 refuses the access token the call used. Model
asks the node to renew it once, even before expiry. Calls refused on that token go to another ready
account or wait for the new token. If the early renewal yields no token or the provider refuses the
replacement before it works, the owner is told and those calls fail if no other account can take them.
Unless the provider refused the refresh token itself, the ordinary renewal can still restore the login.

Every answer also names the account that gave it in `x-harness-account` (`budget::ACCOUNT`), and an ask names
in the same header the account that still holds its conversation, where one does. What an
account has used is model's to read from its provider (model `Usage`), never an answer header. A turn's
answer says how long it took there in `x-harness-pace` (`pace.rs`), where the computer can tell. Model's own code
writes it, and drops one a provider sends.

How the vocabulary grows, and what each side does with a word it was not built for, is
`docs/harness-wire.md`'s to say; `tests/later.rs` holds both sides to it.

## The vocabulary

- `Request`: model, max_tokens, thinking (`off`, `low`, `medium`, `high`, `xhigh` or `max`: each
  adapter sends a level under its provider's own name for that level, and the nearest one
  where the provider has none; a model that takes fewer levels than its provider refuses the
  others itself), system, tools (name, description, JSON schema), server
  tools, messages, the `target` the call goes to (`pinned` to a service and account, or
  `unpinned`, as a request that names none reads; harness names the account that last answered,
  else `unpinned`, and the node that answers pins the request to the account model gave the call
  before it fits it), and a `cache_key` the conversation's calls share (harness sends its
  conversation's number, and to who does whole turns the name of the talk's place). A user message holds text, images, tool results and tool changes; an image whose media
  is `application/pdf` (`PDF`) is a PDF, which each adapter sends as its provider's document. An image is
  carried as base64 (`Image`), or named for the node that answers to read, by the blobs its bytes are in, in
  turn (`Kept`, `named.rs`). The node puts each back as an `Image`, or as words where it can't read one of its
  blobs, before an adapter is asked to write the request;
  a tool change (`tools`) names the tools defined anew or differently (`defined`) and the ones taken
  away (`withdrawn`) from that message on, while `tools` stays as first sent, so what a provider
  cached of the conversation stays valid. An adapter whose model takes no such change makes one list of
  them (model-adapter `tools::as_they_stand`);
  an assistant message holds `Block`s and the
  `Lane` that wrote it: provider, model, and the egress service and account that answered.
- `Model`: the provider, the context window, and the picture limits where the provider states them.
- `Block`: text (with the provider's citations), reasoning (with its seal), redacted reasoning, a
  tool use, a server-tool use and result, and a summary. `sealed` and `citations` hold what a
  provider issued and takes back verbatim; nothing on harness's side reads them. The input of a
  server-tool use that is a step of an agent whose turns are whole is an `OwnStep`.
- `Event`: a block opens at its place in the reply (`block`), grows by text (`delta`: its text, its
  reasoning or its input's JSON, never empty) and ends (`end`); then `reply` (the authority on the turn) or
  `failed`. A signature or other seal never streams: it arrives in the reply. `over` ends an answer whose events
  were all of it: what they said stands, each block where it was said.
- `Usage`: input (the prompt's uncached share), output (reasoning included), cache read and write.
  `Reply.prompt` is the prompt's own size where the provider reports it before answering, and
  `Reply.context` the tokens a reply's last pass left in context where it ran in several (server
  tools), while `usage` stays the sum, what the reply cost. `Over.context` (`Filled`) is the same of a whole turn's
  agent, which alone knows what its context holds and how much fits in it.
- `Failure`: a `Class` (dropped, provider, overloaded, wire, overflow, pictures, limited, refused), the
  words, for a limited or busy account the reset it waits for (seconds since the epoch), and for a
  limited one the limit its provider said was hit (`limit`, null where it named none). harness
  waits on that reset; it reads no provider header for it. A refusal that names a PDF
  (`blames_a_pdf`), whole or as the reply streams, is `pictures`, as one that names an image is, so
  harness asks again with words in its place. `refused` says the words asked were turned down, so
  asking them again is answered the same: a summary whose answer finished with none in it, or a refusal in
  which the provider names the words. harness drops from a context what a summary of this class would have
  covered, so an adapter gives it only where the provider said so: a refusal it does not know (an unpaid
  account, a timeout) stays `provider`.

`Request.compaction_instruction` is what a summary is asked with, in place of the adapter's own words; one
that is blank is refused. Ordinary turns do not have it. Harness sends it only for summaries, outside the
system prompt, and it is omitted from a serialized request when absent.

`Summarized` optionally preserves `model` (as actually reported, distinct from the selected seal lane) and
`usage` (the four reported billed token counts). Missing fields remain absent when an old summary is
decoded and re-encoded. `tokens` remains the compacted context/output size used by compaction; consumers
must not substitute it for billed input/cache usage.

A picture that is drawn reads as `Block::Image { media, data, revised_prompt }`, the image as base64 as the
provider sent it. The model node keeps it before it says it: it puts the image as files chunk blobs (1 MiB,
kind `chunk`) and says `Block::Kept { media, chunks, size, revised_prompt }`, `chunks` their sha256 ids in
hex, so a reply harness reads names the image and never carries it. One the provider did not draw is
`Block::Undrawn { class, message }`. None of the three goes back to a provider.
