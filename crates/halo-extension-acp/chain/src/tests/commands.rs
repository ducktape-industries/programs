//! Which command an agent runs by, and on whose word.
use harness_provider_trait::Answering;

use super::programs::*;
use super::*;

const GARDENER: &str = "gardener";

fn takes_now(world: &World, node: [u8; 32], ids: &[u64]) -> Vec<u64> {
    let asked = Query::Takes {
        node: node.to_vec(),
        ids: ids.to_vec(),
    };
    match world.chain.query(PROGRAM, &asked).unwrap() {
        Reply::Takes(takes) => takes,
        other => panic!("Takes answers {other:?}"),
    }
}

fn answering(world: &World, provider: &str) -> Answering {
    answering_in(world, provider, None)
}

fn answering_in(world: &World, provider: &str, talk: Option<&str>) -> Answering {
    let asked = provider::Query::Answering {
        provider: provider.into(),
        needs: None,
        asker: Some(world.agent),
        talk: talk.map(str::to_owned),
    };
    let asked = Sealed::of::<provider::Op>(&asked);
    match world.chain.query(PROGRAM, &asked).unwrap() {
        provider::Reply::Answering(answering) => answering,
        other => panic!("Answering answers {other:?}"),
    }
}

fn why_not(world: &World, provider: &str) -> String {
    match answering(world, provider) {
        Answering::Held(why) => why,
        other => panic!("{provider} is held, not {other:?}"),
    }
}

/// Why a turn is refused, which is what an agent that is asked whether it answers says too.
fn refused_by(world: &World, provider: &str) -> String {
    world.asks_of(provider, Method::Post, model_wire::TURN, delivered());
    let refused = world.refused();
    assert_eq!(refused.code, code::WRONG_STATE, "{refused}");
    let says = Answering::Refused(refused.message.clone());
    assert_eq!(answering(world, provider), says);
    refused.message
}

fn hands_on(world: &World, key: &[u8], manager: AccountNumber) {
    let account = world.agent;
    let handed_on = identity::Op::SetManager { account, manager };
    identity_op(&world.chain, key, &handed_on);
}

/// Runs a turn whole on a computer.
fn whole(world: &World, provider: &str, node: [u8; 32]) {
    let id = world.asks_by(provider);
    if world.waits_for_a_computer(id) {
        world.takes(node, id).unwrap();
    }
    world.a_block_later();
    world.begins_on(node, id).unwrap();
    world.ends_on(node, id, None).unwrap();
}

/// Two adapters of acp's own publisher, for the gardener and for the cook.
fn with_adapters() -> World {
    let mut world = founded(with_approvals());
    world.chain.seat::<Gardener>(OURS);
    world.chain.seat::<Cook>(COOKS);
    runs_now(&world.chain, &[(OURS, 2, HOLDER), (COOKS, 2, HOLDER)]);
    world
}

#[test]
fn a_turn_waits_until_somebody_approves_a_command_and_that_computer_takes_it() {
    let world = founded(with_approvals());
    assert!(why_not(&world, PROGRAM).contains("Ada has approved no command yet"));
    let id = world.asks_by(PROGRAM);
    assert!(world.waits_for_a_computer(id));
    assert!(takes_now(&world, NODE, &[id]).is_empty());
    assert_eq!(world.takes(NODE, id).unwrap_err().code, code::WRONG_STATE);
    approves(&world.chain, NODE, CODER, Some([9; 32]));
    assert_eq!(answering(&world, PROGRAM), Answering::Now(1));
    assert_eq!(takes_now(&world, NODE, &[id, id + 1]), [id]);
    assert!(takes_now(&world, SPARE, &[id]).is_empty());
    assert_eq!(world.takes(SPARE, id).unwrap_err().code, code::WRONG_STATE);
    world.takes(NODE, id).unwrap();
    let handed = world.handed(NODE);
    let [handed] = handed.as_slice() else {
        panic!("one turn, not {handed:?}");
    };
    assert_eq!((handed.command.as_str(), handed.by), (CODER, world.owner));
    assert_eq!(world.takes(NODE, id).unwrap_err().code, code::WRONG_STATE);
}

