use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use serde_json::{Value, json};

use model_adapter_trait::{Entry, Plan, Way};

use super::{Key, Signed, Tokens, code_of, exchange_body, granted, keyed};
use crate::accounts::Auth;
use crate::adapters_here::way;

const NOW_MS: u64 = 1_800_000_000_000;

fn id_token(claims: Value) -> String {
    let part = |value: Value| URL_SAFE_NO_PAD.encode(value.to_string());
    format!(
        "{}.{}.signature",
        part(json!({"alg": "RS256"})),
        part(claims)
    )
}

fn tokens(id_token: Option<String>) -> Tokens {
    Tokens {
        access_token: "access".to_owned(),
        refresh_token: Some("refresh".to_owned()),
        expires_in: Some(60),
        id_token,
    }
}

fn given<'a>(key: &'a str, blanks: &'a [(String, String)]) -> Key<'a> {
    Key {
        name: "work".to_owned(),
        key,
        blanks,
    }
}

fn planned(way: &Way) -> &Plan {
    let Entry::Plan(plan) = &way.entry else {
        panic!("{} is no plan", way.id);
    };
    plan
}

#[test]
fn a_key_is_sent_in_the_header_its_way_names() {
    let keyed = |provider: &str, id: &str, key: &str| {
        keyed(provider, &way(provider, id), given(key, &[])).unwrap()
    };
    let anthropic = keyed("anthropic", "anthropic-key", " sk-ant \n");
    assert_eq!(anthropic.key(), ("anthropic".to_owned(), "work".to_owned()));
    assert_eq!(anthropic.base, "https://api.anthropic.com");
    assert_eq!(
        anthropic.auth,
        Auth::Key {
            header: "x-api-key".to_owned(),
            value: "sk-ant".to_owned()
        }
    );
    let openai = keyed("openai", "openai-key", "sk-oai");
    assert_eq!(openai.base, "https://api.openai.com/v1");
    assert_eq!(
        openai.auth,
        Auth::Key {
            header: "authorization".to_owned(),
            value: "Bearer sk-oai".to_owned()
        }
    );
    let google = keyed("google", "gemini-key", "AIza");
    assert_eq!(
        google.auth,
        Auth::Key {
            header: "x-goog-api-key".to_owned(),
            value: "AIza".to_owned()
        }
    );
}

#[test]
fn a_key_is_refused_for_a_sign_in_or_when_empty() {
    let named = |id: &str, key: &str| keyed("anthropic", &way("anthropic", id), given(key, &[]));
    assert!(named("claude", "sk").is_err());
    assert!(named("anthropic-key", "  ").is_err());
}

#[test]
fn a_key_goes_to_the_address_its_giver_filled_and_to_none_left_blank() {
    let azure = way("azure", "azure-key");
    let filled = |resource: &str| {
        let blanks = [("resource".to_owned(), resource.to_owned())];
        keyed("azure", &azure, given("sk", &blanks))
    };
    assert_eq!(
        filled("contoso-east").unwrap().base,
        "https://contoso-east.openai.azure.com/openai/v1"
    );
    assert!(filled("evil.example/").is_err());
    assert!(keyed("azure", &azure, given("sk", &[])).is_err());
}

#[test]
fn a_code_is_traded_with_its_verifier_in_the_body_its_plan_asks() {
    let claude = way("anthropic", "claude");
    let claude = planned(&claude);
    let (kind, body) = exchange_body(claude, "the-code", "the-state", "the-verifier");
    assert_eq!(kind, "application/json");
    let body: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(body["grant_type"], "authorization_code");
    assert_eq!(body["code"], "the-code");
    assert_eq!(body["state"], "the-state");
    assert_eq!(body["code_verifier"], "the-verifier");
    assert_eq!(body["redirect_uri"], claude.redirect_uri);
    let chatgpt = way("openai", "chatgpt");
    let chatgpt = planned(&chatgpt);
    let (kind, body) = exchange_body(chatgpt, "a b", "s", "v");
    assert_eq!(kind, "application/x-www-form-urlencoded");
    let body = String::from_utf8(body).unwrap();
    assert!(body.contains("code=a%20b"), "{body}");
}

#[test]
fn a_chatgpt_grant_carries_the_account_its_id_token_names_and_needs_a_refresh_token() {
    let way = &way("openai", "chatgpt");
    let plan = planned(way);
    let claims = json!({"https://api.openai.com/auth": {"chatgpt_account_id": "acct-9"}});
    let signed = || Signed {
        provider: "openai",
        way,
        plan,
        name: "plan".to_owned(),
    };
    let account = granted(signed(), tokens(Some(id_token(claims))), NOW_MS).unwrap();
    assert_eq!(account.base, "https://chatgpt.com/backend-api/codex");
    assert_eq!(
        account.headers,
        [("chatgpt-account-id".to_owned(), "acct-9".to_owned())]
    );
    let Auth::Grant(grant) = &account.auth else {
        panic!("a sign-in makes a grant: {:?}", account.auth);
    };
    assert_eq!(grant.token_url, plan.token_url);
    assert_eq!(grant.expires_at, NOW_MS + 60_000);
    assert_eq!(grant.header, "authorization");
    assert_eq!(grant.prefix, "Bearer ");
    let mut unrefreshed = tokens(Some(id_token(json!({}))));
    unrefreshed.refresh_token = None;
    assert!(granted(signed(), unrefreshed, NOW_MS).is_err());
}

#[test]
fn the_returned_address_or_pasted_code_gives_its_code_only_for_this_sign_in() {
    let back = "http://localhost:1455/auth/callback";
    let came = code_of(&format!("{back}?code=c0de&state=s1"), "s1");
    assert_eq!(came, Ok("c0de".to_owned()));
    assert_eq!(code_of("c0de#s1", "s1"), Ok("c0de".to_owned()));
    assert_eq!(code_of("c0de", "s1"), Ok("c0de".to_owned()));
    let other = code_of(&format!("{back}?code=c0de&state=s2"), "s1");
    assert!(other.is_err(), "a code of another sign-in");
    assert!(code_of("   ", "s1").is_err());
}
