use model_wire::adapt::Provider;
use model_wire::sign_in::{self, Entry, OFFERINGS};

#[test]
fn every_way_is_found_by_its_provider_and_id_and_ids_are_unique() {
    let mut ids = Vec::new();
    let mut products = Vec::new();
    for offering in OFFERINGS {
        products.push(offering.product);
        let word = offering.provider.word();
        assert_eq!(sign_in::offering(word), Some(offering));
        for way in offering.ways {
            assert_eq!(sign_in::way(word, way.id), Some(way));
            assert_eq!(
                Provider::serving(way.base),
                Some(offering.provider),
                "{}",
                way.base
            );
            ids.push(way.id);
        }
    }
    let count = ids.len();
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), count, "a way id is used twice");
    assert_eq!(products, ["Claude", "ChatGPT", "Gemini"]);
    assert_eq!(sign_in::way("anthropic", "gemini-key"), None);
}

#[test]
fn each_provider_signs_in_again_with_its_plan() {
    let plan = |provider: &str| sign_in::offering(provider)?.plan().map(|way| way.id);
    assert_eq!(plan("anthropic"), Some("claude"));
    assert_eq!(plan("openai"), Some("chatgpt"));
    assert_eq!(plan("google"), Some("google-ai-ultra"));
}

#[test]
fn the_hosts_an_account_may_call_are_the_catalogs() {
    assert_eq!(
        Provider::hosts(),
        [
            "api.anthropic.com",
            "chatgpt.com",
            "api.openai.com",
            "generativelanguage.googleapis.com"
        ]
    );
    assert_eq!(Provider::serving("https://example.com/v1"), None);
}

#[test]
fn a_verifier_is_challenged_as_rfc_7636_says() {
    assert_eq!(
        sign_in::challenge("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"),
        "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
    );
}

#[test]
fn an_authorize_address_carries_the_plans_client_and_the_sign_ins_own_values() {
    let Some(way) = sign_in::way("google", "google-ai-ultra") else {
        panic!("google offers its plan");
    };
    let Entry::Plan(plan) = &way.entry else {
        panic!("the Ultra way is a plan");
    };
    let url = plan.authorize("chal", "st/ate", "no nce");
    assert!(url.starts_with("https://accounts.google.com/o/oauth2/v2/auth?response_type=code&"));
    assert!(
        url.contains("&code_challenge=chal&code_challenge_method=S256&"),
        "{url}"
    );
    assert!(url.contains("&state=st%2Fate"), "{url}");
    assert!(url.contains("&nonce=no%20nce"), "{url}");
    assert!(
        url.contains("redirect_uri=http%3A%2F%2F127.0.0.1%3A1457%2Foauth2callback"),
        "{url}"
    );
    assert!(plan.comes_back_here());
    let Some(claude) = sign_in::way("anthropic", "claude") else {
        panic!("anthropic offers its plan");
    };
    let Entry::Plan(claude) = &claude.entry else {
        panic!("the Claude way is a plan");
    };
    let url = claude.authorize("c", "s", "n");
    assert!(!url.contains("nonce="), "{url}");
    assert!(url.ends_with("&code=true"), "{url}");
    assert!(!claude.comes_back_here());
}

#[test]
fn a_returned_address_or_a_pasted_code_gives_its_code_and_state() {
    let back = "http://127.0.0.1:1457/oauth2callback?state=s%2F1&code=4%2F0Ab&scope=email";
    assert_eq!(
        sign_in::returned(back),
        ("4/0Ab".to_owned(), Some("s/1".to_owned()))
    );
    assert_eq!(
        sign_in::returned(" abc#xyz \n"),
        ("abc".to_owned(), Some("xyz".to_owned()))
    );
    assert_eq!(sign_in::returned("abc"), ("abc".to_owned(), None));
}
