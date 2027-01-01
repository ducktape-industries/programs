//! Whoever writes an agent's settings, or a file of the network's context, reads in the answer to that
//! write what of it does nothing as it stands: a rule on a room the agent does not hear, a file that
//! is not there, words no agent is told.
use super::schedule::{answered, schemed, turn};
use super::*;

const SETTINGS: &str = "/shared/scout.md";
const FOLDER: &str = "/shared/net";
const RULE: &str = "Call Ada only for what can't wait, and gather the rest.";

fn runs_from(world: &World, config: &Config, pin: Pin) {
    let chain = &world.chain;
    commit(chain, ADA, SETTINGS, &one_conversation(config, pin));
    scripted(chain, world.agent, SETTINGS);
}

fn noted(world: &World, at: u64, thread: u64, tool: &str, input: Value) -> String {
    let call = format!("written-{at}");
    turn(world, at, &[(&call, tool, input)]);
    let answer = answered(&world.chain, thread, &call);
    answer["note"].as_str().unwrap_or_default().to_owned()
}

fn adds_a_rule(world: &World, at: u64, thread: u64) -> String {
    let edit = json!({ "path": SETTINGS, "edits": [{ "append": format!("\n{RULE}\n") }] });
    noted(world, at, thread, "files_edit", edit)
}

fn writes(world: &World, at: u64, thread: u64, path: &str, content: &str) -> String {
    let input = json!({ "path": path, "content": content });
    noted(world, at, thread, "files_write", input)
}

fn chooses_in_general(world: &World, notices: Option<::conversations::Notices>) {
    let op = ::conversations::Op::ChooseForMany {
        accounts: vec![world.agent],
        resource: chat::room("general"),
        listening: notices.is_none(),
        notices,
    };
    let set = (world.chain).submit(signed(ADA), ::conversations::PROGRAM, &op);
    set.unwrap();
}

#[test]
fn an_agent_that_writes_itself_a_rule_reads_which_rooms_it_hears_and_how_to_hear_another() {
    let world = schemed();
    runs_from(&world, &scout(), pin_of(PROVIDER));
    let thread = world.opened("m1", RULE, Some(WINDOW));
    let note = adds_a_rule(&world, 3, thread);
    assert!(note.contains("where you listen: none yet."), "{note}");
    for part in ["\"listening\":true", ::conversations::PROGRAM] {
        assert!(note.contains(part), "{part}: {note}");
    }
    chooses_in_general(&world, None);
    let note = adds_a_rule(&world, 5, thread);
    assert!(note.contains("where you listen: general"), "{note}");
}

#[test]
fn what_a_settings_file_names_to_no_effect_is_said_as_it_is_written() {
    let world = schemed();
    chooses_in_general(&world, Some(::conversations::Notices::Mentions));
    let config = Config {
        listen: vec!["general".into(), "orders".into()],
        ..scout()
    };
    let pin = Pin {
        opens_with: vec!["/shared/gone.md".into()],
        ..pin_of(PROVIDER)
    };
    runs_from(&world, &config, pin);
    let thread = world.opened("m1", RULE, Some(WINDOW));
    let note = adds_a_rule(&world, 3, thread);
    for said in [
        "opens_with names /shared/gone.md, and nothing of it is told: no file is there",
        "listen names orders to no effect: no room has that id yet",
        "listen names general to no effect: what was chosen there since stands",
        "where you listen: none yet.",
    ] {
        assert!(note.contains(said), "{said}: {note}");
    }
}

#[test]
fn rooms_named_by_how_their_ids_start_are_said_to_be_heard_from_their_first_word_on() {
    let world = schemed();
    let config = Config {
        listen: vec!["pond@*".into()],
        ..scout()
    };
    runs_from(&world, &config, pin_of(PROVIDER));
    let thread = world.opened("m1", RULE, Some(WINDOW));
    let note = adds_a_rule(&world, 3, thread);
    for said in [
        "listen names pond@*, which is read as each turn of the agent begins: from its next turn on it hears the rooms there are, and one opened after that from the first word in it",
        "where you listen: pond@*.",
    ] {
        assert!(note.contains(said), "{said}: {note}");
    }
}

