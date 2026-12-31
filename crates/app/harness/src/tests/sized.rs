//! Which model a conversation works with where the program its work is at says what kind of work is left: as it opens
//! the one the settings name for that size, from its next answer another once the size is another, and the one
//! somebody chose whatever is said.
use abi::open::Later;
use store::sizes::Size;

use super::conversations::bind;
use super::idle_compaction::{BLOCK_MS, comes_to_rest, first_ask};
use super::model_change::{change, destination_window, kept, settings, status};
use super::resting::at_ship;
use super::under_way::{discussed_yard, measured};
use super::*;
use crate::config::{ForSize, PromptConfig, Sizes};

const NEXT: &str = "claude-next";
const ARK: &str = "ark";
const OPENAI: &str = "openai";

fn on(model: &str, provider: Option<&str>) -> Option<ForSize> {
    Some(ForSize {
        model: Some(model.into()),
        provider: provider.map(str::to_owned),
        ..ForSize::default()
    })
}

fn names(chain: &MockChain, sizes: Sizes) {
    let plain = PromptConfig::parse(md(&scout()).as_bytes()).unwrap();
    let file = PromptConfig {
        sizes: Later(sizes),
        ..plain
    };
    commit(chain, ADA, CONFIG, &file.write());
}

fn yard_with_a_small_model() -> World {
    let world = discussed_yard();
    let sizes = Sizes {
        small: on(NEXT, None),
        ..Sizes::default()
    };
    names(&world.chain, sizes);
    world.opened("m1", "hello", Some(WINDOW));
    world.chain.at(3, 0);
    super::kept::done(&world.chain);
    world
}

fn asks_at_the_ark(world: &World, id: &str) {
    let op = ::conversations::Op::PostText {
        at: at_ship(ARK).address(),
        message_id: id.into(),
        text: format!("<@{}> how does she stand?", world.agent),
    };
    let to = ::conversations::PROGRAM;
    world.chain.submit(signed(ADA), to, &op).unwrap();
    world.answered();
}

fn asked_model(chain: &MockChain) -> Value {
    let (request, _) = open_request(chain);
    provider_body(chain, &request)["model"].clone()
}

fn next_answers(chain: &MockChain) {
    let (request, _) = open_request(chain);
    let said = json!({
        "id": "msg_next", "type": "message", "role": "assistant", "model": NEXT,
        "content": [{ "type": "text", "text": "She floats." }], "stop_reason": "end_turn",
        "usage": { "input_tokens": 10, "output_tokens": 5 }
    });
    answer(chain, &request, Answer::Output(response(200, said)));
}

#[test]
fn a_conversation_opens_on_the_model_for_the_size_said_of_its_work() {
    let world = yard_with_a_small_model();
    let chain = &world.chain;
    measured(&world, ARK, Size::Small);
    measured(&world, "dove", Size::Large);
    let opened_for = |ship: &str| bind(&world, ADA, at_ship(ship)).unwrap();
    for (ship, model) in [(ARK, NEXT), ("dove", MODEL), ("raven", MODEL)] {
        let thread = opened_for(ship);
        assert_eq!(kept(chain, thread), Some(settings(model)), "{ship}");
    }
}

#[test]
fn a_size_said_otherwise_moves_the_conversation_once_the_other_model_answered() {
    let world = yard_with_a_small_model();
    let chain = &world.chain;
    let thread = bind(&world, ADA, at_ship(ARK)).unwrap();
    asks_at_the_ark(&world, "a1");
    chain.at(4, 0);
    assert_eq!(asked_model(chain), MODEL);
    super::kept::done(chain);
    measured(&world, ARK, Size::Small);
    assert!(called(chain).is_empty(), "a size alone asks for no answer");
    asks_at_the_ark(&world, "a2");
    chain.at(5, 0);
    destination_window(chain, WINDOW);
    assert_eq!(asked_model(chain), NEXT);
    assert_eq!(kept(chain, thread), Some(settings(MODEL)));
    let change = status(chain, thread);
    assert_eq!(change.requested_by, Principal::Account(world.agent));
    assert_eq!(change.state, ModelChangeState::Prepared);
    chain.at(6, 0);
    next_answers(chain);
    assert_eq!(kept(chain, thread), Some(settings(NEXT)));
}

