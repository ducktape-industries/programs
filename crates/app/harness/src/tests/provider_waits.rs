//! Which conversations wait for an account of their provider, in each way its accounts can be out, that
//! the place each was asked in lists it all that while, and that what was asked is answered once one is
//! back, asked again by nobody.
use super::public_activity::shown;
use super::*;

fn waits_on(chain: &MockChain, conversation: u64) -> Option<String> {
    let conversations = vec![conversation];
    let asked = Query::WaitsOnProvider { conversations };
    let Reply::WaitsOnProvider(waits) = chain.query(PROGRAM, &asked).unwrap() else {
        panic!("WaitsOnProvider answers the waits")
    };
    let wait = waits.first()?.read().expect("a wait reads");
    assert_eq!(wait.conversation, conversation);
    let marks = shown(chain);
    let is_listed = marks.iter().any(|mark| mark.conversation == conversation);
    assert!(is_listed, "it waits and Marks leaves it out: {marks:?}");
    Some(wait.provider)
}

fn stands_still(chain: &MockChain) -> model::Standstill {
    let asked = model::Query::Standstill {
        provider: SERVICE.into(),
    };
    let model::Reply::Standstill(said) = chain.query(model::PROGRAM, &asked).unwrap() else {
        panic!("Standstill answers why, or nothing")
    };
    let said = said.expect("no account answers");
    said.read().expect("a standstill reads")
}

fn goes_out(chain: &MockChain) {
    let ctx = chain.host(model::PROGRAM).query(chain.env(model::PROGRAM));
    let key = (SERVICE.to_owned(), ACCOUNT.to_owned());
    let kept = model::NUMBER.get(&ctx, &key).unwrap().unwrap();
    let id = model::registered(&key, Some(kept.number));
    let failed = model::State::Failed("this node holds no such key".into());
    let said = model::Op::Checked(vec![(id, failed)]);
    chain.submit(signed(&NODE), model::PROGRAM, &said).unwrap();
}

fn is_answered(chain: &MockChain, thread: u64) {
    model_says(
        chain,
        json!([{ "type": "text", "text": "Here it is." }]),
        "end_turn",
    );
    assert_eq!(waits_on(chain, thread), None);
    let mut frames = frames(chain, thread).into_iter();
    assert!(frames.any(|body| matches!(body, Body::Turn { .. })));
}

#[test]
fn a_question_asked_with_every_account_out_waits_and_is_answered_once_one_is_back() {
    let world = world();
    let chain = &world.chain;
    goes_out(chain);
    let thread = world.mention("m1", "hello");
    chain.at(2, 0);
    assert!(called(chain).is_empty(), "no node takes it");
    assert_eq!(waits_on(chain, thread).as_deref(), Some(SERVICE));
    let [out] = stands_still(chain).out.try_into().expect("one account");
    assert_eq!(out.account.name, ACCOUNT);
    holds_account(chain, SERVICE, ACCOUNT, false);
    assert_eq!(waits_on(chain, thread), None, "its call is at a node");
    chain.at(3, 0);
    learn(chain, Some(WINDOW));
    chain.at(4, 0);
    is_answered(chain, thread);
}

#[test]
fn a_question_asked_of_a_provider_with_no_account_waits_and_is_answered_once_one_is_added() {
    let world = world();
    let chain = &world.chain;
    holds_account(chain, SERVICE, ACCOUNT, true);
    let thread = world.mention("m1", "hello");
    let past_its_quick_retries = 2..=8;
    for height in past_its_quick_retries {
        chain.at(height, 0);
        let waits = waits_on(chain, thread);
        assert_eq!(waits.as_deref(), Some(SERVICE), "at block {height}");
    }
    assert!(stands_still(chain).out.is_empty());
    holds_account(chain, SERVICE, ACCOUNT, false);
    let a_minute_on = 60_000;
    let mut height = 8;
    while called(chain).is_empty() {
        height += 1;
        assert!(height < 20, "it asks again by itself");
        chain.at(height, a_minute_on);
    }
    learn(chain, Some(WINDOW));
    chain.at(height + 1, a_minute_on);
    is_answered(chain, thread);
}

#[test]
fn a_question_whose_provider_is_at_its_limit_waits_until_its_reply_begins() {
    let world = world();
    let chain = &world.chain;
    let thread = world.opened("m1", "hello", Some(WINDOW));
    assert_eq!(waits_on(chain, thread), None, "a node answers it");
    chain.at(3, 0);
    let (request, _) = open_request(chain);
    let limited = NodeSaid::Limited {
        id: request.id,
        until: Some(60_000),
    };
    by_node(chain, limited).unwrap();
    assert_eq!(waits_on(chain, thread).as_deref(), Some(SERVICE));
    let limit = stands_still(chain).limited.expect("it says until when");
    assert_eq!(limit.until, Some(60_000));
    let serving = super::routes::serving(chain, world.agent).expect("harness runs it");
    let stands = (serving.ready, serving.held);
    assert_eq!(stands, (0, None), "it is answered once the limit is over");
    chain.at(5, 0);
    let (again, _) = open_request(chain);
    let waits = waits_on(chain, thread);
    assert_eq!(waits.as_deref(), Some(SERVICE), "nothing is back yet");
    let begun = model::Event {
        id: again.id,
        seq: 0,
        data: b": quiet\n\n".to_vec(),
    };
    by_node(chain, NodeSaid::Events(vec![begun])).unwrap();
    assert_eq!(waits_on(chain, thread), None, "its reply has begun");
}

#[test]
fn a_conversation_that_asks_nothing_waits_for_no_account() {
    let world = world();
    let chain = &world.chain;
    let thread = world.opened("m1", "hello", Some(WINDOW));
    chain.at(3, 0);
    is_answered(chain, thread);
    goes_out(chain);
    let asked = Query::WaitsOnProvider {
        conversations: vec![thread, 404],
    };
    let reply: Reply = chain.query(PROGRAM, &asked).unwrap();
    assert_eq!(reply, Reply::WaitsOnProvider(Vec::new()));
}
