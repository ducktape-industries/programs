use super::*;

fn with_line(line: &str) -> String {
    SCOUT.replacen("+++\n", &format!("+++\n{line}\n"), 1)
}

fn light_of(line: &str) -> Result<Option<Light>, Malformed> {
    PromptConfig::parse(with_line(line).as_bytes()).map(|parsed| parsed.pin.light)
}

fn naming(tools: &[&str]) -> Light {
    Light {
        tools: tools.iter().map(|tool| (*tool).to_owned()).collect(),
    }
}

#[test]
fn light_is_off_until_written_and_names_the_tools_the_agent_has() {
    let plain = PromptConfig::parse(SCOUT.as_bytes()).unwrap();
    assert_eq!(plain.pin.light, None);
    assert!(!plain.write().contains(LIGHT));
    assert_eq!(light_of("light = {}"), Ok(Some(naming(&[]))));
    assert_eq!(
        light_of("light = { tools = [\"files_read\"] }"),
        Ok(Some(naming(&["files_read"])))
    );
}

#[test]
fn light_survives_what_writes_a_settings_file_again() {
    let file = with_line("light = { tools = [\"files_read\", \"post\"] }");
    let parsed = PromptConfig::parse(file.as_bytes()).unwrap();
    let light = Some(naming(&["files_read", "post"]));
    assert_eq!(parsed.pin.light, light);
    let written = parsed.write();
    assert_eq!(PromptConfig::parse(written.as_bytes()), Ok(parsed.clone()));
    let front = with_front(written.as_bytes(), &parsed.config, "another").unwrap();
    let body = with_body(front.as_bytes(), "New body").unwrap();
    let again = PromptConfig::parse(body.as_bytes()).unwrap();
    assert_eq!(again.pin.light, light);
}

#[test]
fn light_takes_its_own_shape_alone() {
    for line in [
        "light = true",
        "light = { tool = [\"files_read\"] }",
        "light = { tools = \"files_read\" }",
    ] {
        let refused = light_of(line);
        assert!(
            matches!(refused, Err(Malformed::FrontMatter(_))),
            "{line}: {refused:?}"
        );
    }
}
