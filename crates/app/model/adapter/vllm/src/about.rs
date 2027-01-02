//! vLLM as a person knows it: a server they run themselves, so whoever adds it says where it answers.
use abi::open::{Later, Open};
use chat_completions::{Reasoning, Server};
use model_adapter_trait::{About, Entry, Seals, Way};

pub(crate) const SERVER: Server = Server::own("vllm", "vLLM", |_| Reasoning::Sent("reasoning"));

pub(crate) fn about() -> About {
    let server = Way {
        id: "vllm-server".to_owned(),
        brand: SERVER.name.to_owned(),
        base: None,
        entry: Entry::Nothing,
        terms: Later::default(),
    };
    About {
        provider: SERVER.provider.to_owned(),
        name: SERVER.name.to_owned(),
        product: SERVER.name.to_owned(),
        ways: vec![Open::of(&server)],
        naming: None,
        seals: Seals::Nobody,
        draws_with: None,
        remembers: None,
    }
}
