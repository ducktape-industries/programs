use super::*;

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
