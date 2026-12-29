//! llama.cpp as a person knows it: a server they run themselves, so whoever adds it says where it answers.
use abi::open::Open;
use model_adapter_trait::{About, Entry, Seals, Way};

pub(crate) fn about() -> About {
    let server = Way {
        id: "llamacpp-server".to_owned(),
        brand: "llama.cpp".to_owned(),
        base: None,
        entry: Entry::Nothing,
    };
    About {
        provider: crate::wire::PROVIDER.to_owned(),
        name: "llama.cpp".to_owned(),
        product: "llama.cpp".to_owned(),
        ways: vec![Open::of(&server)],
        naming: None,
        seals: Seals::Nobody,
        draws_with: None,
        remembers: None,
    }
}
