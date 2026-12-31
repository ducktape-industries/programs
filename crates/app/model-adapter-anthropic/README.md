# model-adapter-anthropic

Puts Anthropic's models, Claude, within reach of the network's agents. Nobody sends it anything: model asks it, on the computer that holds an account, how a call to Anthropic is written and what came back.

## Use Claude on a network

1. Have the network run this program beside model, if it does not yet: updates' `## Add an app`.
2. Somebody with a Claude plan or an Anthropic API key adds it on their own screen: model's `## Adding an account`, with `anthropic` as the provider.
3. An agent whose settings name `ducktape-industries/model-adapter-anthropic` as the provider and a model of it answers from then on. harness's `list_models`, then `provider_models`, say which there are.

A new Claude model needs nothing here as long as it is asked as the others are. Where one is asked otherwise, a new version of this program brings it, and nothing else on the network changes.

# Inside model-adapter-anthropic

Anthropic's adapter: the Messages API under `https://api.anthropic.com`, by a Claude plan a person
signs in to or by an API key. It answers the `model-adapter` trait (`crates/traits/model-adapter`), and
by the `harness-provider` trait that model takes the turns of agents whose settings name it:
`src/about.rs` says what a person knows of the provider, `src/program.rs` which call each question is,
and `src/wire.rs` holds the words.

A login's requests open with the line that names the program it was given to (`wire::AGENT_IDENTITY`), and
a key's never do, whichever the prompt opened with. Its usage, and whose it is, are asked at two addresses
of the same server that take a login alone.

## Prompt cache

For both a turn and its summary, `wire::body` asks for up to four one-hour cache breakpoints:
the last tool, the last two nonblank system blocks and the end of the last message. The earlier
system mark lets another conversation reuse everything up to the last block, where harness puts
the conversation's own words. The later mark lets the same conversation reuse those too.

The words Anthropic itself gives a tool stand in the cached prefix too, and those of web search hold
today's date. So with web search on, the first request after midnight UTC reads nothing from the cache,
not even the tools, though harness sent the same header as before midnight; an agent without it goes on
reading its own (seen on 31 December 2026, task 3398). The request names only the tool's type and name,
and none of its [parameters](https://platform.claude.com/docs/en/agents-and-tools/tool-use/web-search-tool)
sets that date, so a conversation that can search is stored anew once a day.

## Thinking

A thinking level goes out as adaptive thinking at that effort. Unless a request says otherwise, a newer model
sends each of its thoughts sealed and empty, so every request that has a model think asks for the thinking in
words (`display: "summarized"`): a summary Anthropic writes of it, billed no differently and changing neither
the thinking nor what the prompt cache holds. The words of a thought begin only once the model is done with
it, and now and then one has none.

Every Claude from version 5 on thinks without being asked to (`wire::thinks_unasked`). So with no level, and
at `off`, those are asked for the words alone, with no effort named, and think just as they would have. To an
older one the same field would start thinking, or be refused, so it gets none.

## Tools

A model is told of a change to its tools right after the message it came with (a `system` message of
`tool_addition` and `tool_removal` blocks) from the version its family first took one
(`wire::takes_tool_changes`); an older one gets one list as it stands. A tool call's id is rewritten, the
same way in its result, only where Anthropic's pattern refuses it.

A user message answering a turn whose server tool the API deferred (a `server_tool_use` with no result in
its own message, which the API runs once that turn's calls are answered) holds only `tool_result` blocks,
as the Messages API requires there. Each result keeps what it carries, a failed result holding a note in
place of each image (it may hold only text); whatever else the message carries goes inside its last result,
which then holds the cache mark. `ImageGeneration` is left out of its requests: it has no image tool.

## Blank words

The Messages API refuses a whole ask over a text of only whitespace, a message that holds nothing or a
turn that ends in its thinking, and with it every later ask of the conversation that turn stands in. A
model writes such a turn itself when it thinks, writes a line break and stops. So `wire::text_block` makes
no block of a blank text, wherever it stands, and `wire::message_content` leaves out the thinking a message
would end in and writes `(nothing)` into one left with nothing. harness keeps the turn as the model said
it.

## Summaries

A summary is Anthropic's own compaction: its turn's request with `compaction` beside it, tools and cache
marks included, so it reads the conversation from the cache its turns wrote. The model may therefore call a
tool: the instructions end by asking it not to (Anthropic's own default says so itself), and a summary that
stopped at a tool call is `dropped`, so harness asks again. It is asked streamed, so that its connection
never sits silent. One that covers a tool change has no seal: Anthropic records the change in the block
(`tool_changes`), under its signature, and would put it over the `tools` sent beside it, so it goes back as
its words.

A summary's usage sums the complete iterations reported, since the aggregate leaves a compaction's own
iteration out, and takes the aggregate's counts where no complete iteration is. An incomplete compaction
iteration is unavailable, not an all-zero record.

## Refusals and limits

A 401 refuses the key or the login's access token. Model asks for a replacement token once, even before
expiry. A 403 that says the organization allows no OAuth login refuses the account itself. A 429 names in
`Failure.limit` the window whose unified status is `rejected`, else its representative claim, and its
`reset` is that window's own, else `retry-after`. An `invalid_request_error` that opens with the path of a
message (`messages.3.content`), or names the content filtering policy, turns the words down (`refused`).
Every window its headers and its usage tell of is kept, and one limit has one name wherever it is told, so
that what is read last of it replaces what was read before: `five_hour`, `seven_day`, the week of one model
(`seven_day_opus`), and any other under Anthropic's own name (`unified/1d`). The usage says one model's week
only in a row of its `limits`, by the model's display name, and a row is taken for what its `kind` says. The
headers say the week of the models whose overage is included as `7d_oi` (`seven_day_overage_included` as a
claim), without a model and only on such a model's answers; the usage's row and Anthropic's own client call
it Fable's, so here it is `seven_day_fable`.