#[test]
fn a_command_somebody_else_approved_runs_no_agent_of_hers() {
    let world = founded(with_approvals());
    let theirs = [6; 32];
    computer(&world.chain, OTHER_KEY, theirs, world.other);
    approves_as(
        &world.chain,
        OTHER_KEY,
        theirs,
        CODER,
        command(CODER, Some([9; 32])),
    );
    let id = world.asks_by(PROGRAM);
    assert!(world.waits_for_a_computer(id));
    assert!(takes_now(&world, theirs, &[id]).is_empty());
}

#[test]
fn a_talk_goes_on_by_the_command_it_began_by() {
    let world = world();
    approves(&world.chain, SPARE, CODER, Some([9; 32]));
    assert!(!world.knows(PROGRAM, TALK));
    whole(&world, PROGRAM, SPARE);
    assert!(world.knows(PROGRAM, TALK));
    assert!(!world.knows(PROGRAM, "room/kitchen"));
    let id = world.asks_by(PROGRAM);
    assert!(!world.waits_for_a_computer(id), "its computer has it");
    assert_eq!(world.handed(SPARE).len(), 1);
    world.withdraws();
    let take_back = halo::Op::TakeBackCommand {
        node: SPARE.to_vec(),
        program: PROGRAM.into(),
        name: CODER.into(),
    };
    let taken_back = (world.chain).submit(by(OWNER_KEY), halo::PROGRAM, &take_back);
    taken_back.unwrap();
    assert!(!world.knows(PROGRAM, TALK), "its command is gone");
    let id = world.asks_by(PROGRAM);
    assert!(world.waits_for_a_computer(id));
    assert_eq!(takes_now(&world, NODE, &[id]), [id]);
}

#[test]
fn of_two_commands_on_one_computer_the_one_approved_last_takes_a_turn() {
    let world = founded(with_approvals());
    for name in ["newer", "older"] {
        let file = command(CODER, Some([9; 32]));
        approves_as(&world.chain, OWNER_KEY, NODE, name, file);
        world.a_block_later();
    }
    let id = world.asks_by(PROGRAM);
    world.takes(NODE, id).unwrap();
    assert_eq!(world.handed(NODE)[0].command, "older");
}

#[test]
fn an_agent_runs_by_the_command_of_the_product_its_settings_name() {
    let world = with_adapters();
    approves(&world.chain, NODE, GARDENER, Some([9; 32]));
    approves(&world.chain, NODE, CODER, Some([9; 32]));
    let which = refused_by(&world, PROGRAM);
    for says in ["Ada approved more than one", "Gardener", CODER] {
        assert!(which.contains(says), "{which}");
    }
    whole(&world, OURS, NODE);
    assert!(world.knows(OURS, TALK));
    assert!(why_not(&world, COOKS).contains("Ada has approved no command yet"));
    assert!(!world.knows(COOKS, TALK), "it is another product's");
    let id = world.asks_by(COOKS);
    assert!(takes_now(&world, NODE, &[id]).is_empty());
}

#[test]
fn a_talk_goes_on_where_a_second_product_keeps_new_ones_from_beginning() {
    let world = with_adapters();
    approves(&world.chain, NODE, GARDENER, Some([9; 32]));
    whole(&world, PROGRAM, NODE);
    approves(&world.chain, NODE, CODER, Some([9; 32]));
    let in_it = answering_in(&world, PROGRAM, Some(TALK));
    assert_eq!(in_it, Answering::Now(1));
    let id = world.asks_by(PROGRAM);
    assert!(!world.waits_for_a_computer(id));
    let another = answering_in(&world, PROGRAM, Some("room/kitchen"));
    assert_eq!(another, answering(&world, PROGRAM));
    let Answering::Refused(why) = another else {
        panic!("a talk begins by none of two, not {another:?}");
    };
    assert!(why.contains("Ada approved more than one"), "{why}");
}

