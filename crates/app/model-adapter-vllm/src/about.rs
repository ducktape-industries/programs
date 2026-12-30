//! vLLM as a person knows it: a server they run themselves, so whoever adds it says where it answers.
use abi::open::Open;
use chat_completions::Server;
use model_adapter_trait::{About, Entry, Seals, Way};

use crate::server::Vllm;

pub(crate) fn about() -> About {
    let server = Way {
        id: "vllm-server".to_owned(),
        brand: Vllm::NAME.to_owned(),
        base: None,
        entry: Entry::Nothing,
    };
    About {
        provider: Vllm::PROVIDER.to_owned(),
        name: Vllm::NAME.to_owned(),
        product: Vllm::NAME.to_owned(),
        ways: vec![Open::of(&server)],
        naming: None,
        seals: Seals::Nobody,
        draws_with: None,
        remembers: None,
    }
}
