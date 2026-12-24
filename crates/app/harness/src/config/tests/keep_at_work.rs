use super::*;

#[test]
fn keep_at_work_defaults_to_none_and_survives_prompt_rewrites() {
    let plain = PromptConfig::parse(SCOUT.as_bytes()).unwrap();
    assert_eq!(plain.keep_at_work, None);
    assert!(!plain.write().contains(KEEP_AT_WORK));
    let keeping = PromptConfig {
        keep_at_work: Some(20),
        ..plain.clone()
    };
    let file = keeping.write();
    assert!(file.contains("keep_at_work = 20\n"), "{file}");
    assert_eq!(PromptConfig::parse(file.as_bytes()), Ok(keeping.clone()));
    let front = with_front(file.as_bytes(), &keeping.config, "another").unwrap();
    let body = with_body(front.as_bytes(), "New body").unwrap();
    let parsed = PromptConfig::parse(body.as_bytes()).unwrap();
    assert_eq!(parsed.keep_at_work, Some(20));
}

#[test]
fn keep_at_work_takes_a_number_alone() {
    let words = SCOUT.replacen("+++\n", "+++\nkeep_at_work = \"many\"\n", 1);
    let refused = PromptConfig::parse(words.as_bytes());
    assert!(
        matches!(refused, Err(Malformed::FrontMatter(_))),
        "{refused:?}"
    );
}
