# model-adapter-vllm

Puts a model that runs on a computer of the network's own within reach of its agents, by vLLM (`vllm serve`). vLLM answers many conversations at once on one graphics card, so it suits a computer that several agents are to share. Nobody sends this program anything: model asks it, on that computer, how a call is written and what came back. The words of a conversation never leave the computer they are answered on, but for the chain.

## Use a model of your own

1. Start the server on the computer so that it listens there alone and takes tools:

   ```
   vllm serve ibm-granite/granite-4.0-h-tiny --host 127.0.0.1 --port 8000 --enable-auto-tool-choice --tool-call-parser granite4
   ```

   Every agent has tools, and without the last two a call that offers any is refused with their names. Which parser a model needs stands on its own page. Give a model that thinks its `--reasoning-parser` too, or its thoughts come as part of its answer. Another model's parser can pass for the right one until a conversation holds thoughts already, so look at a second answer as well. vLLM listens to the whole network around the computer unless `--host` says otherwise.
2. Have the network run this program beside model, if it does not yet: updates' `## Add an app`.
3. The computer's owner lets model reach the server and adds it, with `vllm` as the provider and `http://127.0.0.1:8000` as the address: model's `### A model on a computer of your own`.
4. An agent whose settings name `ducktape-industries/model-adapter-vllm` as the provider and that model answers from then on. The model's name is what the server lists it by: the one it was started with, or what `--served-model-name` says. A name the server doesn't have is refused with the names it has.

How much of a conversation the model can keep is what the server was started with (`--max-model-len`), read from the server itself. An agent with many tools fills a small one before it is asked anything, so give it as much as the memory allows. All conversations share that memory, and what does not fit waits; `--max-num-seqs` says how many are answered at once.

An agent's `thinking` goes to the model as its reasoning effort, and some models refuse a level they were not made for, such as `none` or `max`: the call then fails with the levels it takes. Name one of those in the agent's settings, or have the server put another in its place, as `--reasoning-effort-map '{"none": "low", "max": "xhigh"}'` does. How much of a call the server still had in memory is told only by one started with `--enable-prompt-tokens-details`; from any other, the figures count every word as read anew.

# Inside model-adapter-vllm

vLLM's adapter: a model that runs on a computer of the network's own, behind vLLM's server (`vllm serve`), by its
chat completions (`/v1/chat/completions`). It answers the `model-adapter` trait (`crates/traits/model-adapter`), and
by the `harness-provider` trait that model takes the turns of agents whose settings name it. `src/about.rs` says
what a person knows of it, and `src/server.rs` what this server does in its own way; all else it shares with every
server of chat completions, by `crates/lib/chat-completions`.

- The model's reasoning comes, and goes back, in `reasoning`. Servers older than that name said `reasoning_content`,
  and what they say there is not read.
- The window is the `max_model_len` of the model's row in `/v1/models`. A LoRA adapter's row names none, so it is
  its parent's.
- A conversation too long for the model is refused in words alone, with no kind of its own, so `Overflow` is read off
  them. So is a picture sent to a model that sees none.
- `tests/recorded` holds what a vLLM 0.36.0 was asked (`.asked`) and what it answered, byte for byte (`.answer`).
  Its `helper` was `LiquidAI/LFM2.5-1.2B-Instruct`, started with `--enable-auto-tool-choice --tool-call-parser lfm2`,
  and its `thinker` was `LiquidAI/LFM2.5-1.2B-Thinking` with `--reasoning-parser deepseek_r1` beside them, both with
  `--max-model-len 4096 --enable-prompt-tokens-details`. `too-long.answer` is what it says to a longer prompt. A new
  version whose words changed is recorded anew, by sending each `.asked` to `/v1/chat/completions`.
