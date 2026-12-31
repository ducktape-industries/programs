# chat-completions

An adapter for a server that speaks OpenAI's chat completions (`/v1/chat/completions`). An adapter of one says how
that server is asked, as a `Server`, and hands `write`, `hear` and `read` on to it.
`crates/app/model-adapter-llamacpp` and `crates/app/model-adapter-vllm` do so for one server each, and
`crates/app/model-adapter-hosted` for every company whose service speaks this way.

What a server is told differs from one to the next, and one that is told a field it doesn't know may refuse the
call, so each difference stands in `Server`. What a server answers is read alike of them all, by every name there is
for a thing: that a field another server uses isn't there does no harm. So a server that says something in a new way
gets that way added to what `wire` reads, for everybody.

- A model given tools is never kept from thinking: `reasoning_effort: none` is sent only where there are
  none. One kept from it called 4 of 24 tools right, and 24 of 24 where it thought.
- Its reasoning goes back as words to the model that wrote it, in the field the server takes it in (`Reasoning`).
  To a service with models of many makers it goes only where a model refuses its own answer without it
  (`reasoning_where_needed`), since the service refuses a field it doesn't know.
- How hard to think goes in the words the server has for it (`says`). A service with models of many makers gets
  such a word only for those that take it wherever they are served (`effort_of_gpt_oss`): any other model refuses
  the whole call for it.
- A service's list names its models in no order that says which is good, so its adapter says how the names of its
  best line read (`first`), and the newest release of that line leads. An adapter so needs no change when the next
  one is out.
- A picture goes as an `image_url`. A model without eyes refuses it as one (`pictures`), and harness asks
  again with words in its place. A PDF always goes as words that say it can't be read.
- The server says why it stopped, then what it used, then `[DONE]`: the reply is made at the last. An answer it gave
  up on fails.
- harness runs a call of a tool as its block ends, and takes one block at a time. So a call ends where the next block
  opens, and the last one only where the server says the model finished (`stop`, `tool_calls`). One cut by its length,
  or by a server that gave up, never ends and is left out of the reply.
- A summary is one more turn that asks for it, with no tools (model-adapter `summary`). It goes back as words
  told to the model, ahead of what was said since: a chat template such as Qwen's refuses a conversation in
  which nobody asks anything, and what follows a summary can be the results of tools alone.
