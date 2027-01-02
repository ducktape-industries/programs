//! Google as a person knows it: a Gemini key they paste. It lets only its own programs use a plan.
use abi::open::{Later, Open};
use model_adapter_trait::{About, Entry, Keyed, Seals, Way};

pub(crate) fn about() -> About {
    let key = Keyed {
        header: "x-goog-api-key".to_owned(),
        prefix: String::new(),
    };
    let way = Way {
        id: "gemini-key".to_owned(),
        brand: "Gemini".to_owned(),
        base: Some("https://generativelanguage.googleapis.com/v1beta".to_owned()),
        entry: Entry::Key(key),
        terms: Later::default(),
    };
    About {
        provider: gemini_generate::PROVIDER.to_owned(),
        name: "Google".to_owned(),
        product: "Gemini".to_owned(),
        ways: vec![Open::of(&way)],
        naming: None,
        seals: Seals::Account,
        draws_with: Some(gemini_generate::DEFAULT_IMAGE_MODEL.to_owned()),
        remembers: None,
    }
}
