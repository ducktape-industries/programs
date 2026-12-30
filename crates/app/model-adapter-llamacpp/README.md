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
of agents whose settings name it: `src/about.rs` says what a person knows of it, and `src/server.rs` what this
server does in its own way: the field its model's reasoning comes in, where it says the window, and which of its
refusals harness can do something about. All else it shares with every server of chat completions, by
`crates/lib/chat-completions`.

Whoever adds an account says where the server answers, like `http://127.0.0.1:8080`. That address is read on
the computer the account is on, so model has to run there and be let reach servers inside it (halo's
`loopback`, which its owner gives).

- The server answers a call for any model name with the one it runs, so `Ask::Model` reads `/v1/models` and
  says so where the name asked is not there. The window is the `n_ctx` it was started with.
- Its reasoning comes, and goes back, in `reasoning_content`, as words to the model that wrote it (`Seals::Nobody`):
  the server seals nothing.
