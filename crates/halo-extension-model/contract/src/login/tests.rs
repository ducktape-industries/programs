use super::*;

fn account(number: u64) -> Registered {
    Registered {
        provider: "anthropic".to_owned(),
        name: "claude-18-1".to_owned(),
        number: Some(number),
    }
}

fn drawn() -> Drawn {
    Drawn {
        key: [1; 32],
        nonce: [2; 24],
        ephemeral: [3; 32],
    }
}

#[test]
fn a_login_name_sealed_to_a_one_time_key_opens_for_its_registration_and_asker_alone() {
    let secret = [9u8; 32];
    let to = seal::device_public(&secret);
    let sealed = sealed(&to, &account(7), 18, "person@example.com", &drawn()).unwrap();
    assert_eq!(
        opened(&secret, &account(7), 18, &sealed),
        Ok("person@example.com".to_owned())
    );
    assert!(opened(&secret, &account(8), 18, &sealed).is_err());
    assert!(opened(&secret, &account(7), 16, &sealed).is_err());
    assert!(opened(&[8; 32], &account(7), 18, &sealed).is_err());
}

#[test]
fn what_an_ask_signs_names_its_node_registration_and_reply_key() {
    let signs = signed(b"node", &account(7), &[5; 32]);
    assert_ne!(signs, signed(b"edon", &account(7), &[5; 32]));
    assert_ne!(signs, signed(b"node", &account(8), &[5; 32]));
    assert_ne!(signs, signed(b"node", &account(7), &[6; 32]));
}

#[test]
fn the_lane_is_named_under_whatever_name_model_runs_as() {
    assert_eq!(lane("model"), "model/login");
    assert_eq!(lane("owner/model"), "owner/model/login");
}

#[test]
fn a_claude_login_is_named_by_its_profiles_account_email() {
    let answered =
        br#"{"account":{"uuid":"u","email":"a@example.com"},"organization":{"name":"o"}}"#;
    assert_eq!(
        named(Source::ClaudeLogin, 200, answered),
        Ok("a@example.com".to_owned())
    );
    assert_eq!(
        address(Source::ClaudeLogin),
        "https://api.anthropic.com/api/oauth/profile"
    );
}

#[test]
fn a_chatgpt_login_is_named_by_the_email_its_usage_answer_carries() {
    let answered = br#"{"email":"b@example.com","plan_type":"plus","rate_limit":null}"#;
    assert_eq!(
        named(Source::ChatGptLogin, 200, answered),
        Ok("b@example.com".to_owned())
    );
    assert_eq!(
        address(Source::ChatGptLogin),
        Source::ChatGptLogin.address()
    );
}

#[test]
fn a_google_plan_login_is_named_by_the_email_googles_userinfo_answers() {
    let answered = br#"{"sub":"1","email":"c@gmail.com","email_verified":true}"#;
    assert_eq!(
        named(Source::GoogleLogin, 200, answered),
        Ok("c@gmail.com".to_owned())
    );
    assert_eq!(
        address(Source::GoogleLogin),
        "https://openidconnect.googleapis.com/v1/userinfo"
    );
}

#[test]
fn an_answer_that_carries_no_email_names_no_login() {
    let unnamed = |source, status, answered: &[u8]| named(source, status, answered).unwrap_err();
    let no_email = "named no email for this login";
    let plan_only = br#"{"plan_type":"plus","rate_limit":null}"#;
    assert!(unnamed(Source::ChatGptLogin, 200, plan_only).ends_with(no_email));
    let empty = br#"{"account":{"email":""}}"#;
    assert!(unnamed(Source::ClaudeLogin, 200, empty).ends_with(no_email));
    let refused = br#"{"account":{"email":"a@example.com"}}"#;
    assert!(unnamed(Source::ClaudeLogin, 403, refused).ends_with("answered 403"));
    assert!(unnamed(Source::ClaudeLogin, 200, b"<html>").contains("answered no JSON"));
}
