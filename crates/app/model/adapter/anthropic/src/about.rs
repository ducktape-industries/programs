//! Anthropic as a person knows it: a Claude plan they sign in to, or a key they paste.
use abi::open::{Later, Open};
use model_adapter_trait::{About, Entry, Keyed, Naming, Plan, Seals, Way};

const BASE: &str = "https://api.anthropic.com";
const HOUR: u64 = 60 * 60 * 1000;

fn owned<const N: usize>(words: [&str; N]) -> Vec<String> {
    words.map(str::to_owned).to_vec()
}

fn pairs<const N: usize>(pairs: [(&str, &str); N]) -> Vec<(String, String)> {
    pairs
        .map(|(name, value)| (name.to_owned(), value.to_owned()))
        .to_vec()
}

fn claude() -> Plan {
    Plan {
        authorize_url: "https://claude.ai/oauth/authorize".to_owned(),
        token_url: "https://platform.claude.com/v1/oauth/token".to_owned(),
        client_id: "9d1c250a-e61b-44d9-88ed-5944d1962f5e".to_owned(),
        scopes: owned(["user:profile", "user:inference"]),
        redirect_uri: "https://platform.claude.com/oauth/code/callback".to_owned(),
        form: false,
        params: pairs([("code", "true")]),
        headers: pairs([("anthropic-beta", "oauth-2025-04-20")]),
        claims: Vec::new(),
    }
}

fn way(id: &str, entry: Entry) -> Open<Way> {
    Open::of(&Way {
        id: id.to_owned(),
        brand: "Claude".to_owned(),
        base: Some(BASE.to_owned()),
        entry,
        terms: Later::default(),
    })
}

pub(crate) fn about() -> About {
    let key = Keyed {
        header: "x-api-key".to_owned(),
        prefix: String::new(),
    };
    About {
        provider: anthropic_messages::PROVIDER.to_owned(),
        name: "Anthropic".to_owned(),
        product: "Claude".to_owned(),
        ways: vec![
            way("claude", Entry::Plan(claude())),
            way("anthropic-key", Entry::Key(key)),
        ],
        naming: Some(Naming {
            prefix: "claude".to_owned(),
            families: owned(["Opus", "Fable", "Haiku"]),
            family_last: false,
            dated: true,
        }),
        seals: Seals::Model,
        draws_with: None,
        remembers: Some(HOUR),
    }
}
