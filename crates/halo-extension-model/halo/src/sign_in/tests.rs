use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use serde_json::{Value, json};

use super::{Signed, Tokens, checked, code_of, exchange_body, granted, keyed, planned};
use crate::accounts::Auth;

const NOW_MS: u64 = 1_800_000_000_000;

fn id_token(claims: Value) -> String {
    let part = |value: Value| URL_SAFE_NO_PAD.encode(value.to_string());
    format!(
        "{}.{}.signature",
        part(json!({"alg": "RS256"})),
        part(claims)
    )
}

fn tokens(scope: Option<&str>, id_token: Option<String>) -> Tokens {
    Tokens {
        access_token: "access".to_owned(),
        refresh_token: Some("refresh".to_owned()),
        expires_in: Some(60),
        id_token,
        scope: scope.map(str::to_owned),
        token_type: Some("Bearer".to_owned()),
    }
}

fn google_id(nonce: &str) -> String {
    id_token(json!({
        "iss": "https://accounts.google.com",
        "aud": "1023131902207-qip7ip8p3hl0hi4cptjkv2dkigkt03om.apps.googleusercontent.com",
        "nonce": nonce,
        "exp": NOW_MS / 1000 + 600,
    }))
}

const QUOTA: &str = "https://www.googleapis.com/auth/generative-language.peruserquota";

#[test]
fn a_key_is_sent_in_the_header_its_way_names() {
    let anthropic = keyed(
        "anthropic",
        "anthropic-key",
        "work".to_owned(),
        " sk-ant \n",
    )
    .unwrap();
    assert_eq!(anthropic.base, "https://api.anthropic.com");
    assert_eq!(
        anthropic.auth,
        Auth::Key {
            header: "x-api-key".to_owned(),
            value: "sk-ant".to_owned()
        }
    );
    let openai = keyed("openai", "openai-key", "work".to_owned(), "sk-oai").unwrap();
    assert_eq!(openai.base, "https://api.openai.com/v1");
    assert_eq!(
        openai.auth,
        Auth::Key {
            header: "authorization".to_owned(),
            value: "Bearer sk-oai".to_owned()
        }
    );
    let google = keyed("google", "gemini-key", "work".to_owned(), "AIza").unwrap();
    assert_eq!(
        google.auth,
        Auth::Key {
            header: "x-goog-api-key".to_owned(),
            value: "AIza".to_owned()
        }
    );
}

#[test]
fn a_key_is_refused_for_a_sign_in_an_unknown_way_or_when_empty() {
    assert!(keyed("anthropic", "claude", "a".to_owned(), "sk").is_err());
    assert!(keyed("anthropic", "nowhere", "a".to_owned(), "sk").is_err());
    assert!(keyed("anthropic", "anthropic-key", "a".to_owned(), "  ").is_err());
    assert!(planned("openai", "openai-key").is_err());
}

#[test]
fn a_code_is_traded_with_its_verifier_in_the_body_its_plan_asks() {
    let (_, claude) = planned("anthropic", "claude").unwrap();
    let (kind, body) = exchange_body(claude, "the-code", "the-state", "the-verifier");
    assert_eq!(kind, "application/json");
    let body: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(body["grant_type"], "authorization_code");
    assert_eq!(body["code"], "the-code");
    assert_eq!(body["state"], "the-state");
    assert_eq!(body["code_verifier"], "the-verifier");
    assert_eq!(body["redirect_uri"], claude.redirect_uri);
    assert!(body.get("client_secret").is_none());
    let (_, ultra) = planned("google", "google-ai-ultra").unwrap();
    let (kind, body) = exchange_body(ultra, "a b", "s", "v");
    assert_eq!(kind, "application/x-www-form-urlencoded");
    let body = String::from_utf8(body).unwrap();
    assert!(body.contains("code=a%20b"), "{body}");
    assert!(body.contains("client_secret="), "{body}");
}

#[test]
fn an_ultra_sign_in_holds_only_when_its_quota_scope_and_id_token_are_this_sign_ins() {
    let (_, ultra) = planned("google", "google-ai-ultra").unwrap();
    let whole = tokens(Some(&format!("openid {QUOTA}")), Some(google_id("n1")));
    assert_eq!(checked(ultra, &whole, "n1", NOW_MS), Ok(()));
    let unscoped = tokens(Some("openid"), Some(google_id("n1")));
    assert!(checked(ultra, &unscoped, "n1", NOW_MS).is_err());
    let another = tokens(Some(QUOTA), Some(google_id("n2")));
    assert!(checked(ultra, &another, "n1", NOW_MS).is_err());
    let unnamed = tokens(Some(QUOTA), None);
    assert!(checked(ultra, &unnamed, "n1", NOW_MS).is_err());
    let mut bound = tokens(Some(QUOTA), Some(google_id("n1")));
    bound.token_type = Some("DPoP".to_owned());
    assert!(checked(ultra, &bound, "n1", NOW_MS).is_err());
}

#[test]
fn a_chatgpt_grant_carries_the_account_its_id_token_names_and_needs_a_refresh_token() {
    let (way, plan) = planned("openai", "chatgpt").unwrap();
    let claims = json!({"https://api.openai.com/auth": {"chatgpt_account_id": "acct-9"}});
    let signed = || Signed {
        provider: "openai",
        way,
        plan,
        name: "plan".to_owned(),
        proof: None,
    };
    let account = granted(signed(), tokens(None, Some(id_token(claims))), NOW_MS).unwrap();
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
    let mut unrefreshed = tokens(None, Some(id_token(json!({}))));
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
