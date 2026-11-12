use super::*;

#[test]
fn continuation_defaults_to_sync_and_async_survives_prompt_rewrites() {
    let plain = PromptConfig::parse(SCOUT.as_bytes()).unwrap();
    assert_eq!(plain.tool_continuation, ToolContinuation::Sync);
    assert!(!plain.write().contains("tool_continuation"));
    let named = SCOUT.replacen("+++\n", "+++\ntool_continuation = \"sync\"\n", 1);
    assert_eq!(PromptConfig::parse(named.as_bytes()), Ok(plain.clone()));
    let detached = PromptConfig {
        tool_continuation: ToolContinuation::Async,
        ..plain.clone()
    };
    let file = detached.write();
    assert_eq!(PromptConfig::parse(file.as_bytes()), Ok(detached.clone()));
    assert_eq!(
        borsh::to_vec(&detached.config).unwrap(),
        borsh::to_vec(&plain.config).unwrap()
    );
    let front = with_front(file.as_bytes(), &detached.config, "another").unwrap();
    let body = with_body(front.as_bytes(), "New body").unwrap();
    assert_eq!(
        PromptConfig::parse(body.as_bytes())
            .unwrap()
            .tool_continuation,
        ToolContinuation::Async
    );
    for value in ["\"unknown\"", "true", "1"] {
        let file = SCOUT.replacen("+++\n", &format!("+++\ntool_continuation = {value}\n"), 1);
        assert!(matches!(
            PromptConfig::parse(file.as_bytes()),
            Err(Malformed::FrontMatter(_))
        ));
    }
}
