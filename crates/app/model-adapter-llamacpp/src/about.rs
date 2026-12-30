//! llama.cpp as a person knows it: a server they run themselves, so whoever adds it says where it answers.
use abi::open::Open;
use chat_completions::Server;
use model_adapter_trait::{About, Entry, Seals, Way};

use crate::server::LlamaCpp;

pub(crate) fn about() -> About {
    let server = Way {
        id: "llamacpp-server".to_owned(),
        brand: LlamaCpp::NAME.to_owned(),
        base: None,
        entry: Entry::Nothing,
    };
    About {
        provider: LlamaCpp::PROVIDER.to_owned(),
        name: LlamaCpp::NAME.to_owned(),
        product: LlamaCpp::NAME.to_owned(),
        ways: vec![Open::of(&server)],
        naming: None,
        seals: Seals::Nobody,
        draws_with: None,
        remembers: None,
    }
}
