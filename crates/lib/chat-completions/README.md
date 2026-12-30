# chat-completions

An adapter for a server that speaks OpenAI's chat completions (`/v1/chat/completions`), less what is such a
server's own. An adapter of one names itself (`About`), implements `Server`, and hands `write`, `hear` and `read` on
to this crate, as `crates/app/model-adapter-llamacpp` and `crates/app/model-adapter-vllm` do.

- A model given tools is never kept from thinking: `reasoning_effort: none` is sent only where there are
  none. One kept from it called 4 of 24 tools right, and 24 of 24 where it thought.
- Its reasoning goes back as words to the model that wrote it, in the field the server says it in.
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
