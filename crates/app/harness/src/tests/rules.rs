//! A chat room's rules reach a conversation once, ahead of the first message it hears from the
//! room, as the meta's text or a named file's content, and again once they change, once the file
//! moves, and once a summary may have left them out.
use super::*;

const FRENCH: &str = "Write in French.";
const ENGLISH: &str = "Write in English.";
const FILE: &str = "/shared/rules.md";

pub(super) fn set_rules(world: &World, value: &str) {
    let op = chat::Op::SetChannelMeta {
        channel_id: "general".into(),
        key: chat::RULES.into(),
        value: value.into(),
    };
    world.chain.submit(signed(ADA), chat::PROGRAM, &op).unwrap();
}

fn clear_rules(world: &World) {
    let op = chat::Op::RemoveChannelMeta {
        channel_id: "general".into(),
        key: chat::RULES.into(),
    };
    world.chain.submit(signed(ADA), chat::PROGRAM, &op).unwrap();
}

fn posts(world: &World) -> Vec<String> {
    let chain = &world.chain;
    let threads = world.threads().into_iter();
    threads
        .flat_map(|row| frames(chain, row.id).into_iter().chain(held(chain, row.id)))
        .filter_map(|body| match body {
            body if body.heard_input() => Some(body.text()),
            _ => None,
        })
        .collect()
}

fn as_text(rules: &str) -> String {
    format!("harness rules room=\"general\" channel=general\n{rules}")
}

fn from_file(path: &str, rules: &str) -> String {
    format!("harness rules room=\"general\" channel=general file={path}\n{rules}")
}

const GONE: &str = "harness rules room=\"general\" channel=general none";

fn told(world: &World) -> Vec<String> {
    let posts = posts(world).into_iter();
    posts
        .filter(|text| text.starts_with("harness rules "))
        .collect()
}

#[test]
fn rules_come_once_ahead_of_the_message_and_again_when_they_change() {
    let world = world();
    let chain = &world.chain;
    set_rules(&world, FRENCH);
    world.opened("m1", "first", Some(WINDOW));
    let (request, _) = open_request(chain);
    let sent = provider_body(chain, &request).to_string();
    assert!(sent.contains(FRENCH), "the model reads them: {sent}");
    world.mention("m2", "second");
    let heard = posts(&world);
    let [rules, first, second] = &heard[..] else {
        panic!("{heard:?}")
    };
    assert_eq!(rules, &as_text(FRENCH));
    assert!(first.ends_with("first"), "{first}");
    assert!(second.ends_with("second"), "{second}");

    set_rules(&world, ENGLISH);
    world.mention("m3", "third");
    clear_rules(&world);
    world.mention("m4", "fourth");
    world.mention("m5", "fifth");
    let heard = posts(&world);
    let at = |text: &str| heard.iter().position(|said| said == text).unwrap();
    assert!(heard[at(&as_text(ENGLISH)) + 1].ends_with("third"));
    assert!(heard[at(GONE) + 1].ends_with("fourth"));
    let rules = vec![as_text(FRENCH), as_text(ENGLISH), GONE.to_owned()];
    assert_eq!(told(&world), rules, "nothing again while they stay");
}

#[test]
fn a_path_brings_its_files_content_again_once_the_file_moves() {
    let world = world();
    let chain = &world.chain;
    commit(chain, ADA, FILE, "Be brief.");
    set_rules(&world, FILE);
    world.mention("m1", "first");
    world.mention("m2", "second");
    commit(chain, ADA, FILE, "Be briefer.");
    world.mention("m3", "third");
    set_rules(&world, "/nowhere/rules.md");
    world.mention("m4", "fourth");
    let rules = vec![
        from_file(FILE, "Be brief."),
        from_file(FILE, "Be briefer."),
        as_text("/nowhere/rules.md"),
    ];
    assert_eq!(told(&world), rules, "a path naming no file is the text");
}

#[test]
fn a_summary_brings_the_rules_back_with_the_next_message() {
    let world = world();
    let chain = &world.chain;
    set_rules(&world, FRENCH);
    world.opened("m1", "remember the plan", Some(2_000));
    chain.at(3, 0);
    let noted = json!([{ "type": "text", "text": "Noted." }]);
    model_says_after(chain, noted, "end_turn", 1000);
    world.mention("m2", "and now?");
    assert_eq!(told(&world).len(), 1, "once before the summary");
    chain.at(4, 0);
    summarized(chain, "Ada set out the plan.");
    chain.at(5, 0);
    let still = json!([{ "type": "text", "text": "Still on it." }]);
    model_says(chain, still, "end_turn");
    world.mention("m3", "once more");
    assert_eq!(told(&world), vec![as_text(FRENCH), as_text(FRENCH)]);
    let heard = posts(&world);
    let [.., rules, last] = &heard[..] else {
        panic!("{heard:?}")
    };
    assert_eq!(rules, &as_text(FRENCH));
    assert!(last.ends_with("once more"), "{last}");
}

#[test]
fn a_file_with_storages_alone_is_told_once_it_reads_and_the_message_never_waits_for_a_dead_one() {
    let world = world();
    let chain = &world.chain;
    let chunk = copies::chunk(b"Be brief.");
    commit(chain, ADA, FILE, "Be brief.");
    set_rules(&world, FILE);
    chain.stow_away(&chunk);
    chain.drop_blob(&chunk);
    let hears = |id: &str, text: &str| {
        world.post_owing(ADA, "general", id, &format!("<@{}> {text}", world.agent));
        copies::files_answer(chain);
        world.answered();
    };
    hears("m1", "first");
    let heard = posts(&world);
    let [rules, first] = &heard[..] else {
        panic!("{heard:?}")
    };
    let unread = from_file(FILE, &format!("({FILE} does not read: "));
    assert!(rules.starts_with(&unread), "{rules}");
    assert!(first.ends_with("first"), "{first}");

    chain.put_blob(files::CHUNK, b"Be brief.".to_vec()).unwrap();
    hears("m2", "second");
    hears("m3", "third");
    let told = told(&world);
    assert_eq!(told[1..], [from_file(FILE, "Be brief.")], "once it reads");
}

#[test]
fn a_file_that_changes_while_it_is_read_is_told_once_as_it_is_now() {
    let world = world();
    let chain = &world.chain;
    commit(chain, ADA, FILE, "Be brief.");
    set_rules(&world, FILE);
    chain.stow_away(&copies::chunk(b"Be brief."));
    world.post_owing(ADA, "general", "m1", &format!("<@{}> first", world.agent));
    assert!(copies::files_are_asked(chain));
    commit(chain, ADA, FILE, "Be briefer.");
    copies::files_answer(chain);
    world.answered();
    world.mention("m2", "second");
    assert_eq!(told(&world), [from_file(FILE, "Be briefer.")]);
}