/// Has something come about while a turn waits that a turn is refused for, and any computer end it so.
fn ends_in_vain(comes_about: impl Fn(&World), why: &str) {
    let world = with_adapters();
    approves(&world.chain, NODE, GARDENER, Some([9; 32]));
    let id = world.asks_by(PROGRAM);
    assert!(takes_now(&world, SPARE, &[id]).is_empty());
    comes_about(&world);
    assert_eq!(takes_now(&world, SPARE, &[id]), [id]);
    world.takes(SPARE, id).unwrap();
    let ended = world.refused();
    assert_eq!(ended.code, code::WRONG_STATE);
    assert!(ended.message.contains(why), "{ended}");
    assert!(!world.waits_for_a_computer(id));
    assert_eq!(world.stage(id), None);
    assert!(takes_now(&world, NODE, &[id]).is_empty());
}

#[test]
fn a_waiting_turn_that_comes_to_be_refused_ends_with_the_reason() {
    let answers_anyone = |world: &World| {
        let account = world.agent;
        let ownership = Ownership::Anyone;
        let anyone = identity::Op::SetOwnership { account, ownership };
        identity_op(&world.chain, OWNER_KEY, &anyone);
    };
    ends_in_vain(answers_anyone, "Neon answers anyone");
    let is_handed_on = |world: &World| hands_on(world, OWNER_KEY, world.other);
    ends_in_vain(is_handed_on, "Bo, who has not said yet");
    let a_second_product = |world: &World| {
        approves(&world.chain, NODE, CODER, Some([9; 32]));
    };
    ends_in_vain(a_second_product, "Ada approved more than one");
}

#[test]
fn a_turn_of_a_paused_agent_waits_until_it_is_resumed() {
    let world = world();
    let id = world.asks_by(PROGRAM);
    let account = world.agent;
    identity_op(&world.chain, OWNER_KEY, &identity::Op::Suspend { account });
    assert!(why_not(&world, PROGRAM).contains("Neon is paused"));
    assert!(takes_now(&world, NODE, &[id]).is_empty());
    identity_op(&world.chain, OWNER_KEY, &identity::Op::Resume { account });
    assert_eq!(takes_now(&world, NODE, &[id]), [id]);
    identity_op(&world.chain, OWNER_KEY, &identity::Op::Revoke { account });
    world.takes(NODE, id).unwrap();
    assert!(!world.waits_for_a_computer(id));
    assert_eq!(world.stage(id), None);
}

#[test]
fn a_talk_begun_before_a_product_was_named_goes_on_once_it_is() {
    let world = with_adapters();
    approves(&world.chain, NODE, GARDENER, Some([9; 32]));
    whole(&world, PROGRAM, NODE);
    assert!(world.knows(OURS, TALK));
    let id = world.asks_by(OURS);
    assert!(!world.waits_for_a_computer(id));
    assert_eq!(world.handed(NODE)[0].provider, OURS);
}

#[test]
fn a_turn_waits_while_the_adapter_its_settings_name_is_off() {
    let world = with_adapters();
    approves(&world.chain, NODE, GARDENER, Some([9; 32]));
    runs_now(&world.chain, &[(OURS, 2, ANOTHER)]);
    assert!(why_not(&world, OURS).contains("Adapt"));
    let id = world.asks_by(OURS);
    assert!(takes_now(&world, NODE, &[id]).is_empty());
    runs_now(&world.chain, &[(OURS, 2, HOLDER)]);
    assert_eq!(takes_now(&world, NODE, &[id]), [id]);
}

