use borsh::schema::{BorshSchemaContainer, Definition, Fields};

use super::*;

const GUIDE: &str = include_str!("../../../README.md");

fn answered_keys() -> Vec<String> {
    let schema = BorshSchemaContainer::for_type::<Settings>();
    let Some(Definition::Struct {
        fields: Fields::NamedFields(fields),
    }) = schema.get_definition(schema.declaration())
    else {
        panic!("Settings is a struct of named fields")
    };
    fields.iter().map(|(name, _)| name.clone()).collect()
}

fn guide_keys() -> Vec<String> {
    let after = GUIDE.split("\n## The settings file\n").nth(1);
    let section = after.expect("the guide has a section on the settings file");
    let section = section.split("\n## ").next().unwrap_or(section);
    section
        .lines()
        .filter_map(|line| line.strip_prefix("- `"))
        .filter_map(|line| line.split('`').next())
        .map(str::to_owned)
        .collect()
}

#[test]
fn the_guide_lists_every_key_the_parser_takes_and_no_other() {
    let mut taken = answered_keys();
    taken.extend([KEEP_AT_WORK, LIGHT, TOOLS].map(str::to_owned));
    taken.extend(IGNORED.iter().map(|key| (*key).to_owned()));
    assert_eq!(guide_keys(), taken);
}

#[test]
fn the_guide_quotes_the_acknowledgement_an_outstanding_call_gets() {
    let after = GUIDE.split("\n## The settings file\n").nth(1);
    let section = after.expect("the guide has a section on the settings file");
    let section = section.split("\n## ").next().unwrap_or(section);
    assert!(section.contains(crate::Body::RECEIPT));
}

#[test]
fn a_file_setting_every_key_is_answered_whole_and_the_ignored_keys_change_nothing() {
    let every = concat!(
        "+++\n",
        "model = \"sonnet\"\n",
        "max_tokens = 64\n",
        "provider = \"anthropic\"\n",
        "thinking = \"high\"\n",
        "compact_at = 1000\n",
        "server_tools = [\"web_search\", \"web_fetch\", \"web_search\"]\n",
        "listen = [\"engineering\"]\n",
        "tool_continuation = \"sync\"\n",
        "opens_with = [\"/shared/notes.md\"]\n",
        "single_conversation = true\n",
        "also_posts_in = [\"release\"]\n",
        "service = 5\n",
        "branches = \"any\"\n",
        "+++\n",
        "Body.\n",
    );
    let settings = Settings {
        model: "sonnet".into(),
        max_tokens: 64,
        provider: Some("anthropic".into()),
        thinking: Some(Thinking::High),
        compact_at: Some(1000),
        server_tools: vec![ServerTool::WebSearch, ServerTool::WebFetch],
        listen: vec!["engineering".into()],
        tool_continuation: ToolContinuation::Sync,
        opens_with: vec!["/shared/notes.md".into()],
        single_conversation: true,
        also_posts_in: vec!["release".into()],
    };
    assert_eq!(Settings::parse(every.as_bytes()), Ok(settings.clone()));
    let plain = every.replace("service = 5\nbranches = \"any\"\n", "");
    assert_eq!(Settings::parse(plain.as_bytes()), Ok(settings));
    let parsed = PromptConfig::parse(every.as_bytes()).unwrap();
    assert_eq!(PromptConfig::parse(parsed.write().as_bytes()), Ok(parsed));
}

#[test]
fn a_key_left_out_is_answered_at_its_default() {
    assert_eq!(
        Settings::parse(SCOUT.as_bytes()),
        Ok(Settings {
            model: "sonnet".into(),
            max_tokens: 4096,
            provider: None,
            thinking: None,
            compact_at: None,
            server_tools: Vec::new(),
            listen: Vec::new(),
            tool_continuation: ToolContinuation::Async,
            opens_with: Vec::new(),
            single_conversation: false,
            also_posts_in: Vec::new(),
        })
    );
    let empty = SCOUT.replacen("+++\n", "+++\nprovider = \"\"\n", 1);
    assert_eq!(
        Settings::parse(empty.as_bytes()).map(|settings| settings.provider),
        Ok(None)
    );
}

#[test]
fn a_key_the_settings_do_not_hold_makes_the_file_malformed() {
    let unknown = SCOUT.replacen("+++\n", "+++\nwiat = 3\n", 1);
    let Err(Malformed::FrontMatter(reason)) = Settings::parse(unknown.as_bytes()) else {
        panic!("an unknown key is refused")
    };
    assert!(reason.contains("wiat"), "{reason}");
}
