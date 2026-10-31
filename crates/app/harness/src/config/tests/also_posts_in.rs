use super::*;

#[test]
fn also_posts_in_defaults_to_none_and_survives_prompt_rewrites() {
    let plain = PromptConfig::parse(SCOUT.as_bytes()).unwrap();
    assert!(plain.also_posts_in.is_empty());
    assert!(!plain.write().contains("also_posts_in"));
    let posting = PromptConfig {
        also_posts_in: vec!["release".into(), "ops".into()],
        ..plain.clone()
    };
    let file = posting.write();
    assert!(file.contains("also_posts_in = "), "{file}");
    assert_eq!(PromptConfig::parse(file.as_bytes()), Ok(posting.clone()));
    let front = with_front(file.as_bytes(), &posting.config, "another").unwrap();
    let body = with_body(front.as_bytes(), "New body").unwrap();
    let parsed = PromptConfig::parse(body.as_bytes()).unwrap();
    assert_eq!(parsed.also_posts_in, posting.also_posts_in);
}