#[test]
fn of_two_adapters_that_know_one_file_the_settings_name_which() {
    let mut world = with_adapters();
    world.chain.seat::<Gardener>(COOKS);
    approves(&world.chain, NODE, GARDENER, Some([9; 32]));
    let which = refused_by(&world, PROGRAM);
    assert!(which.contains(OURS) && which.contains(COOKS), "{which}");
    let id = world.asks_by(COOKS);
    assert_eq!(takes_now(&world, NODE, &[id]), [id]);
}

#[test]
fn an_agent_that_answers_anyone_runs_on_nobodys_computer() {
    let world = world();
    let account = world.agent;
    let ownership = Ownership::Anyone;
    let anyone = identity::Op::SetOwnership { account, ownership };
    identity_op(&world.chain, OWNER_KEY, &anyone);
    assert!(refused_by(&world, PROGRAM).contains("answers anyone"));
}

#[test]
fn an_agent_handed_on_runs_on_nobodys_computer_until_its_new_manager_wants_it() {
    let world = world();
    let theirs = [6; 32];
    computer(&world.chain, OTHER_KEY, theirs, world.other);
    let approved = command(CODER, Some([9; 32]));
    approves_as(&world.chain, OTHER_KEY, theirs, CODER, approved);
    whole(&world, PROGRAM, NODE);
    let waiting = world.asks_by(PROGRAM);
    world.withdraws();
    hands_on(&world, OWNER_KEY, world.other);
    let refused = refused_by(&world, PROGRAM);
    assert!(refused.contains("Bo, who has not said yet"), "{refused}");
    assert!(takes_now(&world, theirs, &[waiting]).is_empty());
    hands_on(&world, OTHER_KEY, world.other);
    assert!(!world.knows(PROGRAM, TALK), "the talk is on Ada's computer");
    let id = world.asks_by(PROGRAM);
    assert_eq!(takes_now(&world, theirs, &[id]), [id]);
    assert!(takes_now(&world, NODE, &[id]).is_empty());
}

#[test]
fn a_yes_to_every_step_is_said_by_who_approved_the_command_and_of_that_file_alone() {
    let world = world();
    let is_allowed = || {
        let id = world.asks_by(PROGRAM);
        if world.waits_for_a_computer(id) {
            world.takes(NODE, id).unwrap();
        }
        let handed = world.handed(NODE);
        world.withdraws();
        handed[0].questions_allowed
    };
    let allows = |key, allowed| world.allows_questions(key, NODE, CODER, allowed);
    assert!(!is_allowed());
    assert_eq!(
        allows(OTHER_KEY, true).unwrap_err().code,
        code::UNAUTHORIZED
    );
    let unapproved = world.allows_questions(OWNER_KEY, NODE, "another", true);
    let unapproved = unapproved.unwrap_err();
    assert_eq!(unapproved.code, code::WRONG_STATE);
    assert!(
        unapproved.message.contains("ApproveCommand"),
        "{unapproved}"
    );
    allows(OWNER_KEY, true).unwrap();
    assert!(is_allowed());
    approves(&world.chain, NODE, CODER, Some([4; 32]));
    assert!(is_allowed(), "an update of the same file");
    let another = command("another", Some([4; 32]));
    approves_as(&world.chain, OWNER_KEY, NODE, CODER, another);
    assert!(!is_allowed(), "it was said of another file");
    allows(OWNER_KEY, true).unwrap();
    assert!(is_allowed());
    allows(OWNER_KEY, false).unwrap();
    assert!(!is_allowed());
}

#[test]
fn a_yes_to_every_step_is_said_in_person_and_whoever_was_entrusted_may_take_it_back() {
    let world = world();
    let as_ada = sends_as(&world.chain, world.owner, OWNER_KEY, &["allow_questions"]);
    let allow = |allowed| Op::AllowQuestions {
        agent: world.agent,
        node: NODE.to_vec(),
        command: CODER.into(),
        allowed,
    };
    let refused = as_ada(allow(true)).unwrap_err();
    assert_eq!(refused.code, code::UNAUTHORIZED);
    assert!(refused.message.contains("in person"), "{refused}");
    world
        .allows_questions(OWNER_KEY, NODE, CODER, true)
        .unwrap();
    as_ada(allow(false)).unwrap();
    assert_eq!(questions::ALLOWED.all(&world.reads()).unwrap(), []);
}

