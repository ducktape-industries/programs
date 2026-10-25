use super::*;

fn file() -> String {
    let paths = toml::Value::Array(vec![
        toml::Value::String("/home/Ada/prompt/z-first.md".into()),
        toml::Value::String("/home/Ada/prompt/a-\"quoted\".md".into()),
    ]);
    format!(
        "+++\nmodel = \"sonnet\"\nmax_tokens = 4096\nservice = \"ccs\"\nprovider = \"anthropic\"\nopens_with = {paths}\n+++\n\nYou keep notes.\r\n"
    )
}

fn front(file: &str) -> &str {
    file.strip_prefix("+++\n")
        .unwrap()
        .split_once("\n+++")
        .unwrap()
        .0
}

fn matter(file: &str) -> toml::Table {
    toml::from_str(front(file)).unwrap()
}

#[test]
fn opening_paths_parse_and_write_back_in_order_with_their_escaping() {
    let file = file();
    let parsed = Config::parse_pinned(file.as_bytes());
    assert!(parsed.is_ok(), "{parsed:?}");
    let (config, pin) = parsed.unwrap();
    let written = config.write(&pin);
    let before = matter(&file);
    let after = matter(&written);
    assert_eq!(after["opens_with"], before["opens_with"]);
    assert_eq!(Config::parse_pinned(written.as_bytes()), Ok((config, pin)));
}

#[test]
fn front_edits_preserve_opening_paths_even_when_the_provider_changes() {
    let file = file();
    let (config, _) = Config::parse_pinned(file.as_bytes()).unwrap();
    let paths = matter(&file)["opens_with"].clone();
    for provider in ["anthropic", "openai"] {
        let written = with_front(file.as_bytes(), &config, provider).unwrap();
        let after = matter(&written);
        assert_eq!(after["opens_with"], paths);
        assert_eq!(after["provider"].as_str(), Some(provider));
        assert_eq!(
            after.get("service").and_then(toml::Value::as_str),
            (provider == "anthropic").then_some("ccs")
        );
    }
}

#[test]
fn body_edits_leave_the_opening_paths_front_byte_for_byte() {
    let file = file();
    let (_, pin) = Config::parse_pinned(file.as_bytes()).unwrap();
    let written = with_body(file.as_bytes(), "Answer about deploys.").unwrap();
    assert_eq!(front(&written), front(&file));
    let (config, written_pin) = Config::parse_pinned(written.as_bytes()).unwrap();
    assert_eq!(written_pin, pin);
    assert_eq!(config.system, "Answer about deploys.");
}
