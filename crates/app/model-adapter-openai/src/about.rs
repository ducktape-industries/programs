//! OpenAI as a person knows it: a ChatGPT plan they sign in to, or a key they paste.
use abi::open::{Later, Open};
use model_adapter_trait::{About, Entry, Keyed, Naming, Plan, Seals, Way};

const HALF_AN_HOUR: u64 = 30 * 60 * 1000;

fn owned<const N: usize>(words: [&str; N]) -> Vec<String> {
    words.map(str::to_owned).to_vec()
}

fn pairs<const N: usize>(pairs: [(&str, &str); N]) -> Vec<(String, String)> {
    pairs
        .map(|(name, value)| (name.to_owned(), value.to_owned()))
        .to_vec()
}

fn chatgpt() -> Plan {
    let account = "/https:~1~1api.openai.com~1auth/chatgpt_account_id";
    Plan {
        authorize_url: "https://auth.openai.com/oauth/authorize".to_owned(),
        token_url: "https://auth.openai.com/oauth/token".to_owned(),
        client_id: "app_EMoamEEZ73f0CkXaXp7hrann".to_owned(),
        scopes: owned(["openid", "profile", "email", "offline_access"]),
        redirect_uri: "http://localhost:1455/auth/callback".to_owned(),
        form: true,
        params: pairs([
            ("id_token_add_organizations", "true"),
            ("codex_cli_simplified_flow", "true"),
            ("originator", "codex_cli_rs"),
        ]),
        headers: Vec::new(),
        claims: pairs([("chatgpt-account-id", account)]),
    }
}

fn way(id: &str, brand: &str, base: &str, entry: Entry) -> Open<Way> {
    Open::of(&Way {
        id: id.to_owned(),
        brand: brand.to_owned(),
        base: Some(base.to_owned()),
        entry,
        terms: Later::default(),
    })
}

pub(crate) fn about() -> About {
    let plan = Entry::Plan(chatgpt());
    let key = Entry::Key(Keyed {
        header: "authorization".to_owned(),
        prefix: "Bearer ".to_owned(),
    });
    About {
        provider: openai_responses::PROVIDER.to_owned(),
        name: "OpenAI".to_owned(),
        product: "ChatGPT".to_owned(),
        ways: vec![
            way(
                "chatgpt",
                "ChatGPT",
                "https://chatgpt.com/backend-api/codex",
                plan,
            ),
            way("openai-key", "OpenAI", "https://api.openai.com/v1", key),
        ],
        naming: Some(Naming {
            prefix: "gpt".to_owned(),
            families: owned(["Astra", "Sol", "Terra", "Luna"]),
            family_last: true,
            dated: false,
        }),
        seals: Seals::Account,
        draws_with: Some(openai_responses::DEFAULT_IMAGE_MODEL.to_owned()),
        remembers: Some(HALF_AN_HOUR),
    }
}