#[test]
fn an_agent_has_a_command_approved_while_its_person_wants_nobody_to_ask_them_and_runs_by_it() {
    let world = founded(with_approvals());
    let approve = halo::Op::ApproveCommand {
        node: NODE.to_vec(),
        program: PROGRAM.into(),
        name: CODER.into(),
        command: command(CODER, Some([9; 32])),
    };
    let allow = Op::AllowQuestions {
        agent: world.agent,
        node: NODE.to_vec(),
        command: CODER.into(),
        allowed: true,
    };
    let agree = identity::Op::AgreeAhead {
        others: vec![world.agent],
    };
    identity_op(&world.chain, OWNER_KEY, &agree);
    reads_ops_of::<halo::Halo>(&world.chain);
    world
        .done_as_agreed(halo::PROGRAM, abi::encode(&approve))
        .unwrap();
    reads_ops_of::<Acp>(&world.chain);
    world.done_as_agreed(PROGRAM, abi::encode(&allow)).unwrap();
    let id = world.asks_by(PROGRAM);
    world.takes(NODE, id).unwrap();
    assert!(world.handed(NODE)[0].questions_allowed);
}

#[test]
fn a_changed_file_is_asked_about_once_for_each_checksum() {
    let world = world();
    let id = world.asks_for_a_turn();
    let changed = |sha256| world.says(NODE, &Op::Changed { id, sha256 });
    changed([9; 32]).unwrap();
    assert_eq!(world.waiting_for_ada(), [], "it is approved so");
    changed([4; 32]).unwrap();
    changed([4; 32]).unwrap();
    let asked = world.waiting_for_ada();
    let [asked] = asked.as_slice() else {
        panic!("one request, not {asked:?}");
    };
    let approve = halo::Op::ApproveCommand {
        node: NODE.to_vec(),
        program: PROGRAM.into(),
        name: CODER.into(),
        command: command(CODER, Some([4; 32])),
    };
    let target = approvals_contract::Target::Op {
        program: halo::PROGRAM.into(),
        payload: abi::encode(&approve),
    };
    assert_eq!(asked.target, target);
    changed([5; 32]).unwrap();
    assert_eq!(world.waiting_for_ada().len(), 2);
    world.begins(id).unwrap();
    assert_eq!(changed([6; 32]).unwrap_err().code, code::WRONG_STATE);
}

#[test]
fn a_file_is_asked_about_again_once_another_approval_stands_and_first_in_words_of_its_own() {
    let world = world();
    let id = world.asks_for_a_turn();
    let approved = |sha256| {
        let env = world.chain.env(PROGRAM);
        world.chain.at(env.height + 1, env.time);
        approves(&world.chain, NODE, CODER, sha256);
        let found = Op::Changed {
            id,
            sha256: [4; 32],
        };
        world.says(NODE, &found).unwrap();
        world.says(NODE, &found).unwrap();
        let why = world.waiting_for_ada().into_iter().map(|asked| asked.why);
        let headlines = why.map(|why| why.lines().next().unwrap().to_owned());
        let mut headlines: Vec<String> = headlines.collect();
        headlines.sort();
        headlines
    };
    let first = r#"Let the command "coder" start on your computer"#;
    let again = r#"Let the command "coder" start on your computer again"#;
    assert_eq!(approved(None), [first]);
    assert_eq!(approved(None), [first, first]);
    assert_eq!(approved(Some([9; 32])), [first, first, again]);
    assert_eq!(approved(Some([4; 32])).len(), 3, "it is approved so");
}