#[test]
fn a_model_somebody_chose_stays_until_they_leave_it_to_the_size() {
    let world = yard_with_a_small_model();
    let chain = &world.chain;
    let thread = bind(&world, ADA, at_ship(ARK)).unwrap();
    let the_one_it_has = Op::ChangeModel {
        thread,
        expected: settings(MODEL),
        destination: settings(MODEL),
        compact: false,
    };
    let send = |key: &[u8], op: &Op| chain.submit(signed(key), PROGRAM, op);
    send(ADA, &the_one_it_has).unwrap();
    measured(&world, ARK, Size::Small);
    asks_at_the_ark(&world, "a1");
    chain.at(4, 0);
    assert_eq!(asked_model(chain), MODEL, "it was chosen");
    super::kept::done(chain);

    let leave = Op::FollowSize { thread };
    let refused = send(BO, &leave).unwrap_err();
    assert_eq!(refused.code, code::UNAUTHORIZED, "{}", refused.message);
    send(ADA, &leave).unwrap();
    assert!(called(chain).is_empty(), "it is moved as it answers next");
    asks_at_the_ark(&world, "a2");
    chain.at(5, 0);
    destination_window(chain, WINDOW);
    assert_eq!(asked_model(chain), NEXT, "the size decides again");
}

#[test]
fn a_size_said_of_work_that_rests_asks_the_other_model_nothing_until_an_answer_is_due() {
    let world = yard_with_a_small_model();
    let chain = &world.chain;
    let thread = bind(&world, ADA, at_ship(ARK)).unwrap();
    asks_at_the_ark(&world, "a1");
    comes_to_rest(chain, thread, 4, 150_000);
    measured(&world, ARK, Size::Small);
    let asked = first_ask(chain, 7, 200).expect("it is summarized within the hour");
    assert_eq!(asked_model(chain), MODEL, "by the model it has");
    summarized(chain, "She floats.");
    assert_eq!(first_ask(chain, asked + 1, 500), None, "and nothing more");
    assert_eq!(kept(chain, thread), Some(settings(MODEL)));

    asks_at_the_ark(&world, "a2");
    chain.at(501, 501 * BLOCK_MS);
    destination_window(chain, WINDOW);
    assert_eq!(asked_model(chain), NEXT);
}

fn as_code_before_left_it(chain: &MockChain, thread: u64) {
    let exec = chain.host(PROGRAM).exec(chain.env(PROGRAM));
    crate::sizes::BY_HAND.remove(&exec, &thread);
}

#[test]
fn a_model_chosen_before_work_had_sizes_is_held_once_this_code_lands() {
    let world = yard_with_a_small_model();
    let chain = &world.chain;
    let thread = bind(&world, ADA, at_ship(ARK)).unwrap();
    change(&world, thread, false);
    chain.at(4, 0);
    destination_window(chain, WINDOW);
    chain.at(5, 0);
    next_answers(chain);
    assert_eq!(kept(chain, thread), Some(settings(NEXT)));
    as_code_before_left_it(chain, thread);
    upgraded(chain);

    measured(&world, ARK, Size::Large);
    asks_at_the_ark(&world, "a1");
    chain.at(6, 0);
    assert_eq!(asked_model(chain), NEXT, "no size moves it");
}

fn has_failed_to_begin(world: &World, thread: u64, at: u64, id: &str) -> String {
    let chain = &world.chain;
    asks_at_the_ark(world, id);
    chain.at(at, 0);
    assert_eq!(asked_model(chain), MODEL, "it goes on as it was");
    super::kept::done(chain);
    match status(chain, thread).state {
        ModelChangeState::Failed { reason } => reason,
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_change_whose_model_would_not_answer_waits_for_nobody_and_begins_once_it_would() {
    let world = yard_with_a_small_model();
    let chain = &world.chain;
    let thread = bind(&world, ADA, at_ship(ARK)).unwrap();
    measured(&world, ARK, Size::Small);
    let small_on = |provider: &str| {
        let sizes = Sizes {
            small: on("gpt-test", Some(provider)),
            ..Sizes::default()
        };
        names(chain, sizes);
    };
    small_on("acme/nobody");
    let why = has_failed_to_begin(&world, thread, 4, "a1");
    assert!(why.contains("acme/nobody"), "{why}");

    small_on(OPENAI);
    let being_checked = model::Op::Join {
        provider: OPENAI.into(),
        node: NODE.to_vec(),
        name: ACCOUNT.into(),
        base: base_of(OPENAI).into(),
        kind: model::Kind::Grant,
        sealed: b"sealed".to_vec(),
        label: None,
    };
    chain
        .submit(signed(ADA), model::PROGRAM, &being_checked)
        .unwrap();
    let why = has_failed_to_begin(&world, thread, 5, "a2");
    assert!(why.contains("waits until"), "{why}");

    holds_account(chain, OPENAI, ACCOUNT, false);
    asks_at_the_ark(&world, "a3");
    chain.at(6, 0);
    super::accounts::model_read_on(chain, OPENAI, "gpt-test", OPENAI);
    assert_eq!(status(chain, thread).state, ModelChangeState::Prepared);
}
