use super::*;

fn with(lines: &str) -> Result<PromptConfig, Malformed> {
    let file = SCOUT.replacen("+++\n", &format!("+++\n{lines}\n"), 1);
    PromptConfig::parse(file.as_bytes())
}

fn named(lines: &str) -> Option<Vec<String>> {
    with(lines).unwrap().pin.tools
}

#[test]
fn an_agent_has_every_tool_until_its_file_names_the_ones_it_has() {
    let plain = PromptConfig::parse(SCOUT.as_bytes()).unwrap();
    assert_eq!(plain.pin.named_tools(), None);
    assert!(!plain.write().contains(TOOLS));
    assert_eq!(named("tools = []"), Some(Vec::new()));
    let two = ["files_read".to_owned(), "post".to_owned()];
    assert_eq!(
        named("tools = [\"files_read\", \"post\"]"),
        Some(two.into())
    );
}

#[test]
fn tools_survive_what_writes_a_settings_file_again() {
    let parsed = with("tools = [\"files_read\"]").unwrap();
    let written = parsed.write();
    assert_eq!(PromptConfig::parse(written.as_bytes()), Ok(parsed.clone()));
    let front = with_front(written.as_bytes(), &parsed.config, "another").unwrap();
    let body = with_body(front.as_bytes(), "New body").unwrap();
    let again = PromptConfig::parse(body.as_bytes()).unwrap();
    assert_eq!(again.pin.tools, parsed.pin.tools);
}

#[test]
fn tools_are_named_in_one_place_and_as_a_list() {
    let twice = with("light = { tools = [] }\ntools = [\"post\"]");
    assert!(
        matches!(&twice, Err(Malformed::FrontMatter(why)) if why.contains("light")),
        "{twice:?}"
    );
    for line in ["tools = \"post\"", "tools = [1]"] {
        let refused = with(line);
        assert!(
            matches!(refused, Err(Malformed::FrontMatter(_))),
            "{line}: {refused:?}"
        );
    }
}
