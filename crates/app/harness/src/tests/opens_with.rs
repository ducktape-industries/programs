use super::*;

const FIRST: &str = "/home/Ada/prompt/z-first.md";
const SECOND: &str = "/home/Ada/prompt/a-second.md";

fn configured(chain: &MockChain, config: &Config, paths: &[&str]) -> BlobId {
    let paths = toml::Value::Array(
        paths
            .iter()
            .map(|path| toml::Value::String((*path).to_owned()))
            .collect(),
    );
    let text = md(config).replacen("+++\n", &format!("+++\nopens_with = {paths}\n"), 1);
    commit(chain, ADA, CONFIG, &text)
}

fn system(chain: &MockChain) -> Vec<String> {
    let (request, _) = open_request(chain);
    let sent = provider_body(chain, &request);
    let blocks = sent["system"].as_array().expect("a system prompt");
    blocks
        .iter()
        .map(|block| block["text"].as_str().expect("a text block").to_owned())
        .collect()
}

fn told(chain: &MockChain) -> String {
    let (request, _) = open_request(chain);
    provider_body(chain, &request)["messages"].to_string()
}

fn turn_configs(chain: &MockChain, thread: u64) -> Vec<BlobId> {
    frames(chain, thread)
        .into_iter()
        .filter_map(|body| match body {
            Body::Turn { config, .. } => Some(config),
            _ => None,
        })
        .collect()
}

#[test]
fn named_files_open_the_prompt_in_list_order_at_each_calls_snapshot() {
    let world = world();
    let chain = &world.chain;
    commit(chain, ADA, FIRST, "\n# First\n\nOpen first.\n");
    commit(chain, ADA, SECOND, "Open second.\n");
    let first_snapshot = configured(chain, &scout(), &[FIRST, SECOND]);
    let thread = world.opened("m1", "hello", Some(WINDOW));
    let first = system(chain);
    let expected = [
        "# First\n\nOpen first.",
        "Open second.",
        "Keep notes in /shared.",
    ];
    assert_eq!(&first[..expected.len()], expected);

    let second_snapshot = commit(chain, ADA, FIRST, "Open first, edited.\n");
    chain.at(3, 0);
    model_says(
        chain,
        json!([{ "type": "text", "text": "Hi." }]),
        "end_turn",
    );
    assert_eq!(turn_configs(chain, thread), [first_snapshot]);

    world.mention("m2", "again");
    assert_eq!(
        system(chain),
        first,
        "the conversation keeps the prompt its cache holds"
    );
    let edited = told(chain);
    assert!(
        edited.contains("it now says:\\nOpen first, edited."),
        "{edited}"
    );
    chain.at(4, 0);
    model_says(
        chain,
        json!([{ "type": "text", "text": "Again." }]),
        "end_turn",
    );
    assert_eq!(
        turn_configs(chain, thread),
        [first_snapshot, second_snapshot]
    );
}

#[test]
fn the_opening_files_stay_live_when_the_conversation_keeps_its_model() {
    let world = world();
    let chain = &world.chain;
    commit(chain, ADA, FIRST, "First opening.");
    commit(chain, ADA, SECOND, "Second opening.");
    configured(chain, &scout(), &[FIRST]);
    world.opened("m1", "hello", Some(WINDOW));
    assert_eq!(system(chain)[0], "First opening.");
    chain.at(3, 0);
    model_says(
        chain,
        json!([{ "type": "text", "text": "Hi." }]),
        "end_turn",
    );

    let changed_model = Config {
        model: "claude-other".into(),
        ..scout()
    };
    configured(chain, &changed_model, &[SECOND]);
    world.mention("m2", "again");
    let (request, _) = open_request(chain);
    let sent = provider_body(chain, &request);
    assert_eq!(sent["model"], MODEL);
    let expected = ["First opening.", "Keep notes in /shared."];
    assert_eq!(&system(chain)[..expected.len()], expected);
    let second = told(chain);
    assert!(
        second.contains("it now says:\\nSecond opening."),
        "{second}"
    );
    chain.at(4, 0);
    model_says(
        chain,
        json!([{ "type": "text", "text": "Again." }]),
        "end_turn",
    );

    commit(chain, ADA, CONFIG, &md(&changed_model));
    world.mention("m3", "without opening files");
    assert_eq!(system(chain)[0], "First opening.");
    let gone = told(chain);
    assert!(
        gone.contains("It no longer says:\\nSecond opening."),
        "{gone}"
    );
}

#[test]
fn a_missing_or_empty_opening_file_adds_nothing_and_later_files_still_open() {
    let world = world();
    let chain = &world.chain;
    let missing = "/home/Ada/prompt/missing.md";
    let empty = "/home/Ada/prompt/empty.md";
    commit(chain, ADA, FIRST, "First opening.");
    commit(chain, ADA, SECOND, "Second opening.");
    commit(chain, ADA, empty, " \n\t\n");
    configured(chain, &scout(), &[missing, FIRST, empty, SECOND]);
    world.opened("m1", "hello", Some(WINDOW));
    let actual = system(chain);
    let expected = [
        "First opening.",
        "Second opening.",
        "Keep notes in /shared.",
    ];
    assert_eq!(&actual[..expected.len()], expected);
    assert!(actual.iter().all(|block| !block.contains("left out")));
}

#[test]
fn a_directory_in_the_opening_list_is_noticed_without_stopping_the_call() {
    let world = world();
    let chain = &world.chain;
    let directory = "/home/Ada/prompt";
    commit(chain, ADA, FIRST, "First opening.");
    let snapshot = configured(chain, &scout(), &[directory, FIRST]);
    let error = chain
        .query::<_, files::Reply>(
            files::PROGRAM,
            &files::Query::Read {
                path: directory.into(),
                at: Some(snapshot),
                offset: 0,
                len: u64::MAX,
            },
        )
        .unwrap_err();
    assert_eq!(error.code, code::INVALID_INPUT);
    world.opened("m1", "hello", Some(WINDOW));
    let actual = system(chain);
    let notice = format!("- {directory} left out: {}", crate::calls::refusal(&error));
    let expected = [notice.as_str(), "First opening.", "Keep notes in /shared."];
    assert_eq!(&actual[..expected.len()], expected);
    assert_eq!(actual.iter().filter(|block| *block == &notice).count(), 1);
}

#[test]
fn a_file_the_front_did_not_name_never_opens_the_prompt() {
    let world = world();
    let chain = &world.chain;
    commit(
        chain,
        ADA,
        "/shared/agents/mantra.md",
        "This file was not selected by the agent's front matter.",
    );
    world.opened("m1", "hello", Some(WINDOW));
    let actual = system(chain);
    assert_eq!(actual[0], "Keep notes in /shared.");
    assert!(actual.iter().all(|block| !block.contains("not selected")));
}
