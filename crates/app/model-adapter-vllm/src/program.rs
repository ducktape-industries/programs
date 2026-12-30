//! vLLM's adapter as a program: what each question of the `model-adapter` trait is to such a server is
//! `chat-completions`'s to say, but for what stands in `server`.
use model_adapter_trait::{
    About, Account, Adapter, Answer, Ask, Failure, Heard, Piece, Request, Said, Told,
};

use crate::PROGRAM;
use crate::server::Vllm;

pub struct ModelAdapterVllm;

model_adapter_trait::program!(
    ModelAdapterVllm,
    PROGRAM,
    "Lets the network's agents use a model that runs on a computer of yours, by vLLM (vllm serve), which answers many conversations at once on one graphics card: it puts what model asks into that server's own words and reads the answer back. It keeps nothing and sends nothing itself: model asks it on the computer that holds the account. Add it to a network that runs model; start the server so that it takes tools, as the guide's ## Use a model of your own has it; then the owner of the computer it runs on lets model reach servers inside it (halo's loopback) and adds the server with model's op Join, by the address it answers at there, like http://127.0.0.1:8000."
);

impl Adapter for ModelAdapterVllm {
    fn about() -> About {
        crate::about::about()
    }

    fn write(ask: Ask, _account: Account, request: Request) -> Result<Said, Failure> {
        chat_completions::write::<Vllm>(ask, request)
    }

    fn hear(piece: Piece) -> Heard {
        chat_completions::hear::<Vllm>(piece)
    }

    fn read(answer: Answer) -> Told {
        chat_completions::read::<Vllm>(answer)
    }
}
