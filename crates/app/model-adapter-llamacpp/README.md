# model-adapter-llamacpp

Puts a model that runs on a computer of the network's own within reach of its agents, by llama.cpp's server (`llama-server`). Nobody sends it anything: model asks it, on that computer, how a call is written and what came back. The words of a conversation never leave the computer they are answered on, but for the chain.

## Use a model of your own

1. Start the server on the computer, and note the address it says it listens at, such as `http://127.0.0.1:8080`, and the name of the model it runs.
2. Have the network run this program beside model, if it does not yet: updates' `## Add an app`.
3. The computer's owner lets model reach the server and adds it, with `llamacpp` as the provider: model's `### A model on a computer of your own`.
4. An agent whose settings name `ducktape-industries/model-adapter-llamacpp` as the provider and that model answers from then on. A name the server doesn't have is refused with the names it has.

How much of a conversation the model can keep is what the server was started with (`--ctx-size`), read from the server itself. An agent with many tools fills a small one before it is asked anything, so give it as much as the memory allows. One server answers a few calls at once (`--parallel`) and has the rest wait, so where one agent is to have it to itself, its owner says so at halo.

# Inside model-adapter-llamacpp

llama.cpp's adapter: a model that runs on a computer of the network's own, behind llama.cpp's server
(`llama-server`), by its chat completions (`/v1/chat/completions`). It answers the `model-adapter`
trait (`crates/traits/model-adapter`), and by the `harness-provider` trait that model takes the turns
of agents whose settings name it: `src/about.rs` says what a person knows of it, `src/program.rs` which
call each question is, and `src/wire.rs` holds the words.

Whoever adds an account says where the server answers, like `http://127.0.0.1:8080`. That address is read on
the computer the account is on, so model has to run there and be let reach servers inside it (halo's
`loopback`, which its owner gives).

- The server answers a call for any model name with the one it runs, so `Ask::Model` reads `/v1/models` and
  says so where the name asked is not there. The window is the `n_ctx` it was started with.
- A model given tools is never kept from thinking: `reasoning_effort: none` is sent only where there are
  none. One kept from it called 4 of 24 tools right, and 24 of 24 where it thought.
- Its reasoning goes back as words to the model that wrote it (`Seals::Nobody`): the server seals nothing.
- A picture goes as an `image_url`. A model without eyes refuses it as one (`pictures`), and harness asks
  again with words in its place. A PDF always goes as words that say it can't be read.
- The server says why it stopped, then what it used, then `[DONE]`: the reply is made at the last.
- A summary is one more turn that asks for it, with no tools (model-adapter `summary`). It goes back as words
  told to the model, ahead of what was said since: a chat template such as Qwen's refuses a conversation in
  which nobody asks anything, and what follows a summary can be the results of tools alone.