#[test]
fn settings_for_another_agent_say_what_their_own_listen_has_it_hear() {
    let world = schemed();
    let thread = world.opened("m1", "make me a helper", Some(WINDOW));
    let config = Config {
        listen: vec!["general".into()],
        ..scout()
    };
    let note = writes(&world, 3, thread, "/shared/kiki.md", &md(&config));
    assert!(note.contains("listen above names general."), "{note}");
    assert!(!note.contains("You hear"), "{note}");
    let note = writes(&world, 5, thread, "/shared/mimi.md", &md(&scout()));
    assert!(note.contains("listen above names none."), "{note}");
}

fn sections(named: &[&str]) -> String {
    let section = |name: &&str| format!("[[section]]\nname = \"{name}\"\nfile = \"{name}.md\"\n");
    named.iter().map(section).collect()
}

fn made_the_context(world: &World) {
    let vote = Origin::Program(::program::MockHost::role(abi::role::VALIDATORS));
    let set = Op::SetContext {
        root: format!("{FOLDER}/"),
    };
    world.chain.submit(vote, harness(), &set).unwrap();
}

#[test]
fn a_context_says_which_of_its_sections_no_agent_is_told() {
    let world = schemed();
    let thread = world.opened("m1", "tell every agent", Some(WINDOW));
    let rules = format!("{FOLDER}/rules.md");
    assert_eq!(writes(&world, 3, thread, &rules, RULE), "");
    let manifest = format!("{FOLDER}/context.toml");
    let named = format!(
        "[[section]]\nname = \"rules\"\nfile = \"{rules}\"\n\n{}\n[[section]]\nname = \"words\"\ntext = \"{RULE}\"\n",
        sections(&["people"])
    );
    let note = writes(&world, 5, thread, &manifest, &named);
    for said in [
        "the section people names /shared/net/people.md, and no file is there",
        "anything of the section words: it names neither a file nor a folder",
        "No agent is told what /shared/net holds until harness's SetContext names that folder",
    ] {
        assert!(note.contains(said), "{said}: {note}");
    }
    assert!(!note.contains("the section rules"), "{note}");
}

#[test]
fn a_file_of_the_context_is_judged_by_the_sections_as_they_stand_in_the_same_turn() {
    let world = schemed();
    let chain = &world.chain;
    let thread = world.opened("m1", "tell every agent", Some(WINDOW));
    let [rules, people, manifest] =
        ["rules.md", "people.md", "context.toml"].map(|name| format!("{FOLDER}/{name}"));
    assert_eq!(writes(&world, 3, thread, &rules, RULE), "");
    writes(&world, 5, thread, &manifest, &sections(&["rules"]));
    made_the_context(&world);
    chain.at(7, 0);
    let done = json!([{ "type": "text", "text": "Every agent is told." }]);
    model_says(chain, done, "end_turn");
    chain.at(8, 0);
    world.mention("m2", "now who decides what");

    let both = sections(&["rules", "people"]);
    let note = writes(&world, 9, thread, &manifest, &both);
    assert!(note.contains("people.md, and no file is there"), "{note}");
    assert_eq!(writes(&world, 11, thread, &people, "Ada decides."), "");
    let note = writes(&world, 13, thread, &manifest, &sections(&["rules"]));
    assert!(!note.contains("No agent is told"), "{note}");
    let note = writes(&world, 15, thread, &people, "Bo decides.");
    assert!(note.contains("no [[section]] of"), "{note}");

    let note = writes(&world, 17, thread, &manifest, "rules = \"rules.md\"\n");
    assert!(note.contains("it lists no [[section]]"), "{note}");
    assert!(note.contains("This is the network's context"), "{note}");
    let note = writes(&world, 19, thread, &manifest, "[[section");
    assert!(note.contains("it does not read"), "{note}");
    let note = writes(&world, 21, thread, &people, "Ada decides.");
    assert!(note.contains("since /shared/net/context.toml"), "{note}");
}
