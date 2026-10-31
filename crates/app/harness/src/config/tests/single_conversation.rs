use super::*;

#[test]
fn single_conversation_defaults_to_false_and_survives_prompt_rewrites() {
    let plain = PromptConfig::parse(SCOUT.as_bytes()).unwrap();
    assert!(!plain.config.single_conversation);
    assert!(!plain.write().contains("single_conversation"));
    let single = PromptConfig {
        config: Config {
            single_conversation: true,
            ..plain.config.clone()
        },
        ..plain.clone()
    };
    let file = single.write();
    assert!(file.contains("single_conversation = true\n"), "{file}");
    assert_eq!(PromptConfig::parse(file.as_bytes()), Ok(single.clone()));
    let front = with_front(file.as_bytes(), &plain.config, "another").unwrap();
    let body = with_body(front.as_bytes(), "New body").unwrap();
    let parsed = PromptConfig::parse(body.as_bytes()).unwrap();
    assert!(parsed.config.single_conversation);
}
